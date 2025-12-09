use std::{error::Error, fmt::Display};

#[derive(Debug)]
pub struct AsyncError {
    msg: &'static str
}

impl Display for AsyncError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.msg)?;
        Ok(())
    }
}

impl Error for AsyncError {}

impl AsyncError {
    pub fn new(msg: &'static str) -> AsyncError {
        AsyncError { msg }
    }
}

mod windows_utils {
    pub mod error {
        pub fn from_hresult(hresult: i32) -> i32 {
            hresult & 0xFFFF
        }
    }
}

pub mod timer {
    use std::{error::Error, time};
    use std::task::{Poll, Context};

    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::{Foundation::{HANDLE}, System::Threading::*};

    use crate::async_io::{Event, event_loop};
    use crate::async_io::services::AsyncError;

    pub async fn delay(time: time::Duration) -> Result<(), Box<dyn Error>> {
        let timer = TimerFuture::new(time);
        timer.await
    }

    pub struct TimerFuture {
        handle: HANDLE,
        duration: time::Duration,
        started: bool,
    }

    impl TimerFuture {
        pub fn new(time: time::Duration) -> TimerFuture {
            let handle = unsafe { CreateWaitableTimerW(None, true, None) }
            .expect("Failed to create timer handle");
            TimerFuture { handle: handle, duration: time, started:false }
        }
    }

    impl Future for TimerFuture {
        type Output = Result<(), Box<dyn Error>>;
    
        fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
            match self.started {
                false => {
                    let due_time = self.duration.as_micros() as i64 * -10;
                    match unsafe {SetWaitableTimer(self.handle, &due_time, 0 , None, None, false)} {
                        Ok(_) => {
                            let waker = cx.waker();
                            event_loop::push(Event::new(self.handle, waker.clone()));
                            self.started = true;
                            Poll::Pending
                        },
                        Err(e) => Poll::Ready(Err(Box::new(e))),
                    }
                },
                true => {
                    match unsafe {WaitForSingleObject(self.handle, 0)} {
                        WAIT_OBJECT_0 => Poll::Ready(Ok(())),
                        WAIT_TIMEOUT => Poll::Pending,
                        _ => Poll::Ready(Err(Box::new(AsyncError::new("Error waiting for the timer")))),
                    }
                }
            }
        }
    }

    impl Drop for TimerFuture {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.handle).expect("Failed to close timer handle"); }
        }
    }
}

pub mod network {
    use std::{io::{self, ErrorKind}, net::SocketAddrV4, os::raw::c_void, task::Poll};
    use windows::Win32::{Foundation::{CloseHandle, HANDLE}, Networking::WinSock::{AF_INET, FD_ACCEPT, FD_READ, FIONBIO, IN_ADDR, IPPROTO_TCP, SEND_RECV_FLAGS, SOCK_STREAM, SOCKADDR, SOCKADDR_IN, SOCKET, WSACreateEvent, WSADATA, WSAEVENT, WSAEWOULDBLOCK, WSAEventSelect, WSAGetLastError, WSAStartup, accept, bind, closesocket, ioctlsocket, listen, recv, socket}};

    use futures::{AsyncRead, AsyncWrite, Stream};

    use crate::async_io::{Event, event_loop, services::windows_utils};

    pub struct TcpListner {
        socket: SOCKET,
    }

    impl TcpListner {
        pub async fn bind(addr: &'static str) -> io::Result<TcpListner> {
            unsafe {
                let mut wsdata = WSADATA::default();
                match WSAStartup((2 << 8) | 2, &mut wsdata as *mut WSADATA) {
                    e if e != 0 => panic!("Failed to init WSA with error: {}", WSAGetLastError().0),
                    _ => (),
                };
            }

            let socket = unsafe { socket(AF_INET.0 as i32, SOCK_STREAM, IPPROTO_TCP.0) }.unwrap();

            SocketBindFuture::new(socket, addr).await?;

            // Make the socket non blocking
            unsafe {
                let mut temp = 1u32;
                if ioctlsocket(socket, FIONBIO, &mut temp as *mut u32 ) != 0 {
                    panic!("Failed to set the socket to non blocking with error: {}", WSAGetLastError().0);
                };
            };

            match unsafe { listen(socket, 4) } {
                0 => Ok(TcpListner {
                    socket
                }),
                _ => Err(io::Error::from(io::ErrorKind::Other))
            }
            
            
        }

        pub async fn incoming(&self) -> io::Result<Incoming> {
            Ok(Incoming { socket: &self.socket })
        }

        pub async fn accept(&self) -> io::Result<TcpStream> {
            let future = SocketAcceptFuture::new(self.socket);

            future.await
        }
    }

    pub struct TcpStream {
        socket: SOCKET,
        wsa_read_event: WSAEVENT,
    }

    impl TcpStream {
        pub fn new(socket: SOCKET) -> TcpStream {
            TcpStream { socket, wsa_read_event: unsafe { WSACreateEvent().expect("Failed to create WSA event handle") } }
        }
    }

    impl AsyncRead for TcpStream {
        fn poll_read(
            self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &mut [u8],
        ) -> Poll<io::Result<usize>> {
            match unsafe { recv(self.socket, buf, SEND_RECV_FLAGS(0)) } {
                n if n >= 0 => {
                    Poll::Ready(Ok(n as usize))
                },
                _ => {
                    match unsafe {WSAGetLastError()}.0 {
                        e if e == WSAEWOULDBLOCK.0 => {
                            if unsafe { WSAEventSelect(self.socket, Some(self.wsa_read_event), FD_READ as i32) } != 0 {
                                return Poll::Ready(Err(io::Error::from_raw_os_error(unsafe {WSAGetLastError()}.0)));
                            }

                            let waker = cx.waker();
                            event_loop::push(Event::new(HANDLE(self.wsa_read_event.0 as *mut c_void), waker.clone()));
                            Poll::Pending
                        },
                        e => Poll::Ready(Err(io::Error::from_raw_os_error(e))),
                    }
                }
            }
        }
    }

    impl AsyncWrite for TcpStream {
        fn poll_write(
            self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            todo!()
        }
    
        fn poll_flush(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<io::Result<()>> {
            todo!()
        }
    
        fn poll_close(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<io::Result<()>> {
            todo!()
        }
    }

    impl Drop for TcpStream {
        fn drop(&mut self) {
            unsafe { CloseHandle(HANDLE(self.wsa_read_event.0 as *mut c_void)).expect("Failed to close socket read event handle"); }
            match unsafe { closesocket(self.socket) } {
                0 => (),
                _ => panic!("Failed to close the socket of the stream"),
            }
        }
    }

    pub struct Incoming<'a> {
        socket: &'a SOCKET,
    }

    impl<'a> Stream for Incoming<'a> {
        type Item = TcpStream;
    
        fn poll_next(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<Self::Item>> {
            todo!()
        }
    }

    struct SocketBindFuture {
        socket: SOCKET,
        addr: &'static str,
    }

    impl SocketBindFuture {
        fn new(socket: SOCKET, addr: &'static str) -> SocketBindFuture {
            SocketBindFuture { socket, addr }
        }
    }

    impl Future for SocketBindFuture {
        type Output = Result<(), io::Error>;
    
        fn poll(self: std::pin::Pin<&mut Self>, _: &mut std::task::Context<'_>) -> std::task::Poll<Self::Output> {
            let addr_v4 = match self.addr.parse::<SocketAddrV4>() {
                Ok(a) => a,
                Err(e) => return Poll::Ready(Err(io::Error::new(ErrorKind::Other, e))),
            };
            let ip_addr = addr_v4.ip();
            
            let in_addr = IN_ADDR::from(*ip_addr);
            let mut addr = SOCKADDR_IN::default();
            addr.sin_addr = in_addr;
            addr.sin_family = AF_INET;
            addr.sin_port = addr_v4.port().to_be();
            match unsafe {bind(self.socket, &addr as *const SOCKADDR_IN as *const SOCKADDR, size_of::<SOCKADDR_IN>() as i32)} {
                0 => Poll::Ready(Ok(())),
                _ => Poll::Ready(Err(io::Error::from(io::ErrorKind::Other)))
            }
        }
    }

    struct SocketAcceptFuture {
        socket: SOCKET,
        wsa_event: WSAEVENT,
    }

    impl SocketAcceptFuture {
        pub fn new(socket: SOCKET) -> SocketAcceptFuture {
            SocketAcceptFuture { socket, wsa_event: unsafe { WSACreateEvent().expect("Failed to create WSA event handle") }}
        }
    }

    impl Future for SocketAcceptFuture {
        type Output = io::Result<TcpStream>;
    
        fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
            match unsafe { accept(self.socket, None, None) } {
                Ok(s) => {
                    Poll::Ready(Ok(TcpStream::new(s)))
                },
                Err(error) => {
                    match windows_utils::error::from_hresult(error.code().0) {
                        e if e == WSAEWOULDBLOCK.0 => {
                            if unsafe { WSAEventSelect(self.socket, Some(self.wsa_event), FD_ACCEPT as i32) } != 0 {
                                return Poll::Ready(Err(io::Error::from_raw_os_error(unsafe {WSAGetLastError()}.0)));
                            }

                            let waker = cx.waker();
                            event_loop::push(Event::new(HANDLE(self.wsa_event.0 as *mut c_void), waker.clone()));
                            Poll::Pending
                        },
                        _ => Poll::Ready(Err(io::Error::from_raw_os_error(error.code().0))),
                    }
                }
            }
        }
    }

    impl Drop for SocketAcceptFuture {
        fn drop(&mut self) {
            unsafe { CloseHandle(HANDLE(self.wsa_event.0 as *mut c_void)).expect("Failed to close socket accept event handle"); }
        }
    }
}
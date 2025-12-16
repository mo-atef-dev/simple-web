use std::{
    io::{self, ErrorKind},
    net::SocketAddrV4,
    os::raw::c_void,
    task::Poll,
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Networking::WinSock::{
        AF_INET, FD_ACCEPT, FD_READ, FIONBIO, IN_ADDR, IPPROTO_TCP, SEND_RECV_FLAGS, SOCK_STREAM,
        SOCKADDR, SOCKADDR_IN, SOCKET, WSACreateEvent, WSADATA, WSAEVENT, WSAEWOULDBLOCK,
        WSAEventSelect, WSAStartup, accept, bind, closesocket, ioctlsocket,
        listen, recv, socket,
    },
};

use futures::{AsyncRead, AsyncWrite, FutureExt, Stream};

use crate::async_io::{Event, event_loop, services::windows_utils};

pub struct TcpListner {
    socket: SOCKET,
}

impl TcpListner {
    pub async fn bind(addr: &'static str) -> io::Result<TcpListner> {
        unsafe {
            let mut wsdata = WSADATA::default();
            match WSAStartup((2 << 8) | 2, &mut wsdata as *mut WSADATA) {
                0 => (),
                _ => panic!("Failed to init WSA with error: {}", io::Error::last_os_error()),
            };
        }

        let socket = unsafe { socket(AF_INET.0 as i32, SOCK_STREAM, IPPROTO_TCP.0) }.unwrap();

        SocketBindFuture::new(socket, addr).await?;

        // Make the socket non blocking
        unsafe {
            let mut temp = 1u32;
            if ioctlsocket(socket, FIONBIO, &mut temp as *mut u32) != 0 {
                panic!(
                    "Failed to set the socket to non blocking with error: {}",
                    io::Error::last_os_error()
                );
            };
        };

        match unsafe { listen(socket, 4) } {
            0 => Ok(TcpListner { socket }),
            _ => Err(io::Error::from(io::ErrorKind::Other)),
        }
    }

    pub fn incoming(&'_ self) -> Incoming<'_> {
        Incoming {
            listener: &self,
        }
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
        TcpStream {
            socket,
            wsa_read_event: unsafe { WSACreateEvent().expect("Failed to create WSA event handle") },
        }
    }
}

impl AsyncRead for TcpStream {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        match unsafe { recv(self.socket, buf, SEND_RECV_FLAGS(0)) } {
            n if n >= 0 => Poll::Ready(Ok(n as usize)),
            _ => match io::Error::last_os_error().kind() {
                ErrorKind::WouldBlock => {
                    if unsafe {
                        WSAEventSelect(self.socket, Some(self.wsa_read_event), FD_READ as i32)
                    } != 0
                    {
                        return Poll::Ready(Err(io::Error::last_os_error()));
                    }

                    let waker = cx.waker();
                    event_loop::push(Event::new(
                        HANDLE(self.wsa_read_event.0 as *mut c_void),
                        waker.clone(),
                    ));
                    Poll::Pending
                }
                e => Poll::Ready(Err(io::Error::from(e))),
            },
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

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<io::Result<()>> {
        todo!()
    }

    fn poll_close(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<io::Result<()>> {
        todo!()
    }
}

impl Drop for TcpStream {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(HANDLE(self.wsa_read_event.0 as *mut c_void))
                .expect("Failed to close socket read event handle");
        }
        match unsafe { closesocket(self.socket) } {
            0 => (),
            _ => panic!("Failed to close the socket of the stream"),
        }
    }
}

pub struct Incoming<'a> {
    listener: &'a TcpListner,
}

impl<'a> Stream for Incoming<'a> {
    type Item = io::Result<TcpStream>;

    fn poll_next(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        let mut future = SocketAcceptFuture::new(self.listener.socket);

        match future.poll_unpin(cx)  {
            Poll::Ready(Ok(stream)) => Poll::Ready(Some(Ok(stream))),
            Poll::Ready(Err(e)) => {
                if e.kind() == ErrorKind::Interrupted {
                    return Poll::Ready(None);
                }
                Poll::Ready(Some(Err(e)))
            },
            Poll::Pending => Poll::Pending,
        }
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

    fn poll(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        let addr_v4 = match self.addr.parse::<SocketAddrV4>() {
            Ok(a) => a,
            Err(e) => return Poll::Ready(Err(io::Error::new(ErrorKind::InvalidInput, e))),
        };
        let ip_addr = addr_v4.ip();

        let in_addr = IN_ADDR::from(*ip_addr);
        let mut addr = SOCKADDR_IN::default();
        addr.sin_addr = in_addr;
        addr.sin_family = AF_INET;
        addr.sin_port = addr_v4.port().to_be();
        match unsafe {
            bind(
                self.socket,
                &addr as *const SOCKADDR_IN as *const SOCKADDR,
                size_of::<SOCKADDR_IN>() as i32,
            )
        } {
            0 => Poll::Ready(Ok(())),
            _ => Poll::Ready(Err(io::Error::last_os_error())),
        }
    }
}

struct SocketAcceptFuture {
    socket: SOCKET,
    wsa_event: WSAEVENT,
}

impl SocketAcceptFuture {
    pub fn new(socket: SOCKET) -> SocketAcceptFuture {
        SocketAcceptFuture {
            socket,
            wsa_event: unsafe { WSACreateEvent().expect("Failed to create WSA event handle") },
        }
    }
}

impl Future for SocketAcceptFuture {
    type Output = io::Result<TcpStream>;

    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        match unsafe { accept(self.socket, None, None) } {
            Ok(s) => Poll::Ready(Ok(TcpStream::new(s))),
            Err(error) => match windows_utils::error::from_hresult(error.code().0) {
                e if e == WSAEWOULDBLOCK.0 => {
                    if unsafe {
                        WSAEventSelect(self.socket, Some(self.wsa_event), FD_ACCEPT as i32)
                    } != 0
                    {
                        return Poll::Ready(Err(io::Error::last_os_error()));
                    }

                    let waker = cx.waker();
                    event_loop::push(Event::new(
                        HANDLE(self.wsa_event.0 as *mut c_void),
                        waker.clone(),
                    ));
                    Poll::Pending
                }
                _ => Poll::Ready(Err(io::Error::from_raw_os_error(error.code().0))),
            },
        }
    }
}

impl Drop for SocketAcceptFuture {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(HANDLE(self.wsa_event.0 as *mut c_void))
                .expect("Failed to close socket accept event handle");
        }
    }
}

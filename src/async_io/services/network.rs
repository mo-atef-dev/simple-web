use std::{
    io::{self, ErrorKind, Read, Write},
    net::{self, SocketAddr, SocketAddrV4},
    os::{raw::c_void, windows::{io::{AsRawSocket, FromRawSocket}, raw}},
    task::Poll,
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Networking::WinSock::{
        AF_INET, FD_ACCEPT, FD_CLOSE, FD_READ, FD_WRITE, FIONBIO, IN_ADDR, IPPROTO_TCP, SOCK_STREAM, SOCKADDR, SOCKADDR_IN, SOCKET, WSACloseEvent, WSAEVENT, WSAEventSelect, bind, ioctlsocket, listen, socket
    },
};

use futures::{AsyncRead, AsyncWrite, FutureExt, Stream};

use crate::async_io::{Event, event_loop, services::base::{self, wsa::{create_event, event_select}}};

pub struct TcpListener {
    std_listener: net::TcpListener,
}

impl TcpListener {
    pub async fn bind(addr: String) -> io::Result<TcpListener> {
        base::wsa::init_network().expect("Failed to init WSA");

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
            0 => Ok(TcpListener {
                std_listener: unsafe { net::TcpListener::from_raw_socket(socket.0 as raw::SOCKET)}
            }),
            _ => Err(io::Error::last_os_error()),
        }
    }

    pub fn incoming(&'_ self) -> Incoming<'_> {
        Incoming::new(&self)
    }

    pub async fn accept(&self) -> io::Result<TcpStream> {
        let future = SocketAcceptFuture::new(&self.std_listener);

        future.await
    }
}

impl Drop for TcpListener {
    fn drop(&mut self) {
        base::wsa::deinit_network().expect("Failed to cleanup WSA")
    }
}

pub struct TcpStream {
    socket: SOCKET,
    std_stream: std::net::TcpStream,
    wsa_read_event: WSAEVENT,
    wsa_write_event: WSAEVENT,
    wsa_shutdown_event: WSAEVENT,
}

impl From<net::TcpStream> for TcpStream {
    fn from(value: net::TcpStream) -> Self {
        base::wsa::init_network().expect("Failed to init WSA");
        let socket = SOCKET(value.as_raw_socket() as usize);
        TcpStream {
            socket,
            std_stream: value,
            wsa_read_event: create_event().expect("Failed to create WSA event"),
            wsa_write_event: create_event().expect("Failed to create WSA event"),
            wsa_shutdown_event: create_event().expect("Failed to create WSA event"),
        }
    }
}

impl AsyncRead for TcpStream {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        match self.std_stream.read(buf) {
            Ok(n) => Poll::Ready(Ok(n)),
            Err(e) => match e.kind() {
                ErrorKind::WouldBlock => {
                    match event_select(self.socket, self.wsa_read_event, FD_READ) {
                        Ok(_) => {
                            let waker = cx.waker();
                            event_loop::push(Event::from_handle(
                                HANDLE(self.wsa_read_event.0 as *mut c_void),
                                waker.clone(),
                            ));
                            Poll::Pending
                        }
                        Err(e) => Poll::Ready(Err(e))
                    }
                },
                ErrorKind::Interrupted => Poll::Pending,
                e => Poll::Ready(Err(io::Error::from(e))),
            },
        }
    }
}

impl AsyncWrite for TcpStream {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.std_stream.write(buf) {
            Ok(n) => Poll::Ready(Ok(n)),
            Err(e) => match e.kind() {
                ErrorKind::WouldBlock => {
                    match event_select(self.socket, self.wsa_write_event, FD_WRITE) {
                        Ok(_) => {
                            let waker = cx.waker();
                            event_loop::push(Event::from_handle(
                                HANDLE(self.wsa_write_event.0 as *mut c_void),
                                waker.clone(),
                            ));
                            Poll::Pending
                        }
                        Err(e) => Poll::Ready(Err(e))
                    }
                },
                ErrorKind::Interrupted => Poll::Pending,
                e => Poll::Ready(Err(io::Error::from(e))),
            },
        }
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> Poll<io::Result<()>> {
        match self.std_stream.flush() {
            Ok(n) => Poll::Ready(Ok(n)),
            Err(e) => Poll::Ready(Err(io::Error::from(e))),
        }
    }

    fn poll_close(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<io::Result<()>> {
        match self.std_stream.shutdown(net::Shutdown::Write) {
            Ok(_) => Poll::Ready(Ok(())),
            Err(e) => match e.kind() {
                ErrorKind::WouldBlock => {
                    match event_select(self.socket, self.wsa_shutdown_event, FD_CLOSE) {
                        Ok(_) => {
                            let waker = cx.waker();
                            event_loop::push(Event::from_handle(
                                HANDLE(self.wsa_shutdown_event.0 as *mut c_void),
                                waker.clone(),
                            ));
                            Poll::Pending
                        }
                        Err(e) => Poll::Ready(Err(e))
                    }
                },
                ErrorKind::Interrupted => Poll::Pending,
                e => Poll::Ready(Err(io::Error::from(e))),
            },
        }
    }
}

impl Drop for TcpStream {
    fn drop(&mut self) {
        base::wsa::deinit_network().expect("Failed to cleanup WSA");
        unsafe {
            if WSAEventSelect(self.socket, None, 0) != 0 {
                panic!("Failed to remove event from socket: {:?}",
                    io::Error::last_os_error());
            }

            CloseHandle(HANDLE(self.wsa_read_event.0 as *mut c_void))
                .expect("Failed to close socket read event handle");

            event_loop::remove_by_handle(self.wsa_read_event.0);
        }
    }
}

impl TcpStream {
    pub fn peer_addr(&self) -> io::Result<SocketAddrV4> {
        let peer_addr = self.std_stream.peer_addr()?;
        if let SocketAddr::V4(v4_addr) = peer_addr {
            Ok(v4_addr)
        } else {
            Err(io::Error::from(io::ErrorKind::AddrNotAvailable))
        }
    }
}

pub struct Incoming<'a> {
    listener: &'a TcpListener,
    future: SocketAcceptFuture<'a>,
}

impl<'a> Incoming<'a> {
    pub fn new(listener: &'a TcpListener) -> Incoming<'a> {
        Incoming { listener, future: SocketAcceptFuture::new(&listener.std_listener) }
    }
}

impl<'a> Stream for Incoming<'a> {
    type Item = io::Result<TcpStream>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        match self.as_mut().future.poll_unpin(cx)  {
            Poll::Ready(Ok(stream)) => {
                // Replace the future so next time a new future is polled.
                // This is because in Rust the future behaviour is undefined if polled again after returning ready.
                self.as_mut().future = SocketAcceptFuture::new(&self.listener.std_listener);
                Poll::Ready(Some(Ok(stream)))
            },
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
    addr: String,
}

impl SocketBindFuture {
    fn new(socket: SOCKET, addr: String) -> SocketBindFuture {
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

struct SocketAcceptFuture<'a> {
    listener: &'a net::TcpListener,
    wsa_event: WSAEVENT,
}

impl<'a> SocketAcceptFuture<'a> {
    pub fn new(listener: &'_ net::TcpListener) -> SocketAcceptFuture<'_> {
        SocketAcceptFuture {
            listener,
            wsa_event: create_event().expect("Failed to create WSA event"),
        }
    }
}

impl Future for SocketAcceptFuture<'_> {
    type Output = io::Result<TcpStream>;

    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        let socket = SOCKET(self.listener.as_raw_socket() as usize);
        match self.listener.accept() {
            Ok((stream, _)) => Poll::Ready(Ok(TcpStream::from(stream))),
            Err(error) => match error.kind() {
                ErrorKind::WouldBlock => {
                    if unsafe {
                        WSAEventSelect(socket, Some(self.wsa_event), FD_ACCEPT as i32)
                    } != 0
                    {
                        return Poll::Ready(Err(io::Error::last_os_error()));
                    }

                    let waker = cx.waker();
                    event_loop::push(Event::from_handle(
                        HANDLE(self.wsa_event.0 as *mut c_void),
                        waker.clone(),
                    ));
                    Poll::Pending
                }
                _ => Poll::Ready(Err(io::Error::last_os_error())),
            },
        }
    }
}

impl Drop for SocketAcceptFuture<'_> {
    fn drop(&mut self) {
        let socket = SOCKET(self.listener.as_raw_socket() as usize);
        unsafe {
            if WSAEventSelect(socket, None, 0) != 0 {
                panic!("Failed to remove accept event from listening socket: {:?}",
                    io::Error::last_os_error());
            }
            WSACloseEvent(self.wsa_event)
                .expect("Failed to close socket accept event handle");

            event_loop::remove_by_handle(self.wsa_event.0);
        }
    }
}

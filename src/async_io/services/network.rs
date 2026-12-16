use std::{
    io::{self, ErrorKind, },
    net::{self, SocketAddrV4},
    os::windows::io::AsRawSocket,
    task::Poll,
};
use windows::Win32::
    Networking::WinSock::{
        SOCKET, WSAEventSelect, 
    }
;

use futures::{AsyncRead, AsyncWrite, FutureExt, Stream};

use crate::async_io::{platform::{self, AsyncResult}};

pub struct TcpListener {
    platform_listener: platform::net::TcpListener,
}

impl TcpListener {
    pub fn bind(addr: String) -> io::Result<TcpListener> {
        let l = platform::net::TcpListener::bind(addr)?;

        Ok(TcpListener {
            platform_listener: l
        })
    }

    pub fn incoming(&'_ self) -> Incoming<'_> {
        Incoming::new(&self)
    }

    pub async fn accept(&self) -> io::Result<TcpStream> {
        let future = SocketAcceptFuture::new(&self.platform_listener);

        future.await
    }
}

pub struct TcpStream {
    platform_stream: platform::net::TcpStream
}

impl From<platform::net::TcpStream> for TcpStream {
    fn from(value: platform::net::TcpStream) -> Self {
        TcpStream {
            platform_stream: value
        }
    }
}

impl AsyncRead for TcpStream {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        match self.platform_stream.read(buf) {
            AsyncResult::Completed(Ok(n)) => Poll::Ready(Ok(n)),
            AsyncResult::Completed(Err(e)) => Poll::Ready(Err(e)),
            AsyncResult::Wait(mut event) => {
                let waker = cx.waker().clone();
                event.set_continuation(move || {
                    waker.wake();
                });
                platform::event_loop::push(event);
                Poll::Pending
            }
        }
    }
}

impl AsyncWrite for TcpStream {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.platform_stream.write(buf) {
            AsyncResult::Completed(Ok(n)) => Poll::Ready(Ok(n)),
            AsyncResult::Completed(Err(e)) => match e.kind() {
                ErrorKind::Interrupted => Poll::Pending,
                e => Poll::Ready(Err(io::Error::from(e))),
            },
            AsyncResult::Wait(mut event) => {
                let waker = cx.waker().clone();
                event.set_continuation(move || {
                    waker.wake();
                });
                platform::event_loop::push(event);
                Poll::Pending
            }
        }
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> Poll<io::Result<()>> {
        match self.platform_stream.flush() {
            AsyncResult::Completed(Ok(n)) => Poll::Ready(Ok(n)),
            AsyncResult::Completed(Err(e)) => Poll::Ready(Err(io::Error::from(e))),
            AsyncResult::Wait(_) => panic!("Flush is synchronous")
        }
    }

    fn poll_close(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<io::Result<()>> {
        match self.platform_stream.shutdown(net::Shutdown::Write) {
            AsyncResult::Completed(Ok(_)) => Poll::Ready(Ok(())),
            AsyncResult::Completed(Err(e)) => match e.kind() {
                ErrorKind::Interrupted => Poll::Pending,
                e => Poll::Ready(Err(io::Error::from(e))),
            },
            AsyncResult::Wait(mut event) => {
                let waker = cx.waker().clone();
                event.set_continuation(move || {
                    waker.wake();
                });
                platform::event_loop::push(event);
                Poll::Pending
            }
        }
    }
}

impl TcpStream {
    pub fn peer_addr(&self) -> io::Result<SocketAddrV4> {
        self.platform_stream.peer_addr()
    }
}

pub struct Incoming<'a> {
    listener: &'a TcpListener,
    future: SocketAcceptFuture<'a>,
}

impl<'a> Incoming<'a> {
    pub fn new(listener: &'a TcpListener) -> Incoming<'a> {
        Incoming { listener, future: SocketAcceptFuture::new(&listener.platform_listener) }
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
                self.as_mut().future = SocketAcceptFuture::new(&self.listener.platform_listener);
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

struct SocketAcceptFuture<'a> {
    listener: &'a platform::net::TcpListener
}

impl<'a> SocketAcceptFuture<'a> {
    pub fn new(listener: &'_ platform::net::TcpListener) -> SocketAcceptFuture<'_> {
        SocketAcceptFuture {
            listener
        }
    }
}

impl Future for SocketAcceptFuture<'_> {
    type Output = io::Result<TcpStream>;

    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        match self.listener.accept() {
            AsyncResult::Completed(Ok(stream)) => Poll::Ready(Ok(TcpStream::from(stream))),
            AsyncResult::Completed(Err(e)) => Poll::Ready(Err(e)),
            AsyncResult::Wait(mut event) => {
                let waker = cx.waker().clone();
                event.set_continuation(move || {
                    waker.wake();
                });
                // Register the event to the event loop
                platform::event_loop::push(event);
                Poll::Pending
            }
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
        }
    }
}

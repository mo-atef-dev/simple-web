use std::{io::{self, Read, Write}, net::{Shutdown, SocketAddr, SocketAddrV4}, os::windows::io::AsRawSocket};

use windows::Win32::Networking::WinSock::{FD_ACCEPT, FD_CLOSE, FD_READ, FD_WRITE, SOCKET, WSACreateEvent, WSAEventSelect};

use crate::async_io::platform::{AsyncResult, Event};



pub struct TcpListener {
    std_listener: std::net::TcpListener
}

impl TcpListener {
    pub fn bind(addr: String) -> io::Result<TcpListener> {
        match std::net::TcpListener::bind(addr) {
            Ok(l) => {
                l.set_nonblocking(true)?;
                Ok(TcpListener {
                    std_listener: l
                })
            },
            Err(e) => Err(e),
        }
    }

    pub fn accept(&self) -> AsyncResult<io::Result<TcpStream>> {
        match self.std_listener.accept() {
            Ok((stream, _)) => {
                AsyncResult::Completed(Ok(TcpStream::try_from(stream).unwrap()))
            },
            Err(e) => match e.kind() {
                io::ErrorKind::WouldBlock => {
                    let event_handle = unsafe { WSACreateEvent() };
                    match event_handle {
                        Ok(event_handle) => {
                            let event = Event::from_os_handle(event_handle.0);
                            let socket = SOCKET(self.std_listener.as_raw_socket() as usize);

                            if unsafe {
                                WSAEventSelect(socket, Some(event_handle), FD_ACCEPT as i32)
                            } != 0
                            {
                                 return AsyncResult::Completed(Err(io::Error::last_os_error()));
                            }

                            AsyncResult::Wait(event)
                        },
                        Err(_) => AsyncResult::Completed(Err(io::Error::last_os_error())),
                    }
                },
                _ => AsyncResult::Completed(Err(e))
            },
        }
    }
}

impl AsRawSocket for TcpListener {
    fn as_raw_socket(&self) -> std::os::windows::prelude::RawSocket {
        self.std_listener.as_raw_socket()
    }
}

impl Drop for TcpListener {
    fn drop(&mut self) {
        unsafe {
            if WSAEventSelect(SOCKET(self.std_listener.as_raw_socket() as usize), None, 0) != 0 {
                panic!("Failed to remove event from socket: {:?}",
                    io::Error::last_os_error());
            }
        }
    }
}

pub struct TcpStream {
    std_stream: std::net::TcpStream
}

impl TcpStream {
    pub fn read(&mut self, buf: &mut [u8]) -> AsyncResult<io::Result<usize>> {
        match self.std_stream.read(buf) {
            Ok(n) => AsyncResult::Completed(Ok(n)),
            Err(e) => match e.kind() {
                io::ErrorKind::WouldBlock => {
                    let event_handle = unsafe { WSACreateEvent() };
                    match event_handle {
                        Ok(event_handle) => {
                            let event = Event::from_os_handle(event_handle.0);
                            let socket = SOCKET(self.std_stream.as_raw_socket() as usize);

                            if unsafe {
                                WSAEventSelect(socket, Some(event_handle), FD_READ as i32)
                            } != 0
                            {
                                 return AsyncResult::Completed(Err(io::Error::last_os_error()));
                            }

                            AsyncResult::Wait(event)
                        },
                        Err(_) => AsyncResult::Completed(Err(io::Error::last_os_error())),
                    }
                },
                _ => AsyncResult::Completed(Err(e))
            },
        }
    }

    pub fn write(&mut self, buf: &[u8]) -> AsyncResult<io::Result<usize>> {
        match self.std_stream.write(buf) {
            Ok(n) => AsyncResult::Completed(Ok(n)),
            Err(e) => match e.kind() {
                io::ErrorKind::WouldBlock => {
                    let event_handle = unsafe { WSACreateEvent() };
                    match event_handle {
                        Ok(event_handle) => {
                            let event = Event::from_os_handle(event_handle.0);
                            let socket = SOCKET(self.std_stream.as_raw_socket() as usize);

                            if unsafe {
                                WSAEventSelect(socket, Some(event_handle), FD_WRITE as i32)
                            } != 0
                            {
                                 return AsyncResult::Completed(Err(io::Error::last_os_error()));
                            }

                            AsyncResult::Wait(event)
                        },
                        Err(_) => AsyncResult::Completed(Err(io::Error::last_os_error())),
                    }
                },
                _ => AsyncResult::Completed(Err(e))
            },
        }
    }

    pub fn flush(&mut self) -> AsyncResult<io::Result<()>> {
        AsyncResult::Completed(self.std_stream.flush())
    }

    pub fn shutdown(&self, how: Shutdown) -> AsyncResult<io::Result<()>> {
        match self.std_stream.shutdown(how) {
            Ok(_) => AsyncResult::Completed(Ok(())),
            Err(e) => match e.kind() {
                io::ErrorKind::WouldBlock => {
                    let event_handle = unsafe { WSACreateEvent() };
                    match event_handle {
                        Ok(event_handle) => {
                            let event = Event::from_os_handle(event_handle.0);
                            let socket = SOCKET(self.std_stream.as_raw_socket() as usize);

                            if unsafe {
                                WSAEventSelect(socket, Some(event_handle), FD_CLOSE as i32)
                            } != 0
                            {
                                 return AsyncResult::Completed(Err(io::Error::last_os_error()));
                            }

                            AsyncResult::Wait(event)
                        },
                        Err(_) => AsyncResult::Completed(Err(io::Error::last_os_error())),
                    }
                },
                e => AsyncResult::Completed(Err(io::Error::from(e))),
            },
        }
    }

    pub fn peer_addr(&self) -> io::Result<SocketAddrV4> {
        let peer_addr = self.std_stream.peer_addr()?;
        if let SocketAddr::V4(v4_addr) = peer_addr {
            Ok(v4_addr)
        } else {
            Err(io::Error::from(io::ErrorKind::AddrNotAvailable))
        }
    }
}

impl TryFrom<std::net::TcpStream> for TcpStream {
    type Error = io::Error;

    fn try_from(value: std::net::TcpStream) -> Result<Self, Self::Error> {
        value.set_nonblocking(true)?;
        Ok(Self {
            std_stream: value
        })
    }
}

impl Drop for TcpStream {
    fn drop(&mut self) {
        unsafe {
            if WSAEventSelect(SOCKET(self.std_stream.as_raw_socket() as usize), None, 0) != 0 {
                panic!("Failed to remove event from socket: {:?}",
                    io::Error::last_os_error());
            }
        }
    }
}
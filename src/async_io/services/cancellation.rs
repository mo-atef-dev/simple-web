use std::{pin::Pin, task::{Context, Poll}};

use futures::{FutureExt, io};

use crate::async_io::platform::{Event, event_loop};

pub enum CancelResult<T> {
    Ok(T),
    Cancelled
}

pub struct CancellationToken {
    event: Event,
    polled: bool,
}

impl CancellationToken {
    pub fn new() -> io::Result<Self> {
        let event = Event::new()?;
        Ok(Self {
            event: event,
            polled: false
        })
    }

    pub fn source(&self) -> CancellationTokenSource {
        CancellationTokenSource {
            event_os_handle: self.event.handle()
        }
    }
}

pub struct CancellationTokenSource {
    event_os_handle: isize
}

impl CancellationTokenSource {
    pub fn cancel(&self) -> io::Result<()> {
        let event = Event::from_os_handle(self.event_os_handle);
        match event.signal() {
            Ok(_) => Ok(()),
            Err(e) => Err(e)
        }
    }
}

struct CancellationFuture<'a, T: 'a> {
    future: Pin<Box<dyn Future<Output = T> + 'a>>,
    token: CancellationToken
}

pub fn run_with_cancel<'a, T: 'a>(future: impl Future<Output = T> + 'a, token: CancellationToken) -> impl Future<Output = CancelResult<T>> + 'a {
    CancellationFuture {
        future: Box::pin(future),
        token: token
    }
}

impl<'a, T> Future for CancellationFuture<'a, T> {
    type Output = CancelResult<T>;

    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        log::debug!("Polling cancellation future");

        match self.future.as_mut().poll(cx) {
            Poll::Ready(out) => return Poll::Ready(CancelResult::Ok(out)),
            Poll::Pending => (),
        };

        match self.token.poll_unpin(cx) {
            Poll::Ready(_) => return Poll::Ready(CancelResult::Cancelled),
            Poll::Pending => (),
        };

        Poll::Pending
    }
}

impl Future for CancellationToken {
    type Output = std::io::Result<()>;
    
    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if(self.polled == false) {
            let mut copied_event = Event::from_os_handle(self.event.handle());

            let waker = cx.waker().clone();
            copied_event.set_continuation(move || {
                waker.wake();
            });

            event_loop::push(copied_event);
            self.polled = true;
        }

        match self.event.signaled() {
            Ok(true) => Poll::Ready(Ok(())),
            Ok(false) => {
                Poll::Pending
            },
            Err(e) => Poll::Ready(Err(e)),
        }
    }
}
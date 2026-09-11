use std::{pin::Pin, sync::{Arc, Mutex}, task::{Context, Poll}};

use futures::{FutureExt, io};

use crate::async_io::{event_loop, services::base::Event};

pub enum CancelResult<T> {
    Ok(T),
    Cancelled
}

#[derive(Clone)]
pub struct CancellationToken {
    event: Arc<Mutex<Option<Event>>>
}

impl CancellationToken {
    pub fn new() -> Self {
        Self {
            event: Arc::new(Mutex::new(None))
        }
    }

    pub fn source(&self) -> CancellationTokenSource {
        CancellationTokenSource {
            token: self.clone()
        }
    }
}

pub struct CancellationTokenSource {
    token: CancellationToken
}

impl CancellationTokenSource {
    pub fn cancel(&self) -> io::Result<()> {
        let lock = self.token.event.try_lock().unwrap();
        let event = lock.as_ref();

        match event {
            Some(event) => {
                event.set_signaled()?;
                Ok(())
            },
            None => Err(io::Error::new(std::io::ErrorKind::InvalidData, "Token not polled yet"))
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
    
    fn poll(self: std::pin::Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut lock = self.event.try_lock().unwrap();

        match lock.as_ref() {
            None => {
                let event = Event::new(cx.waker().clone());

                event_loop::push(event.clone());
                *lock = Some(event);
            },
            Some(_) => ()
        };

        let event = lock.as_ref().expect("An empty cancellation token event was polled");

        match event.signaled() {
            Ok(true) => Poll::Ready(Ok(())),
            Ok(false) => {
                Poll::Pending
            },
            Err(e) => Poll::Ready(Err(e)),
        }
    }
}
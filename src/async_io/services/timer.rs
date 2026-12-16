use std::task::{Context, Poll};
use std::{error::Error, time};

use crate::async_io::platform::{self, event_loop};
use crate::async_io::platform::timer::Timer;

pub async fn delay(time: time::Duration) -> Result<(), Box<dyn Error>> {
    let timer = TimerFuture::new(time);
    timer.await
}

pub struct TimerFuture {
    platform_timer: Timer
}

impl TimerFuture {
    pub fn new(time: time::Duration) -> TimerFuture {
        TimerFuture {
            platform_timer: Timer::new(time)
        }
    }
}

impl Future for TimerFuture {
    type Output = Result<(), Box<dyn Error>>;

    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.platform_timer.wait_async() {
            platform::AsyncResult::Completed(_) => Poll::Ready(Ok(())),
            platform::AsyncResult::Wait(mut event) => {
                let waker = cx.waker().clone();
                event.set_continuation(move || {
                    waker.wake();
                });
                // Register the event to the event loop
                event_loop::push(event);
                Poll::Pending
            }
        }
    }
}

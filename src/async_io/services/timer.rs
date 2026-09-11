use std::task::{Context, Poll};
use std::{error::Error, time};

use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::{Foundation::HANDLE, System::Threading::*};

use crate::async_io::services::AsyncError;
use crate::async_io::{Event, event_loop};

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
        TimerFuture {
            handle: handle,
            duration: time,
            started: false,
        }
    }
}

impl Future for TimerFuture {
    type Output = Result<(), Box<dyn Error>>;

    fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match self.started {
            false => {
                let due_time = self.duration.as_micros() as i64 * -10;
                match unsafe { SetWaitableTimer(self.handle, &due_time, 0, None, None, false) } {
                    Ok(_) => {
                        let waker = cx.waker();
                        event_loop::push(Event::from_handle(self.handle, waker.clone()));
                        self.started = true;
                        Poll::Pending
                    }
                    Err(e) => Poll::Ready(Err(Box::new(e))),
                }
            }
            true => match unsafe { WaitForSingleObject(self.handle, 0) } {
                WAIT_OBJECT_0 => Poll::Ready(Ok(())),
                WAIT_TIMEOUT => Poll::Pending,
                _ => Poll::Ready(Err(Box::new(AsyncError::new(
                    "Error waiting for the timer",
                )))),
            },
        }
    }
}

impl Drop for TimerFuture {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle)
                .expect("Failed to close timer handle");

            event_loop::remove_by_handle(self.handle.0 as isize);
        }
    }
}

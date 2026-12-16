use std::{os::{raw::c_void}, time};

use futures::io;
use windows::Win32::{Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT}, System::Threading::{CreateWaitableTimerW, SetWaitableTimer, WaitForSingleObject}};

use crate::async_io::platform::{AsyncResult, Event, event_loop};

pub struct Timer {
    handle: isize,
    duration: time::Duration,
    started: bool,
}

impl Timer {
    pub fn new(time: time::Duration) -> Timer {
        let handle = unsafe { CreateWaitableTimerW(None, true, None) }
            .expect("Failed to create timer handle");
        Timer {
            handle: handle.0 as isize,
            duration: time,
            started: false,
        }
    }

    pub fn wait_async(&mut self) -> AsyncResult<io::Result<()>> {
        match self.started {
            false => {
                let due_time = self.duration.as_micros() as i64 * -10;
                match unsafe { SetWaitableTimer(HANDLE(self.handle as *mut c_void), &due_time, 0, None, None, false) } {
                    Ok(_) => {
                        self.started = true;
                        let event = Event::from_os_handle(self.handle);
                        AsyncResult::Wait(event)
                    }
                    Err(_) => AsyncResult::Completed(Err(io::Error::last_os_error())),
                }
            }
            true => match unsafe { WaitForSingleObject(HANDLE(self.handle as *mut c_void), 0) } {
                WAIT_OBJECT_0 => AsyncResult::Completed(Ok(())),
                WAIT_TIMEOUT => {
                    let event = Event::from_os_handle(self.handle);
                    AsyncResult::Wait(event)
                },
                _ => AsyncResult::Completed(Err(io::Error::new(io::ErrorKind::Other, "Error waiting for the timer"))),
            },
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(HANDLE(self.handle as *mut c_void))
                .expect("Failed to close timer handle");

            event_loop::remove_by_handle(self.handle);
        }
    }
}
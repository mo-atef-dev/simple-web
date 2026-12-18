use core::fmt;
use std::{io, os::raw::c_void};

use windows::Win32::{Foundation::{HANDLE, WAIT_EVENT, WAIT_FAILED, WAIT_OBJECT_0}, Networking::WinSock::{WSACreateEvent, WSAEVENT}, System::Threading::{INFINITE, WaitForMultipleObjects, WaitForSingleObject}};

pub mod timer;
pub mod net;

pub enum AsyncResult<T> {
    Completed(T),
    Wait(Event)
}

pub struct Event {
    os_handle: isize,
    continuation: Option<Box<dyn FnOnce() -> ()>>
}

impl fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Event").field("os_handle", &self.os_handle).field("continuation", &self.continuation.is_some()).finish()
    }
}

impl Event {
    pub fn new() -> io::Result<Event> {
        let event_handle = unsafe { WSACreateEvent() }?;
        Ok(Event {
            os_handle: event_handle.0,
            continuation: None
        })
    }

    pub fn from_os_handle(os_handle: isize) -> Event {
        Event { os_handle: os_handle, continuation: None}
    }

    pub fn set_continuation<T: FnOnce() -> () + 'static>(&mut self, continuation: T) {
        self.continuation.replace(Box::new(continuation));
    }

    pub fn signal(&self) -> io::Result<()> {
        match unsafe { windows::Win32::Networking::WinSock::WSASetEvent(WSAEVENT(self.os_handle)) } {
            Ok(_) => Ok(()),
            Err(_) => Err(io::Error::last_os_error()),
        }
    }

    pub fn handle(&self) -> isize {
        self.os_handle
    }

    pub fn continuation(self) {
        if let Some(c) = self.continuation {
            c();
        }
    }
    
    pub fn signaled(&self) -> Result<bool, io::Error> {
        match unsafe { WaitForSingleObject(HANDLE(self.os_handle as *mut c_void), 0) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_FAILED => Err(io::Error::last_os_error()),
            _ => Ok(false),
        }
    }
}

pub fn wait_for_event(events: &mut Vec<Event>) -> io::Result<Option<Event>> {
    if events.len() < 1 {
        log::debug!("No events to to wait for");
        return Ok(None);
    }

    // Generate an OS handle array from the events
    let handles = events.iter().map(|e| HANDLE(e.os_handle as *mut c_void)).collect::<Vec<_>>();
    log::debug!("Waiting for handles: {:?}", handles);

    // Block until an OS handle is signaled
    match unsafe { WaitForMultipleObjects(handles.as_slice(), false, INFINITE) } {
        WAIT_EVENT(e) if e >= WAIT_OBJECT_0.0 && e < WAIT_OBJECT_0.0 + handles.len() as u32 => {
            // Remove the event and return it
            let i = (e - WAIT_OBJECT_0.0) as usize;
            let event = events.remove(i);

            Ok(Some(event))
        }
        WAIT_FAILED => {
            Err(io::Error::last_os_error())
        }
        _ => Ok(None)
    }
}

pub mod event_loop {
    use std::{cell::RefCell, io::ErrorKind};
    use futures::io;
    use crate::async_io::platform::Event;

    thread_local! {
        static EVENT_ARRAY: RefCell<Vec<Event>> = RefCell::new(Vec::new());
    }

    pub fn push(event: Event) {
        EVENT_ARRAY.with_borrow_mut(|v| {
            v.push(event);
        });
    }

    pub fn with_events<R>(f: impl FnOnce(&mut Vec<Event>) -> R) -> R {
        EVENT_ARRAY.with_borrow_mut(|v| f(v))
    }

    pub fn remove_by_handle(handle: isize) {
        EVENT_ARRAY.with_borrow_mut(|v| {
            v.retain(|e| e.os_handle != handle);
        });
    }
}
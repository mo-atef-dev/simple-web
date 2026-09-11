pub mod wsa {
    use std::io;

    use windows::Win32::
        Networking::WinSock::{
            SOCKET, WSACreateEvent, WSADATA, WSAEVENT,
            WSAEventSelect, WSAStartup,
        }
    ;

    pub fn event_select(
        socket: SOCKET,
        wsa_event_object: WSAEVENT,
        event_flag: u32,
    ) -> io::Result<()> {
        match unsafe { WSAEventSelect(socket, Some(wsa_event_object), event_flag as i32) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    }

    pub fn set_event(wsa_event_object: WSAEVENT) -> io::Result<()> {
        match unsafe { windows::Win32::Networking::WinSock::WSASetEvent(wsa_event_object) } {
            Ok(_) => Ok(()),
            Err(_) => Err(io::Error::last_os_error()),
        }
    }

    pub fn create_event() -> io::Result<WSAEVENT> {
        match unsafe { WSACreateEvent() } {
            Ok(event) => Ok(event),
            _ => Err(io::Error::last_os_error()),
        }
    }

    pub fn init_network() -> io::Result<()> {
        unsafe {
            let mut wsdata = WSADATA::default();
            match WSAStartup((2 << 8) | 2, &mut wsdata as *mut WSADATA) {
                0 => Ok(()),
                _ => Err(io::Error::last_os_error()),
            }
        }
    }

    pub fn deinit_network() -> io::Result<()> {
        Ok(())
    }
}

use std::{cell::RefMut, io, os::raw::c_void, task::Waker};

use windows::Win32::{
    Foundation::{HANDLE, WAIT_EVENT, WAIT_FAILED, WAIT_OBJECT_0}, System::Threading::{INFINITE, WaitForMultipleObjects},
};

#[derive(Debug)]
#[derive(Clone)]
pub struct Event {
    handle: HANDLE,
    waker: Waker,
}

impl Event {
    pub fn from_handle(handle: HANDLE, waker: Waker) -> Event {
        Event { handle, waker }
    }

    pub fn new(waker: Waker) -> Event {
        let handle = wsa::create_event().expect("Failed to create WSAEvent");

        log::debug!("Created an event with handle {}", handle.0);

        Event { handle: HANDLE(handle.0 as *mut c_void), waker }
    }

    pub fn new_raw_handle() -> isize {
        let handle = wsa::create_event().expect("Failed to create WSAEvent");
        handle.0
    }

    pub fn os_handle(&self) -> isize {
        self.handle.0 as isize
    }

    pub fn set_signaled(&self) -> io::Result<()> {
        use windows::Win32::Networking::WinSock::WSAEVENT;
        wsa::set_event(WSAEVENT(self.handle.0 as isize))
    }

    pub fn signaled(&self) -> io::Result<bool> {
        let handles = [self.handle];

        match unsafe { WaitForMultipleObjects(&handles, false, 0) } {
            WAIT_EVENT(e) if e >= WAIT_OBJECT_0.0 && e < WAIT_OBJECT_0.0 + handles.len() as u32 => {
                Ok(true)
            }
            WAIT_FAILED => {
                Err(io::Error::last_os_error())
            }
            _ => Ok(false)
        }
    }

    pub fn waker(self) -> Waker {
        self.waker
    }
}


/// This function blocks until one of the events in the given event vector is awaken.
/// If multiple events are awakened at the same time, only one  of them is returned.
/// The other one will remain in the vector (in its signaled state) until it is returned by
/// a subsequent call to the function.
///
/// # Errors
///
/// This function will return an error if .
pub fn wait_for_events(events: &mut RefMut<'_, Vec<Event>>) -> io::Result<Option<Event>> {
    if events.len() < 1 {
        log::debug!("No events to to wait for");
        return Ok(None);
    }

    let handles = events.iter().map(|e| e.handle).collect::<Vec<_>>();
    log::debug!("Waiting for handles: {:?}", handles);
    match unsafe { WaitForMultipleObjects(handles.as_slice(), false, INFINITE) } {
        WAIT_EVENT(e) if e >= WAIT_OBJECT_0.0 && e < WAIT_OBJECT_0.0 + handles.len() as u32 => {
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
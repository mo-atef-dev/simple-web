use std::{cell::RefCell, collections::{BTreeMap, VecDeque}, pin::Pin, rc::Rc, sync::{Arc, Mutex}, task::{Context, Poll, Wake, Waker}};
use core::future::Future;
use windows::Win32::{Foundation::{GetLastError, HANDLE, WAIT_EVENT, WAIT_FAILED, WAIT_OBJECT_0}, System::Threading::{INFINITE, WaitForMultipleObjects}};

thread_local! {
    static EVENT_ARRAY: Rc<RefCell<Vec<Event>>> = Rc::new(RefCell::new(Vec::new()));
}

struct Event {
    handle: HANDLE,
    waker: Waker,
}

impl Event {
    pub fn new(handle: HANDLE, waker: Waker) -> Event {
        Event { handle, waker }
    }
}

mod event_loop {
    use super::{EVENT_ARRAY, Event};

    pub fn push(event: Event) {
        let event_array = EVENT_ARRAY.with(|v| v.clone());
        let mut events = event_array.borrow_mut();
        events.push(event);
    }
}

struct Task {
    id: u32,
    future: Pin<Box<dyn Future<Output = ()>>>,
}

type TaskQueue = Arc<Mutex<VecDeque<u32>>>;

struct TaskWaker {
    task_id: u32,
    task_queue: TaskQueue,
}

impl TaskWaker {
    pub fn new(task_queue: TaskQueue, task_id: u32) -> TaskWaker {
        TaskWaker { task_id: task_id, task_queue:task_queue.clone() }
    }
}

impl Wake for TaskWaker {
    fn wake(self: std::sync::Arc<Self>) {
        self.task_queue.lock().unwrap().push_back(self.task_id);
    }
}

pub struct Executor {
    ready_tasks: TaskQueue,
    tasks: BTreeMap<u32, Task>,
}

impl Executor {
    pub fn run(&mut self) {
        let event_array = EVENT_ARRAY.with(|v| v.clone());
        loop {
            let mut events = event_array.borrow_mut();
            let handles = events.iter().map(|e| e.handle).collect::<Vec<_>>();
            if handles.len() < 1 {
                if self.tasks.len() < 1 { break; }
                
                self.tasks.retain(|_, t| Executor::run_task(self.ready_tasks.clone(), t).is_pending());
                continue;
            }
            match unsafe { WaitForMultipleObjects(handles.as_slice(), false, INFINITE)} {
                WAIT_EVENT(e) if e >= WAIT_OBJECT_0.0 && e < WAIT_OBJECT_0.0 + handles.len() as u32 => {
                    let i = (e - WAIT_OBJECT_0.0) as usize;
                    let event = events.remove(i);

                    drop(events); // Because it may be borrowed again when a task is running

                    event.waker.wake();

                    let mut tasks = self.ready_tasks.lock().unwrap();
                    while let Some(task_id) = tasks.pop_front() {
                        if let Some(task) = self.tasks.get_mut(&task_id) {
                            let _ = match Executor::run_task(self.ready_tasks.clone(), task) {
                                Poll::Pending => None,
                                Poll::Ready(_) => self.tasks.remove(&task_id),
                            };
                        }
                    }
                },
                WAIT_FAILED => {
                    let error = unsafe{ GetLastError() };
                    panic!("Wait for events ended with error {}", error.0);
                },
                _ => {

                },
            }
        }
    }

    pub fn spawn_task(&mut self, future: impl Future<Output = ()> + 'static) {
        let id = match self.tasks.last_key_value() {
            Some((i, _)) => *i + 1,
            None => 0,
        };
        let mut task = Task {
            future: Box::pin(future),
            id: id,
        };
        match Executor::run_task(self.ready_tasks.clone(), &mut task) {
            Poll::Pending => {
                match self.tasks.insert(task.id, task) {
                    Some(_) => panic!("Task id already exists!"),
                    None => (),
                }
            },
            Poll::Ready(_) => ()
        }
    }

    pub fn new() -> Executor {
        Executor {
            ready_tasks: Arc::new(Mutex::new(VecDeque::new())),
            tasks: BTreeMap::new(),
        }
    }

    fn run_task(task_queue: TaskQueue, task: &mut Task) -> Poll<()> {
        let waker = TaskWaker::new(task_queue, task.id);
        let waker = Waker::from(Arc::new(waker));
        let mut cx = Context::from_waker(&waker);
        task.future.as_mut().poll(&mut cx)
    }
}

pub mod services {
    use std::{error::Error, fmt::Display};

    #[derive(Debug)]
    pub struct AsyncError {
        msg: &'static str
    }

    impl Display for AsyncError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.msg)?;
            Ok(())
        }
    }

    impl Error for AsyncError {}

    impl AsyncError {
        pub fn new(msg: &'static str) -> AsyncError {
            AsyncError { msg }
        }
    }

    pub mod timer {
        use std::{error::Error, time};
        use std::task::{Poll, Context};

        use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
        use windows::Win32::{Foundation::{HANDLE}, System::Threading::*};

        use crate::async_io::{Event, event_loop};
        use crate::async_io::services::AsyncError;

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
                TimerFuture { handle: handle, duration: time, started:false }
            }
        }

        impl Future for TimerFuture {
            type Output = Result<(), Box<dyn Error>>;
        
            fn poll(mut self: std::pin::Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
                match self.started {
                    false => {
                        let due_time = self.duration.as_micros() as i64 * -10;
                        match unsafe {SetWaitableTimer(self.handle, &due_time, 0 , None, None, false)} {
                            Ok(_) => {
                                let waker = cx.waker();
                                event_loop::push(Event::new(self.handle, waker.clone()));
                                self.started = true;
                                Poll::Pending
                            },
                            Err(e) => Poll::Ready(Err(Box::new(e))),
                        }
                    },
                    true => {
                        match unsafe {WaitForSingleObject(self.handle, 0)} {
                            WAIT_OBJECT_0 => Poll::Ready(Ok(())),
                            WAIT_TIMEOUT => Poll::Pending,
                            _ => Poll::Ready(Err(Box::new(AsyncError::new("Error waiting for the timer")))),
                        }
                    }
                }
            }
        }

        impl Drop for TimerFuture {
            fn drop(&mut self) {
                unsafe { CloseHandle(self.handle).expect("Failed to close timer handle"); }
            }
        }
    }
}
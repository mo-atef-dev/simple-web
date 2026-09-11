use std::{cell::RefCell, collections::{BTreeMap, VecDeque}, pin::Pin, rc::Rc, sync::{Arc, Mutex}, task::{Context, Poll, Wake, Waker}};
use core::future::Future;
use services::base;

use crate::async_io::services::base::Event;

pub mod services;

thread_local! {
    static EVENT_ARRAY: Rc<RefCell<Vec<Event>>> = Rc::new(RefCell::new(Vec::new()));
    static CURRENT_EXECUTOR: RefCell<Option<*const Executor>> = RefCell::new(None);
}


mod event_loop {
use super::{EVENT_ARRAY, Event};

    pub fn push(event: Event) {
        let event_array = EVENT_ARRAY.with(|v| v.clone());
        let mut events = event_array.borrow_mut();
        events.push(event);
    }

    pub fn remove_by_handle(handle: isize) {
        log::debug!("Removing event with handle: {}", handle);
        let event_array = EVENT_ARRAY.with(|v| v.clone());
        event_array.borrow_mut().retain(|e| e.os_handle() != handle);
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
    tasks: RefCell<BTreeMap<u32, Task>>,
}

impl Executor {
    pub fn run(&self) {
        CURRENT_EXECUTOR.with(|e| *(e.borrow_mut()) = Some(self as *const Executor));

        let event_array = EVENT_ARRAY.with(|v| v.clone());
        loop {
            // Run all ready tasks
            loop {
                // Don't use a while let loop here because we want the lock to be dropped when running the task since
                // the task may access the TaskQueue (if it spawns other tasks)
                log::debug!("Running ready tasks");
                let task_id = self.ready_tasks.lock().unwrap().pop_front();
                log::debug!("Task id: {:?}", task_id);
                match task_id {
                    Some(task_id ) => {
                        let mut tasks = self.tasks.borrow_mut();
                        if let Some(mut task) = tasks.remove(&task_id) {
                            drop(tasks); // In case it is borrowed while a task is running
                            let _ = match Executor::run_task(self.ready_tasks.clone(), &mut task) {
                                Poll::Pending => self.tasks.borrow_mut().insert(task_id, task),
                                Poll::Ready(_) => {
                                    log::debug!("Task {} run to completion", task_id);
                                    None
                                },
                            };
                        }
                    },
                    None => break,
                }
            }
            

            // Block on OS events
            let mut events = event_array.borrow_mut();
            match base::wait_for_events(&mut events) {
                Ok(Some(event)) => event.waker().wake(),
                Err(error) => panic!("Wait for events ended with error {:?}", error),
                Ok(None) => break,
            }
            log::debug!("Wait on events ended");
        }

        CURRENT_EXECUTOR.with(|e| *(e.borrow_mut()) = None);
    }

    pub fn spawn_task(&self, future: impl Future<Output = ()> + 'static) {
        let id = match self.tasks.borrow().last_key_value() {
            Some((i, _)) => *i + 1,
            None => 0,
        };
        let task = Task {
            future: Box::pin(future),
            id: id,
        };

        match self.tasks.borrow_mut().insert(task.id, task) {
            Some(_) => panic!("Task id already exists!"),
            None => (),
        }

        log::debug!("Spawning task with id: {}", id);
        self.ready_tasks.lock().expect("Failed to push the id of the spawned task").push_back(id);
    }

    pub fn spawn_task_on_current(future: impl Future<Output = ()> + 'static) {
        CURRENT_EXECUTOR.with(|e| {
            match *e.borrow() {
                Some(executor) => {
                    let executor = unsafe{&*executor};
                    executor.spawn_task(future);
                },
                None => panic!("No executor context"),
            }
        });
    }

    pub fn new() -> Executor {
        Executor {
            ready_tasks: Arc::new(Mutex::new(VecDeque::new())),
            tasks: RefCell::new(BTreeMap::new()),
        }
    }

    fn run_task(task_queue: TaskQueue, task: &mut Task) -> Poll<()> {
        let waker = TaskWaker::new(task_queue, task.id);
        let waker = Waker::from(Arc::new(waker));
        let mut cx = Context::from_waker(&waker);
        task.future.as_mut().poll(&mut cx)
    }
}
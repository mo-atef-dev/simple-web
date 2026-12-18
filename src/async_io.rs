use std::{cell::{Cell, RefCell}, collections::{BTreeMap, VecDeque}, pin::Pin, sync::{Arc, Mutex}, task::{Context, Poll, Wake, Waker}};
use core::future::Future;

pub mod services;
pub mod platform;

thread_local! {
    static CURRENT_EXECUTOR: RefCell<Option<*const Executor>> = RefCell::new(None);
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
    next_id: Cell<u32>,
    ready_tasks: TaskQueue,
    tasks: RefCell<BTreeMap<u32, Task>>,
}

impl Executor {
    pub fn run(&self) {
        CURRENT_EXECUTOR.with(|e| *(e.borrow_mut()) = Some(self as *const Executor));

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
                        } else {
                            panic!("Task with id {:?} is in the ready queue but not found in the tasks list", task_id);
                        }
                    },
                    None => break,
                }
            }

            // Break if no tasks are left
            if self.tasks.borrow().len() < 1 {
                break;
            }

            // Block on OS events
            match platform::event_loop::with_events(platform::wait_for_event) {
                Ok(Some(event)) => event.continuation(),
                Err(error) => panic!("Wait for events ended with error {:?}", error),
                Ok(None) => break,
            }
            log::debug!("Wait on events ended");
        }

        CURRENT_EXECUTOR.with(|e| *(e.borrow_mut()) = None);
    }

    pub fn spawn_task(&self, future: impl Future<Output = ()> + 'static) {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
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
            next_id: Cell::new(0),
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
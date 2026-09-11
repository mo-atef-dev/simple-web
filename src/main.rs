use std::{rc::Rc, sync::atomic::AtomicBool, time::Duration};

use simple_web::{HttpEndpoint, HttpRequest, HttpResponse, HttpServer, async_io::{self, Executor, services::cancellation}};
use env_logger::{self, Env};
use windows::{Win32::System::Console::{CTRL_C_EVENT, SetConsoleCtrlHandler}, core::BOOL};

static KILL_SIGNAL: AtomicBool = AtomicBool::new(false);

fn main() {
    // Initialize logging
    env_logger::Builder::from_env(Env::default().default_filter_or("info")).init();

    unsafe {
        SetConsoleCtrlHandler(Some(handle_exit), true).unwrap();
    }

    let cancel_token = cancellation::CancellationToken::new();
    let source = cancel_token.source();

    // Test async functionality
    let executer = Rc::new(Executor::new());
    executer.spawn_task(async move {
        let mut server = HttpServer::new("127.0.0.1:7878", Some(&KILL_SIGNAL));

        server.register_endpoint(HttpEndpoint::new("GET", |u| u == "/" , index_endpoint)).unwrap();

        server.register_endpoint(HttpEndpoint::default_file_get()).expect("Failed to register default file get endpoint");
        // server.run().await.unwrap();
        match cancellation::run_with_cancel(server.run(), cancel_token).await {
            cancellation::CancelResult::Ok(_) => log::info!("Server ran to completion!!!"),
            cancellation::CancelResult::Cancelled => log::info!("Server cancelled!!!"),
        }

        log::info!("Server shutting down...");
    });
    executer.spawn_task(async move {
        loop {
            let _ = async_io::services::timer::delay(Duration::from_secs(1)).await.expect("Waiting failed!");

            if KILL_SIGNAL.load(std::sync::atomic::Ordering::Acquire) == true {
                match source.cancel() {
                    Ok(_) => {
                        log::info!("Interrupt signal (Ctrl + C), exiting server");
                        break;
                    },
                    Err(_) => panic!("Server cancellation failed!"),
                }
            }
        }
    });
    executer.run();
}

fn index_endpoint(_: HttpRequest) -> Result<HttpResponse, &'static str> {
    Ok(HttpResponse::file_response("index.html"))
}

unsafe extern "system" fn handle_exit(ctrl_type :u32) -> BOOL {
    if ctrl_type == CTRL_C_EVENT {
        KILL_SIGNAL.store(true, std::sync::atomic::Ordering::Relaxed);
        return BOOL(1)
    }
    BOOL(0)
}



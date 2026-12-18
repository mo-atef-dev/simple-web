use std::{rc::Rc, sync::Mutex, time::Duration};

use simple_web::{HttpEndpoint, HttpRequest, HttpResponse, HttpServer, async_io::{self, Executor, services::cancellation::{self, CancellationTokenSource}}};
use env_logger::{self, Env};
use windows::{Win32::System::Console::{CTRL_C_EVENT, SetConsoleCtrlHandler}, core::BOOL};

static KILL_SIGNAL: Mutex<Option<CancellationTokenSource>> = Mutex::new(None);

fn main() {
    // Initialize logging
    env_logger::Builder::from_env(Env::default().default_filter_or("info")).init();

    unsafe {
        SetConsoleCtrlHandler(Some(handle_exit), true).unwrap();
    }

    let cancel_token = cancellation::CancellationToken::new().unwrap();
    let cancel_source = cancel_token.source();
    KILL_SIGNAL.lock().unwrap().replace(cancel_source);

    // Test async functionality
    let executer = Rc::new(Executor::new());
    executer.spawn_task(async move {
        let mut server = HttpServer::new("127.0.0.1:7878");

        server.register_endpoint(HttpEndpoint::new("GET", |u| u == "/" , index_endpoint)).unwrap();

        server.register_endpoint(HttpEndpoint::default_file_get()).expect("Failed to register default file get endpoint");
        cancellation::run_with_cancel(server.run(), cancel_token).await;

        log::info!("Server shutting down...");
    });
    // executer.spawn_task(async move {
    //     loop {
    //         let _ = async_io::services::timer::delay(Duration::from_secs(5)).await.expect("Waiting failed!");
    //         log::info!("5 seconds checkpoint");
    //     }
    // });
    executer.run();
}

async fn index_endpoint(_: HttpRequest) -> Result<HttpResponse, &'static str> {
    // Delay to simulate async operation
    async_io::services::timer::delay(Duration::from_secs(1)).await.expect("Waiting failed!");

    Ok(HttpResponse::file_response("index.html"))
}

unsafe extern "system" fn handle_exit(ctrl_type :u32) -> BOOL {
    if ctrl_type == CTRL_C_EVENT {
        unsafe {
            match KILL_SIGNAL.lock().unwrap().as_ref() {
                Some(s) => s.cancel().expect("Failed to cancel"),
                None => { 
                    log::error!("Cancelling before setting the kill signal. Ctrl + C again to exit.");
                        SetConsoleCtrlHandler(Some(handle_exit), false).unwrap();
                        SetConsoleCtrlHandler(None, false).unwrap();
                },
            }
        }
        return BOOL(1)
    }
    BOOL(0)
}



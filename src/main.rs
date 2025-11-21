use std::sync::atomic::AtomicBool;

use simple_web::{HttpEndpoint, HttpRequest, HttpResponse, HttpServer};
use env_logger::{self, Env};
use windows::{Win32::System::Console::{CTRL_C_EVENT, SetConsoleCtrlHandler}, core::BOOL};

static KILL_SIGNAL: AtomicBool = AtomicBool::new(false);

fn main() {
    // Initialize logging
    env_logger::Builder::from_env(Env::default().default_filter_or("info")).init();

    unsafe {
        SetConsoleCtrlHandler(Some(handle_exit), true).unwrap();
    }
    
    let mut server = HttpServer::new("127.0.0.1:7878", Some(&KILL_SIGNAL));

    server.register_endpoint(HttpEndpoint::new("GET", |u| u == "/" , index_endpoint)).unwrap();

    server.register_endpoint(HttpEndpoint::default_file_get()).expect("Failed to register default file get endpoint");
    server.run().unwrap();
}

fn index_endpoint(_: HttpRequest) -> Result<HttpResponse, &'static str> {
    Ok(HttpResponse::file_response("index.html"))
}

unsafe extern "system" fn handle_exit(ctrl_type :u32) -> BOOL {
    if ctrl_type == CTRL_C_EVENT {
        println!("Exiting program...");
        KILL_SIGNAL.store(true, std::sync::atomic::Ordering::Relaxed);
        return BOOL(1)
    }
    BOOL(0)
}



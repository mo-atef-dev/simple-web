use log::{error, info};
use std::{
    fs,
    io::{BufReader, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::atomic::AtomicBool,
};

pub mod formats;
pub mod async_io;
pub use formats::http::{HttpHeader, HttpRequest, HttpResponse};

pub struct HttpServer {
    address: String,
    endpoints: Vec<HttpEndpoint>,
    kill_signal: Option<&'static AtomicBool>,
}

impl HttpServer {
    pub fn new(address: &str, kill_signal: Option<&'static AtomicBool>) -> HttpServer {
        HttpServer {
            address: String::from(address),
            endpoints: Vec::new(),
            kill_signal: kill_signal,
        }
    }

    pub fn run(&self) -> Result<(), &'static str> {
        let listener = TcpListener::bind(self.address.as_str()).unwrap();

        info!("Listening for connections on http://{} ...", self.address);
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            info!("Received connection from {:?}", stream.peer_addr().unwrap());

            let response = match self.handle_connection(&mut stream) {
                Ok(Some(r)) => r,
                Ok(None) => continue,
                Err(e) => {
                    error!("Error in handling connection: {e}");
                    continue;
                }
            };
            send_response(&mut stream, &response);
            if let Some(signal) = self.kill_signal {
                if signal.load(std::sync::atomic::Ordering::Acquire) {
                    break;
                }
            }
        }

        Ok(())
    }

    pub fn register_endpoint(&mut self, endpoint: HttpEndpoint) -> Result<(), &'static str> {
        self.endpoints.push(endpoint);
        Ok(())
    }

    fn handle_connection(
        &self,
        stream: &mut TcpStream,
    ) -> Result<Option<HttpResponse>, &'static str> {
        let reader = BufReader::new(stream);
        let request = HttpRequest::from_buf_reader(reader)?;

        let request = match request {
            Some(r) => r,
            None => return Ok(None),
        };

        for endpoint in self.endpoints.iter() {
            if request.method() == endpoint.method && endpoint.url_matches(request.url()) {
                let result = (endpoint.handler)(request);
                return match result {
                    Ok(response) => Ok(Some(response)),
                    Err(e) => Err(e),
                };
            }
        }
        Ok(Some(HttpResponse::new(404, "Not-found", None, None)))
    }
}

pub struct HttpEndpoint {
    method: &'static str,
    url_matcher: fn(&str) -> bool,
    handler: fn(HttpRequest) -> Result<HttpResponse, &'static str>,
}

impl HttpEndpoint {
    pub fn new(
        method: &'static str,
        url_matcher: fn(&str) -> bool,
        handler: fn(HttpRequest) -> Result<HttpResponse, &'static str>,
    ) -> HttpEndpoint {
        HttpEndpoint {
            method: method,
            url_matcher: url_matcher,
            handler: handler,
        }
    }

    pub fn default_file_get() -> HttpEndpoint {
        HttpEndpoint::new(
            "GET",
            |_| true,
            |r| Ok(HttpResponse::file_response(r.url())),
        )
    }

    fn url_matches(&self, url: &str) -> bool {
        (self.url_matcher)(url)
    }
}

impl HttpResponse {
    pub fn file_response(path: &str) -> HttpResponse {
        let file = fs::read_to_string(Path::new("./").join(path.trim_start_matches("/")));
        match file {
            Ok(content) => HttpResponse::new(200, "OK", None, Some(content)),
            Err(_) => HttpResponse::new(404, "Not-found", None, None),
        }
    }
}

fn send_response(stream: &mut TcpStream, response: &HttpResponse) {
    let _ = stream.write_all(response.to_string().as_bytes());
}

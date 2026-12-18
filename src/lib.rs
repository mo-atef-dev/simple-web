use futures::{AsyncWriteExt, io::BufReader};
use log::{error, info};
use std::{
    fs, path::Path, pin::Pin, rc::Rc,
};
use async_io::services::network::{TcpListener, TcpStream};

pub mod formats;
pub mod async_io;
pub use formats::http::{HttpHeader, HttpRequest, HttpResponse};

pub struct HttpServer {
    address: String,
    endpoints: Vec<HttpEndpoint>,
}

type EndpointHandler = Rc<dyn Fn(HttpRequest) -> Pin<Box<dyn Future<Output = Result<HttpResponse, &'static str>>>>>;

impl HttpServer {

    pub fn new(address: &str) -> HttpServer {
        HttpServer {
            address: String::from(address),
            endpoints: Vec::new(),
        }
    }

    pub async fn run(&self) -> Result<(), &'static str> {
        let listener = TcpListener::bind(String::from(self.address.as_str())).unwrap();

        info!("Listening for connections on http://{} ...", self.address);
        let endpoints: Rc<Vec<HttpEndpoint>> = Rc::new(self.endpoints.clone());
        loop {
            match listener.accept().await {
                Ok(mut stream) => {
                    info!("Received connection from {:?}", stream.peer_addr().unwrap());

                    let e = endpoints.clone();
                    async_io::Executor::spawn_task_on_current(async move {
                        let response = match HttpServer::handle_connection(&mut stream, e).await {
                            Ok(r) => r,
                            Err(e) => {
                                error!("Error in handling connection: {e}");
                                None
                            }
                        };
                        if let Some(response) = response {
                            send_response(&mut stream, &response).await;
                            info!("Response sent to {:?}", stream.peer_addr().unwrap());
                        }
                    });
                },
                Err(e) => {
                    error!("Server is aborted due to error {:?}", e);
                    return Err("Failed to accept connection")
                }
            }
        }
    }

    pub fn register_endpoint(&mut self, endpoint: HttpEndpoint) -> Result<(), &'static str> {
        self.endpoints.push(endpoint);
        Ok(())
    }

    fn matching_endpoint_handler(request: &HttpRequest, endpoints: Rc<Vec<HttpEndpoint>>) -> Option<EndpointHandler> {
        for endpoint in endpoints.iter() {
            if request.method() == endpoint.method && endpoint.url_matches(request.url()) {
                return Some(endpoint.handler.clone());
            }
        }
        None
    }

    async fn handle_connection(
        stream: &mut TcpStream,
        endpoints: Rc<Vec<HttpEndpoint>>
    ) -> Result<Option<HttpResponse>, &'static str> {
        let reader = BufReader::new(stream);
        let request = HttpRequest::from_buf_reader(reader).await?;

        let request = match request {
            Some(r) => r,
            None => return Ok(None),
        };

        if let Some(handler) = HttpServer::matching_endpoint_handler(&request, endpoints) {
            let result = (handler)(request).await;
            return match result {
                Ok(response) => Ok(Some(response)),
                Err(e) => Err(e),
            };
        }
        Ok(Some(HttpResponse::new(404, "Not-found", None, None)))
    }
}

#[derive(Clone)]
pub struct HttpEndpoint {
    method: &'static str,
    url_matcher: fn(&str) -> bool,
    handler: EndpointHandler,
}

impl HttpEndpoint {
    pub fn new<T: Future<Output = Result<HttpResponse, &'static str>> + 'static>(
        method: &'static str,
        url_matcher: fn(&str) -> bool,
        handler: fn(HttpRequest) -> T,
    ) -> HttpEndpoint {
        HttpEndpoint {
            method: method,
            url_matcher: url_matcher,
            handler: Rc::new(move |r| Box::pin(handler(r))),
        }
    }

    pub fn default_file_get() -> HttpEndpoint {
        HttpEndpoint::new(
            "GET",
            |_| true,
            HttpEndpoint::file_handler,
        )
    }

    fn url_matches(&self, url: &str) -> bool {
        (self.url_matcher)(url)
    }

    async fn file_handler(request: HttpRequest) -> Result<HttpResponse, &'static str> {
        Ok(HttpResponse::file_response(request.url()))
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

async fn send_response(stream: &mut TcpStream, response: &HttpResponse) {
    let _ = stream.write_all(response.to_string().as_bytes()).await;
}

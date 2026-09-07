use std::{io::{BufRead, BufReader}, net::TcpStream};

use futures::{AsyncBufRead, AsyncBufReadExt};

#[derive(Debug)]
pub struct HttpRequest {
    method: String,
    url: String,
    headers: Vec<HttpHeader>,
}

impl HttpRequest {
    pub fn from_buf_reader_blocking(mut reader: BufReader<&mut TcpStream>) -> Result<Option<HttpRequest>, &'static str> {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Err(_) => return Err("Error reading first line"),
            _ => (),
        };

        let mut tokens = line.split_ascii_whitespace();

        let method = match tokens.next() {
            Some(m) => m,
            None => return Err("No method found in request"),
        };
        let method = String::from(method);

        let url = match tokens.next() {
            Some(u) => u,
            None => return Err("No url found in request"),
        };
        let url = String::from(url);

        let mut headers = Vec::<HttpHeader>::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Err(_) => return Err("Error request headers"),
                _ => (),
            };

            if line == "\r\n" {
                break;
            }

            let mut header = line.split(':');
            let name = header.next().unwrap().trim();
            let value = String::from(header.next().unwrap().trim());
            headers.push(HttpHeader::new(name, value));
        }

        Ok(Some(HttpRequest {
            method: method,
            url: url,
            headers: headers,
        }))
    }

    pub async fn from_buf_reader(mut reader: impl AsyncBufRead + Unpin) -> Result<Option<HttpRequest>, &'static str> {
        let mut line = String::new();
        match reader.read_line(&mut line).await {
            Err(_) => return Err("Error reading first line"),
            _ => (),
        };

        let mut tokens = line.split_ascii_whitespace();

        let method = match tokens.next() {
            Some(m) => m,
            None => return Err("No method found in request"),
        };
        let method = String::from(method);

        let url = match tokens.next() {
            Some(u) => u,
            None => return Err("No url found in request"),
        };
        let url = String::from(url);

        let mut headers = Vec::<HttpHeader>::new();
        loop {
            line.clear();
            match reader.read_line(&mut line).await {
                Err(_) => return Err("Error request headers"),
                _ => (),
            };

            if line == "\r\n" {
                log::info!("End of request reached!");
                break;
            }

            let mut header = line.split(':');
            let name = header.next().unwrap().trim();
            let value = String::from(header.next().unwrap().trim());
            headers.push(HttpHeader::new(name, value));
        }

        Ok(Some(HttpRequest {
            method: method,
            url: url,
            headers: headers,
        }))
    }

    pub fn method(&self) -> &str {
        &self.method
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn headers(&self) -> &Vec<HttpHeader> {
        &self.headers
    }
}

#[derive(Debug)]
pub struct HttpResponse {
    code: u32,
    phrase: &'static str,
    headers: Vec<HttpHeader>,
    content: String,
}

impl HttpResponse {
    pub fn new(code: u32, phrase: &'static str, headers: Option<Vec<HttpHeader>>, content: Option<String>) -> HttpResponse {
        HttpResponse {
            code: code,
            phrase: phrase,
            content: content.unwrap_or_default(),
            headers: headers.unwrap_or(
                vec![
                    HttpHeader::new("Connection", String::from("Close")),
                ]
            ),
        }
    }

    pub fn to_string(&self) -> String {
        let mut header_str = String::new();
        for header in self.headers.iter() {
            header_str.push_str(&format!("{}: {}", header.name, header.value));
        }
        format!("HTTP/1.1 {} {}\r\n{}\r\n\r\n{}", self.code, self.phrase, header_str, self.content)
    }
}

#[derive(Debug)]
pub struct HttpHeader {
    pub name: String,
    pub value: String,
}

impl HttpHeader {
    pub fn new(name: & str, value: String) -> HttpHeader {
        let name = String::from(name);
        HttpHeader { name, value }
    }
}
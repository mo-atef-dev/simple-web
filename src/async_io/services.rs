use std::{error::Error, fmt::Display};

pub mod timer;
pub mod network;
// pub mod base;
// pub mod cancellation;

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
#[cfg(test)]
mod tests;

use std::{
    collections::VecDeque,
    io::{self, Write},
};

use tokio::io::{AsyncRead, AsyncReadExt as _};

pub(crate) const REASON: usize = 4 * 1024;

pub(crate) struct Tail {
    most: usize,
    held: VecDeque<u8>,
}

impl Tail {
    pub(crate) fn new(most: usize) -> Self {
        let held = VecDeque::new();
        Self { most, held }
    }

    pub(crate) async fn drain(mut self, mut from: impl AsyncRead + Unpin) -> io::Result<Vec<u8>> {
        let mut part = [0; 4096];
        loop {
            let n = from.read(&mut part).await?;
            if n == 0 {
                return Ok(self.held.into());
            }
            self.take(part.get(..n).unwrap_or_default());
        }
    }

    pub(crate) fn drain_blocking(mut self, mut from: impl io::Read) -> io::Result<Vec<u8>> {
        io::copy(&mut from, &mut self)?;
        Ok(self.held.into())
    }

    fn take(&mut self, part: &[u8]) {
        self.held.extend(part);
        let over = self.held.len().saturating_sub(self.most);
        self.held.drain(..over);
    }
}

impl Write for Tail {
    fn write(&mut self, part: &[u8]) -> io::Result<usize> {
        self.take(part);
        Ok(part.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) fn one_line(said: &str) -> String {
    let words = said.split(|c: char| c.is_whitespace() || c.is_control());
    words
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

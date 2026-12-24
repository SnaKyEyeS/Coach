//! Messages on a stream: a JSON object, a line feed.

use std::io;
use std::time::Duration;

use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::time::timeout;

/// Reads one line after the other.
pub(crate) struct Lines<R> {
    reader: BufReader<R>,
    longest: usize,
    /// The line so far. Kept here so that a reader that is given up while it waits
    /// loses nothing.
    line: Vec<u8>,
    is_whole: bool,
}

impl<R: AsyncRead + Unpin> Lines<R> {
    pub(crate) fn new(stream: R, longest: usize) -> Self {
        Self {
            reader: BufReader::new(stream),
            longest,
            line: Vec::new(),
            is_whole: false,
        }
    }

    /// The next line without its end; `None` when the other side has closed.
    pub(crate) async fn next(&mut self) -> io::Result<Option<&[u8]>> {
        if std::mem::take(&mut self.is_whole) {
            self.line.clear();
        }
        while !self.is_whole {
            let read = self.reader.fill_buf().await?;
            if read.is_empty() {
                // Half a message is none.
                return Ok(None);
            }
            let end = read.iter().position(|byte| *byte == b'\n');
            let part = end.unwrap_or(read.len());
            self.line.extend_from_slice(&read[..part]);
            self.is_whole = end.is_some();
            self.reader.consume(part + usize::from(self.is_whole));
            if self.line.len() > self.longest {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("a message is longer than {} bytes", self.longest),
                ));
            }
        }
        Ok(Some(&self.line))
    }
}

/// Writes a message. Fails when the other side has taken nothing for `patience`.
pub(crate) async fn write<W: AsyncWrite + Unpin>(
    stream: &mut W,
    message: &impl Serialize,
    patience: Duration,
) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    let mut left = &line[..];
    while !left.is_empty() {
        let taken = timeout(patience, stream.write(left)).await??;
        if taken == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        left = &left[taken..];
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lines_come_whole_however_they_arrive() {
        let (mut ours, theirs) = tokio::io::duplex(3);
        let sending = tokio::spawn(async move {
            ours.write_all(b"{\"a\":1}\n\nlast\nhalf").await.unwrap();
        });
        let mut lines = Lines::new(theirs, 100);
        for expected in [&b"{\"a\":1}"[..], b"", b"last"] {
            assert_eq!(lines.next().await.unwrap(), Some(expected));
        }
        assert_eq!(lines.next().await.unwrap(), None);
        sending.await.unwrap();
    }

    #[tokio::test]
    async fn a_reader_that_was_given_up_loses_nothing() {
        let (mut ours, theirs) = tokio::io::duplex(100);
        let mut lines = Lines::new(theirs, 100);
        ours.write_all(b"one ").await.unwrap();
        let given_up = timeout(Duration::from_millis(20), lines.next()).await;
        assert!(given_up.is_err());
        ours.write_all(b"line\n").await.unwrap();
        assert_eq!(lines.next().await.unwrap(), Some(&b"one line"[..]));
    }

    #[tokio::test]
    async fn an_endless_line_is_an_error() {
        let (mut ours, theirs) = tokio::io::duplex(1000);
        ours.write_all(&[b'x'; 200]).await.unwrap();
        assert!(Lines::new(theirs, 100).next().await.is_err());
    }

    #[tokio::test]
    async fn nobody_waits_for_ever_for_a_reader_that_does_not_read() {
        let (mut ours, _theirs) = tokio::io::duplex(10);
        let written = write(&mut ours, &"x".repeat(100), Duration::from_millis(20)).await;
        assert_eq!(written.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }
}

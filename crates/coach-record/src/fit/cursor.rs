//! An in-memory file for the encoder, which speaks `embedded_io`.

use core::convert::Infallible;

use embedded_io::{ErrorType, Seek, SeekFrom, Write};

#[derive(Debug, Default)]
pub(super) struct Cursor {
    pub(super) bytes: Vec<u8>,
    position: usize,
}

impl ErrorType for Cursor {
    type Error = Infallible;
}

impl Write for Cursor {
    fn write(&mut self, data: &[u8]) -> Result<usize, Infallible> {
        let end = self.position + data.len();
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        self.bytes[self.position..end].copy_from_slice(data);
        self.position = end;
        Ok(data.len())
    }

    fn flush(&mut self) -> Result<(), Infallible> {
        Ok(())
    }
}

impl Seek for Cursor {
    fn seek(&mut self, to: SeekFrom) -> Result<u64, Infallible> {
        let position = match to {
            SeekFrom::Start(at) => usize::try_from(at).unwrap_or(usize::MAX),
            SeekFrom::End(by) => offset(self.bytes.len(), by),
            SeekFrom::Current(by) => offset(self.position, by),
        };
        self.position = position;
        Ok(position as u64)
    }
}

fn offset(from: usize, by: i64) -> usize {
    from.saturating_add_signed(isize::try_from(by).unwrap_or(0))
}

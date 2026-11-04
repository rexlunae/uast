//! A test source that will not hand out the payload.

use std::io::Read;

/// A source that counts what it hands out, and can refuse to go past a point.
///
/// The limit is how the reader's central claim is tested: parse a container
/// through a source that dies at the data offset, and any code path that touches
/// the payload fails the test instead of quietly loading gigabytes.
pub(crate) struct Watched<R> {
    inner: R,
    read: u64,
    stop_after: Option<u64>,
}

impl<R> Watched<R> {
    /// A source that counts and never refuses.
    pub(crate) fn new(inner: R) -> Self {
        Self {
            inner,
            read: 0,
            stop_after: None,
        }
    }

    /// A source that refuses to read at or past `offset`.
    pub(crate) fn stopping_after(inner: R, offset: u64) -> Self {
        Self {
            inner,
            read: 0,
            stop_after: Some(offset),
        }
    }

    /// How many bytes the source has handed out.
    pub(crate) const fn read(&self) -> u64 {
        self.read
    }
}

impl<R: Read> Read for Watched<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let room = match self.stop_after {
            Some(stop) => {
                assert!(
                    self.read < stop,
                    "the reader touched the payload at byte {}",
                    self.read
                );
                (stop - self.read) as usize
            }
            None => buf.len(),
        };

        let length = buf.len().min(room);
        let taken = self.inner.read(&mut buf[..length])?;
        self.read += taken as u64;
        Ok(taken)
    }
}

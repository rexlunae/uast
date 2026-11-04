//! A test source that will not hand out the payload.

use std::io::{Read, Seek, SeekFrom};

/// A seekable source that counts reads, and refuses to hand out the payload.
///
/// Seeking to the end is how a reader learns the payload's length, and that is
/// not a read; a read that starts at or past the payload is a bug, and this is
/// where it is caught.
pub(crate) struct Watched<R> {
    inner: R,
    position: u64,
    payload_start: u64,
}

impl<R> Watched<R> {
    /// A source over `inner` that dies if a read reaches `payload_start`.
    pub(crate) fn new(inner: R, payload_start: u64) -> Self {
        Self {
            inner,
            position: 0,
            payload_start,
        }
    }
}

impl<R: Read> Read for Watched<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        assert!(
            self.position < self.payload_start,
            "the reader touched the payload at byte {}",
            self.position
        );
        let taken = self.inner.read(buf)?;
        self.position += taken as u64;
        Ok(taken)
    }
}

impl<R: Seek> Seek for Watched<R> {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        let position = self.inner.seek(from)?;
        self.position = position;
        Ok(position)
    }
}

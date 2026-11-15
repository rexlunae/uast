use crate::Opcode;

/// The largest frame the writer fills before it starts another, and the
/// size from which a string or bytes payload is written outside any frame:
/// CPython's `FRAME_SIZE_TARGET`.
const FRAME_SIZE_TARGET: usize = 64 * 1024;

/// The smallest frame worth a header: CPython's `FRAME_SIZE_MIN`. A shorter
/// one is written bare.
const FRAME_SIZE_MIN: usize = 4;

/// The writer's output, cut into frames (protocol 4 on) as CPython's pickler
/// cuts it.
pub(crate) struct Framer {
    pub(crate) out: Vec<u8>,
    pub(crate) framing: bool,
    /// Where the open frame's header is reserved.
    frame: Option<usize>,
}

impl Framer {
    pub(crate) fn new() -> Self {
        Self {
            out: Vec::new(),
            framing: false,
            frame: None,
        }
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) {
        if self.framing && self.frame.is_none() {
            self.frame = Some(self.out.len());
            self.out.extend_from_slice(&[0; 9]);
        }
        self.out.extend_from_slice(bytes);
    }

    pub(crate) fn op(&mut self, op: Opcode) {
        self.write(&[op.byte()]);
    }

    /// An opcode with a payload: a large payload, and its header, go
    /// outside any frame, after the frame before them closes.
    pub(crate) fn payload(&mut self, header: &[u8], payload: &[u8]) {
        if self.framing && payload.len() >= FRAME_SIZE_TARGET {
            self.commit();
            self.out.extend_from_slice(header);
            self.out.extend_from_slice(payload);
        } else {
            self.write(header);
            self.write(payload);
        }
    }

    /// Closes the open frame: its header is written, or taken out when the
    /// frame is too short to want one.
    pub(crate) fn commit(&mut self) {
        let Some(start) = self.frame.take() else {
            return;
        };
        let length = self.out.len() - start - 9;
        if length >= FRAME_SIZE_MIN {
            self.out[start] = Opcode::Frame.byte();
            self.out[start + 1..start + 9].copy_from_slice(&(length as u64).to_le_bytes());
        } else {
            self.out.drain(start..start + 9);
        }
    }

    /// Where one value's opcodes start: a frame that has grown to the target
    /// closes there.
    pub(crate) fn boundary(&mut self) {
        if let Some(start) = self.frame
            && self.out.len() - start - 9 >= FRAME_SIZE_TARGET
        {
            self.commit();
        }
    }
}

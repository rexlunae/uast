/// A run of Z80 code at an address, as the `ez80` decoder reads memory: bytes outside it
/// read as zero, and writes are ignored, since decoding writes nothing.
pub(crate) struct Z80Window<'a> {
    /// The bytes.
    pub(crate) bytes: &'a [u8],
    /// The address of the first, in the Z80's 16-bit address space.
    pub(crate) base: u16,
}

impl ez80::Machine for Z80Window<'_> {
    fn peek(&self, address: u32) -> u8 {
        let index = (address as u16).wrapping_sub(self.base) as usize;
        self.bytes.get(index).copied().unwrap_or(0)
    }

    fn poke(&mut self, _address: u32, _value: u8) {}

    fn use_cycles(&self, _cycles: i32) {}

    fn port_in(&mut self, _address: u16) -> u8 {
        0
    }

    fn port_out(&mut self, _address: u16, _value: u8) {}
}

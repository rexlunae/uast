use std::collections::BTreeMap;

/// The bytes a program with machine types (`Fixed`, `Pointer`, records and
/// arrays) reads and writes through addresses: blocks allocated one after
/// another in one address space, never reused, so that an address names
/// one block for the whole run and a pointer one past a block's end names
/// no other block.
#[derive(Debug, Default)]
pub(crate) struct Memory {
    /// The live blocks, by the address of their first byte.
    blocks: BTreeMap<u64, Vec<u8>>,
    /// Where the next block goes.
    next: u64,
}

/// The first address given out: low addresses stay unused, so that the null
/// pointer and small integers taken for pointers reach nothing.
const FIRST: u64 = 0x1_0000;

/// Every block is aligned to this, the largest alignment a scalar has.
const ALIGN: u64 = 16;

impl Memory {
    /// A new block of `size` zero bytes aligned to `align`, by its address.
    pub(crate) fn allocate(&mut self, size: u64, align: u64) -> Option<u64> {
        let align = align.max(ALIGN);
        let start = self.next.max(FIRST).checked_next_multiple_of(align)?;
        let length = usize::try_from(size).ok()?;
        // One byte past the end belongs to no block, so the gap keeps a
        // pointer one past this block from naming the next one.
        self.next = start.checked_add(size)?.checked_add(1)?;
        self.blocks.insert(start, vec![0; length]);
        Some(start)
    }

    /// Ends the block that starts at `address`; whether there was one.
    pub(crate) fn free(&mut self, address: u64) -> bool {
        self.blocks.remove(&address).is_some()
    }

    /// The `length` bytes at `address`, when they lie in one live block.
    pub(crate) fn read(&self, address: u64, length: u64) -> Option<&[u8]> {
        let (start, at) = self.locate(address, length)?;
        let block = &self.blocks[&start];
        block.get(at..at + usize::try_from(length).ok()?)
    }

    /// The `length` bytes at `address` to write, when they lie in one live
    /// block.
    pub(crate) fn write(&mut self, address: u64, length: u64) -> Option<&mut [u8]> {
        let (start, at) = self.locate(address, length)?;
        let length = usize::try_from(length).ok()?;
        self.blocks.get_mut(&start)?.get_mut(at..at + length)
    }

    /// The block `length` bytes at `address` lie in, and where in it they
    /// start.
    fn locate(&self, address: u64, length: u64) -> Option<(u64, usize)> {
        let (&start, block) = self.blocks.range(..=address).next_back()?;
        let at = address - start;
        (at.checked_add(length)? <= block.len() as u64)
            .then_some((start, usize::try_from(at).ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_are_apart_and_bounded() {
        let mut memory = Memory::default();
        let a = memory.allocate(4, 4).unwrap();
        let b = memory.allocate(8, 8).unwrap();
        assert!(a >= FIRST && a % ALIGN == 0 && b > a + 4);
        memory.write(a, 4).unwrap().copy_from_slice(&[1, 2, 3, 4]);
        assert_eq!(memory.read(a + 1, 2).unwrap(), &[2, 3]);
        assert!(memory.read(a + 2, 4).is_none(), "past the block's end");
        assert!(memory.read(0, 1).is_none(), "the null pointer");
        assert!(memory.free(a));
        assert!(memory.read(a, 1).is_none(), "a freed block");
        assert!(!memory.free(a));
    }
}

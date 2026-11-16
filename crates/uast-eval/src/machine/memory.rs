use std::collections::{BTreeMap, HashMap};

/// The bytes a program with machine types (`Fixed`, `Pointer`, records and
/// arrays) reads and writes through addresses: blocks allocated one after
/// another in one address space, never reused, so that an address names
/// one block for the whole run and a pointer one past a block's end names
/// no other block.
///
/// Each block belongs to a frame: the frames open as functions run and
/// loops iterate, and a frame's blocks end with it, as automatic storage
/// does. The outermost frame never ends.
#[derive(Debug)]
pub(crate) struct Memory {
    /// The live blocks, by the address of their first byte.
    blocks: BTreeMap<u64, Vec<u8>>,
    /// Where the next block goes.
    next: u64,
    /// The open frames, outermost first: the blocks made in each. A block
    /// moved to another frame stays listed in the first, which
    /// [`owner`](Self::owner) tells apart.
    frames: Vec<Vec<u64>>,
    /// The frame each live block belongs to.
    owner: HashMap<u64, usize>,
    /// Where `errno` is, once the program has asked.
    pub(crate) errno: Option<u64>,
    /// The program's arguments, its name first, for a C `main`.
    pub(crate) arguments: Vec<Vec<u8>>,
    /// Where the program's `argv` is, once made.
    pub(crate) argv: Option<u64>,
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            blocks: BTreeMap::new(),
            next: 0,
            frames: vec![vec![]],
            owner: HashMap::new(),
            errno: None,
            arguments: vec![],
            argv: None,
        }
    }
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
        let frame = self.frames.len() - 1;
        self.frames[frame].push(start);
        self.owner.insert(start, frame);
        Some(start)
    }

    /// A new block of `size` zero bytes aligned to `align` that no frame
    /// ends, as `malloc` makes: it lives until it is freed.
    pub(crate) fn allocate_lasting(&mut self, size: u64, align: u64) -> Option<u64> {
        let at = self.allocate(size, align)?;
        if let Some(frame) = self.frames.last_mut() {
            frame.pop();
        }
        self.owner.remove(&at);
        Some(at)
    }

    /// The size of the block that starts at `address`, when it lives and
    /// no frame ends it.
    pub(crate) fn lasting_size(&self, address: u64) -> Option<u64> {
        if self.owner.contains_key(&address) {
            return None;
        }
        self.blocks.get(&address).map(|b| b.len() as u64)
    }

    /// The bytes from `address` to the end of its block.
    pub(crate) fn rest(&self, address: u64) -> Option<&[u8]> {
        let (start, at) = self.locate(address, 0)?;
        self.blocks[&start].get(at..)
    }

    /// Ends the block that starts at `address`; whether there was one.
    pub(crate) fn free(&mut self, address: u64) -> bool {
        self.owner.remove(&address);
        self.blocks.remove(&address).is_some()
    }

    /// How many blocks are live.
    #[cfg(test)]
    pub(crate) fn live(&self) -> usize {
        self.blocks.len()
    }

    /// How many frames are open.
    pub(crate) fn depth(&self) -> usize {
        self.frames.len()
    }

    /// Opens a frame; gives the depth below it.
    pub(crate) fn enter(&mut self) -> usize {
        self.frames.push(vec![]);
        self.frames.len() - 1
    }

    /// Ends the frames from `depth` up (never the outermost), freeing
    /// their blocks but `keep`, which moves to the frame below them.
    pub(crate) fn leave(&mut self, depth: usize, keep: Option<u64>) {
        let depth = depth.max(1);
        if depth >= self.frames.len() {
            return;
        }
        for (i, frame) in self.frames.split_off(depth).into_iter().enumerate() {
            for at in frame {
                if self.owner.get(&at) != Some(&(depth + i)) {
                    continue;
                }
                if keep == Some(at) {
                    self.frames[depth - 1].push(at);
                    self.owner.insert(at, depth - 1);
                } else {
                    self.free(at);
                }
            }
        }
    }

    /// Moves the block at `address` to the outermost frame, which never
    /// ends; whether there is such a block.
    pub(crate) fn persist(&mut self, address: u64) -> bool {
        match self.owner.get_mut(&address) {
            Some(frame) => {
                if *frame != 0 {
                    *frame = 0;
                    self.frames[0].push(address);
                }
                true
            }
            None => false,
        }
    }

    /// Moves the block at `address` to the innermost frame, which ends it
    /// unless it is kept or moved on; whether there is such a block.
    pub(crate) fn adopt(&mut self, address: u64) -> bool {
        if !self.blocks.contains_key(&address) {
            return false;
        }
        let frame = self.frames.len() - 1;
        if self.owner.insert(address, frame) != Some(frame) {
            self.frames[frame].push(address);
        }
        true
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

    #[test]
    fn a_frame_frees_its_blocks_but_the_one_kept() {
        let mut memory = Memory::default();
        let outer = memory.allocate(4, 4).unwrap();
        let depth = memory.enter();
        let a = memory.allocate(4, 4).unwrap();
        let b = memory.allocate(4, 4).unwrap();
        memory.enter();
        let c = memory.allocate(4, 4).unwrap();
        let d = memory.allocate(4, 4).unwrap();
        assert!(memory.persist(d));
        memory.leave(depth, Some(b));
        assert_eq!(memory.depth(), depth);
        assert!(memory.read(a, 1).is_none() && memory.read(c, 1).is_none());
        assert!(memory.read(b, 1).is_some() && memory.read(d, 1).is_some());
        assert!(memory.read(outer, 1).is_some());
        memory.leave(0, None);
        assert!(memory.read(outer, 1).is_some(), "the outermost frame stays");
    }
}

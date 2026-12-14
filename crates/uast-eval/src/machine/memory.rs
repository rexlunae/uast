use super::holder::Holder;
use std::collections::{BTreeMap, HashMap};

/// The bytes a program with machine types (`Fixed`, `Pointer`, records and
/// arrays) reads and writes through addresses: blocks allocated one after
/// another in one address space, never reused, so that an address names
/// one block for the whole run and a pointer one past a block's end names
/// no other block.
///
/// Each block has a [`Holder`] that ends it, or none (what `malloc` made
/// lives until it is freed). A frame holds the blocks made while it is
/// innermost: the frames open as functions run and loops iterate, and a
/// frame's blocks end with it, as automatic storage does. The outermost
/// frame never ends. A block holds the blocks its parts own: they end
/// with it, and go where it goes when it moves to another frame.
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
    /// What ends each live block that something ends.
    owner: HashMap<u64, Holder>,
    /// The blocks each block has held. One held by something else since
    /// stays listed, which [`owner`](Self::owner) tells apart.
    held: HashMap<u64, Vec<u64>>,
    /// How many bytes from each live block's start no other block takes:
    /// what it was made with, which a shrink leaves it, so that it grows
    /// back in place as far as that (a `Vec` within its capacity).
    room: HashMap<u64, u64>,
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
            held: HashMap::new(),
            room: HashMap::new(),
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
        self.room.insert(start, size);
        let frame = self.frames.len() - 1;
        self.frames[frame].push(start);
        self.owner.insert(start, Holder::Frame(frame));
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

    /// The size of the live block that starts at `address`.
    pub(crate) fn block_size(&self, address: u64) -> Option<u64> {
        self.blocks.get(&address).map(|b| b.len() as u64)
    }

    /// The bytes from `address` to the end of its block.
    pub(crate) fn rest(&self, address: u64) -> Option<&[u8]> {
        let (start, at) = self.locate(address, 0)?;
        self.blocks[&start].get(at..)
    }

    /// Ends the block that starts at `address`, and the blocks it holds;
    /// whether there was one.
    pub(crate) fn free(&mut self, address: u64) -> bool {
        self.owner.remove(&address);
        self.room.remove(&address);
        if self.blocks.remove(&address).is_none() {
            return false;
        }
        let mut ending = vec![address];
        while let Some(holder) = ending.pop() {
            for at in self.held.remove(&holder).unwrap_or_default() {
                if self.owner.get(&at) == Some(&Holder::Block(holder)) {
                    self.owner.remove(&at);
                    self.blocks.remove(&at);
                    self.room.remove(&at);
                    ending.push(at);
                }
            }
        }
        true
    }

    /// Has the block that `part` lies in hold the block that starts at
    /// `address`, which a part of it now owns; whether there are both.
    pub(crate) fn hold(&mut self, part: u64, address: u64) -> bool {
        let Some((holder, _)) = self.locate(part, 0) else {
            return false;
        };
        if holder == address || !self.blocks.contains_key(&address) {
            return false;
        }
        if self.owner.insert(address, Holder::Block(holder)) != Some(Holder::Block(holder)) {
            self.held.entry(holder).or_default().push(address);
        }
        true
    }

    /// Moves the block that starts at `address` to a new one of `size`
    /// bytes, which what held the old one holds and which holds what the
    /// old one held: the bytes both have are kept, the rest are zero, and
    /// the old block ends. Gives the new address and how many bytes were
    /// kept.
    pub(crate) fn replace(&mut self, address: u64, size: u64, align: u64) -> Option<(u64, u64)> {
        let old = self.blocks.get(&address)?.clone();
        let holder = self.owner.get(&address).copied();
        let at = self.allocate_lasting(size, align)?;
        let kept = old.len().min(usize::try_from(size).ok()?);
        self.blocks.get_mut(&at)?[..kept].copy_from_slice(&old[..kept]);
        match holder {
            Some(Holder::Frame(frame)) => {
                self.owner.insert(at, Holder::Frame(frame));
                self.frames.get_mut(frame)?.push(at);
            }
            Some(Holder::Block(by)) => {
                self.owner.insert(at, Holder::Block(by));
                self.held.entry(by).or_default().push(at);
            }
            None => {}
        }
        // What the old block held goes with its bytes, but what only the
        // bytes cut off held (an owner in an element a shrink removed)
        // ends with them, as a `Vec`'s truncated elements drop.
        let mut ended = vec![];
        if let Some(held) = self.held.remove(&address) {
            let mut kept_held = vec![];
            for child in held {
                if self.owner.get(&child) != Some(&Holder::Block(address)) {
                    continue;
                }
                if holds(&old, kept.., child) && !holds(&old, ..kept, child) {
                    ended.push(child);
                } else {
                    self.owner.insert(child, Holder::Block(at));
                    kept_held.push(child);
                }
            }
            self.held.insert(at, kept_held);
        }
        self.owner.remove(&address);
        self.blocks.remove(&address);
        self.room.remove(&address);
        for child in ended {
            self.free(child);
        }
        Some((at, kept as u64))
    }

    /// Cuts the block that starts at `address` to its first `size` bytes,
    /// where it is: what is in them stays where it was, as a `Vec`'s
    /// elements do when it is truncated, and what only the bytes cut off
    /// held ends with them. Whether there is such a block, no shorter.
    pub(crate) fn shrink(&mut self, address: u64, size: u64) -> bool {
        let Ok(size) = usize::try_from(size) else {
            return false;
        };
        let Some(block) = self.blocks.get_mut(&address) else {
            return false;
        };
        if size > block.len() {
            return false;
        }
        let old = std::mem::take(block);
        block.extend_from_slice(&old[..size]);
        let mut ended = vec![];
        if let Some(held) = self.held.get_mut(&address) {
            held.retain(|child| {
                let cut = holds(&old, size.., *child) && !holds(&old, ..size, *child);
                if cut {
                    ended.push(*child);
                }
                !cut
            });
        }
        for child in ended {
            if self.owner.get(&child) == Some(&Holder::Block(address)) {
                self.free(child);
            }
        }
        true
    }

    /// Lengthens the block that starts at `address` to `size` bytes where
    /// it is, the new bytes zero, when no other block takes them: a block
    /// that was once that long (a run reserved, then cut back). Whether it
    /// did.
    pub(crate) fn grow(&mut self, address: u64, size: u64) -> bool {
        let Ok(length) = usize::try_from(size) else {
            return false;
        };
        if self.room.get(&address).is_none_or(|room| size > *room) {
            return false;
        }
        match self.blocks.get_mut(&address) {
            Some(block) if length >= block.len() => {
                block.resize(length, 0);
                true
            }
            _ => false,
        }
    }

    /// Moves the block that starts at `address` to the frame `frame` when a
    /// frame deeper than it holds the block: an owner made in a loop or a
    /// call and written to a binding of an outer frame lives as long as
    /// that binding does.
    pub(crate) fn settle(&mut self, address: u64, frame: usize) {
        if let Some(Holder::Frame(held)) = self.owner.get(&address).copied()
            && held > frame
            && frame < self.frames.len()
        {
            self.owner.insert(address, Holder::Frame(frame));
            self.frames[frame].push(address);
        }
    }

    /// Ends the block that starts at `address` when the block `part`
    /// lies in holds it: what an owner written over reached.
    pub(crate) fn release(&mut self, part: u64, address: u64) {
        if let Some((holder, _)) = self.locate(part, 0)
            && self.owner.get(&address) == Some(&Holder::Block(holder))
        {
            self.free(address);
        }
    }

    /// The block that the block starting at `address` is held by, when a
    /// block holds it.
    #[cfg(test)]
    pub(crate) fn holder(&self, address: u64) -> Option<u64> {
        match self.owner.get(&address)? {
            Holder::Block(holder) => Some(*holder),
            Holder::Frame(_) => None,
        }
    }

    /// How many blocks are live.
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
                if self.owner.get(&at) != Some(&Holder::Frame(depth + i)) {
                    continue;
                }
                if keep == Some(at) {
                    self.frames[depth - 1].push(at);
                    self.owner.insert(at, Holder::Frame(depth - 1));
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
            Some(holder) => {
                if *holder != Holder::Frame(0) {
                    *holder = Holder::Frame(0);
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
        if self.owner.insert(address, Holder::Frame(frame)) != Some(Holder::Frame(frame)) {
            self.frames[frame].push(address);
        }
        true
    }

    /// Whether the `length` bytes at `address` lie in the live block that
    /// `start` lies in.
    pub(crate) fn together(&self, start: u64, address: u64, length: u64) -> bool {
        match (self.locate(start, 0), self.locate(address, length)) {
            (Some((one, _)), Some((other, _))) => one == other,
            _ => false,
        }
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

/// Whether the pointer-sized slots of `block` (counted from its start)
/// that lie in `range` hold the address `at`: where an owner in them keeps
/// the block it holds.
fn holds(block: &[u8], range: impl std::ops::RangeBounds<usize>, at: u64) -> bool {
    let at = at.to_le_bytes();
    block
        .chunks_exact(at.len())
        .enumerate()
        .any(|(i, slot)| range.contains(&(i * at.len())) && slot == at)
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
    fn a_block_ends_what_it_holds_and_takes_it_along() {
        let mut memory = Memory::default();
        let depth = memory.enter();
        let record = memory.allocate(16, 8).unwrap();
        let inner = memory.allocate(8, 8).unwrap();
        let innermost = memory.allocate(8, 8).unwrap();
        let apart = memory.allocate(8, 8).unwrap();
        assert!(memory.hold(record + 8, inner) && memory.hold(inner, innermost));
        assert_eq!(memory.holder(inner), Some(record));
        assert!(!memory.hold(record, record), "a block does not hold itself");
        // The record kept moves down with all it holds.
        memory.leave(depth, Some(record));
        assert!(memory.read(apart, 1).is_none());
        assert!(memory.read(inner, 1).is_some() && memory.read(innermost, 1).is_some());
        // Held by a frame again, a block no longer ends with the one
        // that held it.
        assert!(memory.adopt(innermost));
        assert!(memory.free(record));
        assert!(memory.read(inner, 1).is_none(), "ended with its holder");
        assert!(memory.read(innermost, 1).is_some(), "taken out before");
        assert_eq!(memory.live(), 1);
    }

    #[test]
    fn a_shrink_ends_what_only_the_cut_bytes_held() {
        let mut memory = Memory::default();
        let run = memory.allocate(16, 8).unwrap();
        let first = memory.allocate(8, 8).unwrap();
        let second = memory.allocate(8, 8).unwrap();
        memory
            .write(run, 8)
            .unwrap()
            .copy_from_slice(&first.to_le_bytes());
        memory
            .write(run + 8, 8)
            .unwrap()
            .copy_from_slice(&second.to_le_bytes());
        assert!(memory.hold(run, first) && memory.hold(run + 8, second));
        let (moved, kept) = memory.replace(run, 8, 8).unwrap();
        assert_eq!(kept, 8);
        assert_eq!(memory.holder(first), Some(moved), "kept with its slot");
        assert!(memory.read(second, 1).is_none(), "ended with its slot");
        assert_eq!(memory.live(), 2);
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

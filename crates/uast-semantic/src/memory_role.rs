use serde::{Deserialize, Serialize};

/// What a function the program calls but does not define does with memory,
/// as a frontend states it of the functions its language's library gives
/// (C's `malloc`, `calloc` and `free`, C++'s `operator new` and `operator
/// delete`, Pascal's `GetMem` and `FreeMem`). Each number is the index of
/// an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MemoryRole {
    /// Returns the address of fresh memory of `size` bytes that nothing
    /// else reaches, its contents unspecified, or null.
    Allocates { size: usize },
    /// Returns the address of fresh memory of `count` times `size` bytes
    /// that nothing else reaches, every byte zero, or null.
    AllocatesZeroed { count: usize, size: usize },
    /// Ends the memory `pointer` is the address of, which one of the
    /// allocating functions returned, and returns the address of fresh
    /// memory of `size` bytes whose first bytes are those the old memory
    /// held, as many as both have, the rest unspecified; or null. A null
    /// `pointer` makes it a plain allocation.
    Resizes { pointer: usize, size: usize },
    /// Reads the elements of 8 bits at `pointer` up to the first that is
    /// zero and returns how many came before it, and does nothing else.
    Measures { pointer: usize },
    /// Returns how many elements of `size` bytes the memory `pointer` is
    /// the address of holds, which one of the allocating functions
    /// returned: all of it, from its start; 0 for a null `pointer`. It
    /// does nothing else.
    Counts { pointer: usize, size: usize },
    /// Ends the life of the memory `pointer` is the address of, which one
    /// of the allocating functions returned; a null `pointer` does nothing.
    Releases { pointer: usize },
}

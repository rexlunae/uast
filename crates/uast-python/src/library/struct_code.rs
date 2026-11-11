/// A `struct` format character: what one field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum StructCode {
    /// `x`: a pad byte, holding no value.
    Pad,
    /// `c`: a bytes object of length one.
    Char,
    /// `?`: a bool.
    Bool,
    /// `b h i l q n` (signed) and `B H I L Q N P` (unsigned).
    Integer { signed: bool },
    /// `e`: IEEE 754 half precision.
    Half,
    /// `f`.
    Float,
    /// `d`.
    Double,
    /// `s`: bytes of the field's length.
    Bytes,
    /// `p`: bytes after a length byte.
    Pascal,
}

impl StructCode {
    /// The code for format character `c`, and its size in bytes; `native`
    /// formats (`@`) use the host's C sizes and have `n`, `N` and `P`.
    pub fn of(c: char, native: bool) -> Option<(StructCode, usize)> {
        use StructCode::*;
        let long = if native {
            std::mem::size_of::<std::ffi::c_long>()
        } else {
            4
        };
        Some(match c {
            'x' => (Pad, 1),
            'c' => (Char, 1),
            '?' => (Bool, 1),
            'b' | 'B' => (Integer { signed: c == 'b' }, 1),
            'h' | 'H' => (Integer { signed: c == 'h' }, 2),
            'i' | 'I' => (Integer { signed: c == 'i' }, 4),
            'l' | 'L' => (Integer { signed: c == 'l' }, long),
            'q' | 'Q' => (Integer { signed: c == 'q' }, 8),
            'n' | 'N' | 'P' if native => {
                (Integer { signed: c == 'n' }, std::mem::size_of::<usize>())
            }
            'e' => (Half, 2),
            'f' => (Float, 4),
            'd' => (Double, 8),
            's' => (Bytes, 1),
            'p' => (Pascal, 1),
            _ => return None,
        })
    }

    /// How many values a field of `count` of this code takes or gives.
    pub fn values(self, count: usize) -> usize {
        match self {
            StructCode::Pad => 0,
            StructCode::Bytes | StructCode::Pascal => 1,
            _ => count,
        }
    }
}

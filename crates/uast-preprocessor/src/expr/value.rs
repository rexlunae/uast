/// A value of `intmax_t` or `uintmax_t`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Value {
    pub(super) bits: u64,
    pub(super) unsigned: bool,
}

impl Value {
    pub(super) fn signed(v: i64) -> Self {
        Value {
            bits: v as u64,
            unsigned: false,
        }
    }
    pub(super) fn truth(b: bool) -> Self {
        Value::signed(b as i64)
    }
    pub(super) fn nonzero(self) -> bool {
        self.bits != 0
    }
}

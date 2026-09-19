use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PermissionBits {
    pub read: bool,
    pub write: bool,
    pub execute: bool,
}

impl PermissionBits {
    pub fn to_octal(self) -> u8 {
        (u8::from(self.read) << 2) | (u8::from(self.write) << 1) | u8::from(self.execute)
    }
}

impl From<u8> for PermissionBits {
    fn from(bits: u8) -> Self {
        Self {
            read: bits & 0b100 != 0,
            write: bits & 0b010 != 0,
            execute: bits & 0b001 != 0,
        }
    }
}

impl From<PermissionBits> for u8 {
    fn from(bits: PermissionBits) -> Self {
        bits.to_octal()
    }
}

#[cfg(test)]
mod tests {
    use super::PermissionBits;

    #[test]
    fn permission_bits_roundtrip_octal_digits() {
        let bits = PermissionBits::from(0b101);

        assert!(bits.read);
        assert!(!bits.write);
        assert!(bits.execute);
        assert_eq!(bits.to_octal(), 0b101);

        assert_eq!(PermissionBits::from(0b110).to_octal(), 0b110);
        assert_eq!(u8::from(bits), 0b101);
        assert_eq!(PermissionBits::default().to_octal(), 0);
    }
}

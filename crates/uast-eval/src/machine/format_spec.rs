//! One `printf` conversion's flags, width and precision.

#[derive(Default)]
pub(super) struct Spec {
    pub(super) left: bool,
    pub(super) plus: bool,
    pub(super) space: bool,
    pub(super) alternate: bool,
    pub(super) zero: bool,
    pub(super) width: usize,
    pub(super) precision: Option<usize>,
}

impl Spec {
    /// `text` padded to the width with spaces.
    pub(super) fn pad(&self, text: Vec<u8>) -> Vec<u8> {
        let fill = self.width.saturating_sub(text.len());
        let spaces = vec![b' '; fill];
        if self.left {
            [text, spaces].concat()
        } else {
            [spaces, text].concat()
        }
    }

    /// A number's sign, prefix and digits padded to the width: with zeros
    /// after the sign when `0` is given (and no precision for an
    /// integer), else with spaces.
    pub(super) fn pad_number(&self, sign: &str, prefix: &str, digits: &str) -> Vec<u8> {
        let length = sign.len() + prefix.len() + digits.len();
        let fill = self.width.saturating_sub(length);
        if self.zero && !self.left && self.precision.is_none() {
            format!("{sign}{prefix}{}{digits}", "0".repeat(fill)).into_bytes()
        } else {
            self.pad(format!("{sign}{prefix}{digits}").into_bytes())
        }
    }
}

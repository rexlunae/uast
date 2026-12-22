use std::cmp::Ordering;
use std::fmt;

/// Exact base-10 fixed-precision runtime decimal value (`scaled * 10^-scale`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct DecimalValue {
    pub(crate) scaled: i128,
    pub(crate) scale: u8,
}

impl DecimalValue {
    /// Parses a decimal spelling (e.g. `"1.2"`, `"-0.05"`, `"42"`) at `scale`.
    pub(crate) fn parse(text: &str, scale: u8) -> Option<Self> {
        let cleaned = text.replace('_', "");
        let s = cleaned.trim();
        let (neg, rest) = if let Some(r) = s.strip_prefix('-') {
            (true, r)
        } else if let Some(r) = s.strip_prefix('+') {
            (false, r)
        } else {
            (false, s)
        };
        let (int_part, frac_part) = match rest.split_once('.') {
            Some((a, b)) => (a, b),
            None => (rest, ""),
        };
        if int_part.is_empty() && frac_part.is_empty() {
            return None;
        }
        let target_scale = scale.max(u8::try_from(frac_part.len()).ok()?);
        let mut acc: i128 = 0;
        for ch in int_part.chars() {
            let d = ch.to_digit(10)?;
            acc = acc.checked_mul(10)?.checked_add(i128::from(d))?;
        }
        let mut frac_digits: u8 = 0;
        for ch in frac_part.chars() {
            let d = ch.to_digit(10)?;
            acc = acc.checked_mul(10)?.checked_add(i128::from(d))?;
            frac_digits = frac_digits.checked_add(1)?;
        }
        for _ in frac_digits..target_scale {
            acc = acc.checked_mul(10)?;
        }
        let scaled = if neg { acc.checked_neg()? } else { acc };
        Some(Self {
            scaled,
            scale: target_scale,
        })
    }

    /// Scales `self` and `other` to their common precision `max(self.scale, other.scale)`.
    pub(crate) fn align(self, other: Self) -> Option<(i128, i128, u8)> {
        let scale = self.scale.max(other.scale);
        let a = self.rescale(scale)?;
        let b = other.rescale(scale)?;
        Some((a, b, scale))
    }

    fn rescale(self, target: u8) -> Option<i128> {
        let diff = u32::from(target.checked_sub(self.scale)?);
        let factor = 10i128.checked_pow(diff)?;
        self.scaled.checked_mul(factor)
    }

    pub(crate) fn add(self, other: Self) -> Option<Self> {
        let (a, b, scale) = self.align(other)?;
        Some(Self {
            scaled: a.checked_add(b)?,
            scale,
        })
    }

    pub(crate) fn sub(self, other: Self) -> Option<Self> {
        let (a, b, scale) = self.align(other)?;
        Some(Self {
            scaled: a.checked_sub(b)?,
            scale,
        })
    }

    pub(crate) fn mul(self, other: Self) -> Option<Self> {
        let scale = self.scale.checked_add(other.scale)?;
        Some(Self {
            scaled: self.scaled.checked_mul(other.scaled)?,
            scale,
        })
    }

    pub(crate) fn div(self, other: Self) -> Option<Self> {
        if other.scaled == 0 {
            return None;
        }
        let (a, b, scale) = self.align(other)?;
        let factor = 10i128.checked_pow(u32::from(scale))?;
        let scaled = a.checked_mul(factor)?.checked_div(b)?;
        Some(Self { scaled, scale })
    }

    pub(crate) fn rem(self, other: Self) -> Option<Self> {
        if other.scaled == 0 {
            return None;
        }
        let (a, b, scale) = self.align(other)?;
        Some(Self {
            scaled: a.checked_rem(b)?,
            scale,
        })
    }

    pub(crate) fn neg(self) -> Option<Self> {
        Some(Self {
            scaled: self.scaled.checked_neg()?,
            scale: self.scale,
        })
    }

    pub(crate) fn cmp_exact(self, other: Self) -> Option<Ordering> {
        let (a, b, _) = self.align(other)?;
        Some(a.cmp(&b))
    }
}

impl fmt::Display for DecimalValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.scale == 0 {
            return write!(f, "{}", self.scaled);
        }
        let sign = if self.scaled < 0 { "-" } else { "" };
        let mag = self.scaled.unsigned_abs();
        let divisor = 10u128.pow(u32::from(self.scale));
        let int_part = mag / divisor;
        let frac_part = mag % divisor;
        write!(
            f,
            "{sign}{int_part}.{frac_part:0width$}",
            width = usize::from(self.scale)
        )
    }
}

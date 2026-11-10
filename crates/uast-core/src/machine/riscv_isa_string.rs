use serde::{Deserialize, Deserializer, Serialize};
use std::{fmt, str::FromStr};

use super::{InstructionSet, MachineError, RiscvExtension};

/// A RISC-V ISA string (`rv64gc`, `rv64imafdc_zba_zbb`, `rv32i2p1_m2p0_zicsr2p0`): the
/// register width, then the extensions a program may use, as `-march` and an ELF's
/// `Tag_RISCV_arch` attribute write them.
///
/// RISC-V names what a processor implements this way rather than by model, so this is
/// the RISC-V counterpart of [`Processor`](crate::Processor). The base (`i` or `e`)
/// comes first among the extensions; `g` is read as what it stands for (`i`, `m`, `a`,
/// `f`, `d`, `zicsr`, `zifencei`). Single-letter extensions may run together (`imafdc`)
/// or be separated by `_`; longer ones (`z…`, `s…`, `x…`) are separated by `_`. Each
/// may carry a version (`2p1`, or a lone major `2`). Letters are read in any case and
/// kept lower-cased; an extension named twice is an error.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(into = "String")]
pub struct RiscvIsaString {
    xlen: u16,
    extensions: Vec<RiscvExtension>,
}

fn invalid(value: &str, why: &str) -> MachineError {
    MachineError(format!("{value:?} is not a RISC-V ISA string: {why}"))
}

/// A version written after an extension's name at `text`'s start (`2p1`, `2`), and
/// what follows it.
fn version(text: &str) -> (Option<(u32, u32)>, &str) {
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let major = digits(text);
    if major == 0 {
        return (None, text);
    }
    let Ok(major_value) = text[..major].parse() else {
        return (None, text);
    };
    let rest = &text[major..];
    if let Some(after) = rest.strip_prefix('p') {
        let minor = digits(after);
        if minor > 0
            && let Ok(minor_value) = after[..minor].parse()
        {
            return (Some((major_value, minor_value)), &after[minor..]);
        }
    }
    (Some((major_value, 0)), rest)
}

/// Where a longer extension's name ends: before a trailing version (`1p0`, `2`) that
/// follows a letter, or at the end.
fn name_end(token: &str) -> usize {
    let bytes = token.as_bytes();
    let digits_before = |end: usize| {
        bytes[..end]
            .iter()
            .rev()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let after_letter = |at: usize| at > 0 && bytes[at - 1].is_ascii_alphabetic();
    let minor = digits_before(bytes.len());
    if minor == 0 {
        return bytes.len();
    }
    let p = bytes.len() - minor;
    if p > 0 && bytes[p - 1] == b'p' {
        let major = digits_before(p - 1);
        let start = p - 1 - major;
        if major > 0 && after_letter(start) {
            return start;
        }
    }
    if after_letter(p) { p } else { bytes.len() }
}

impl RiscvIsaString {
    /// The width of the integer registers: 32, 64 or 128.
    pub fn xlen(&self) -> u16 {
        self.xlen
    }

    /// The instruction set: `riscv32`, `riscv64` or `riscv128`.
    pub fn isa(&self) -> InstructionSet {
        format!("riscv{}", self.xlen)
            .parse()
            .expect("the RISC-V instruction sets are registered")
    }

    /// The extensions, the base first, in the order written.
    pub fn extensions(&self) -> &[RiscvExtension] {
        &self.extensions
    }

    /// Whether the string names extension `name` (`m`, `zba`), in any case.
    pub fn has(&self, name: &str) -> bool {
        self.extensions
            .iter()
            .any(|extension| extension.name.eq_ignore_ascii_case(name))
    }

    fn push(&mut self, value: &str, extension: RiscvExtension) -> Result<(), MachineError> {
        if self.has(&extension.name) {
            return Err(invalid(
                value,
                &format!("{} is named twice", extension.name),
            ));
        }
        self.extensions.push(extension);
        Ok(())
    }
}

impl FromStr for RiscvIsaString {
    type Err = MachineError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let lower = value.to_ascii_lowercase();
        let rest = lower
            .strip_prefix("rv")
            .ok_or_else(|| invalid(value, "no `rv` prefix"))?;
        let width = rest.bytes().take_while(u8::is_ascii_digit).count();
        let xlen = match &rest[..width] {
            "32" => 32,
            "64" => 64,
            "128" => 128,
            _ => return Err(invalid(value, "the width is not 32, 64 or 128")),
        };
        let mut isa = Self {
            xlen,
            extensions: Vec::new(),
        };
        let body = &rest[width..];
        if !body.starts_with(['i', 'e', 'g']) {
            return Err(invalid(value, "the base is not i, e or g"));
        }
        for token in body.split('_') {
            if token.is_empty() {
                return Err(invalid(value, "an empty extension"));
            }
            if token.len() > 1 && token.starts_with(['z', 's', 'x']) {
                // A longer extension: its name ends with a letter, and a version may
                // follow it (`zve32x1p0` is `zve32x` 1.0, `zvl128b` has none).
                let end = name_end(token);
                let (version, after) = version(&token[end..]);
                if end <= 1
                    || !after.is_empty()
                    || !token[..end]
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                {
                    return Err(invalid(value, &format!("{token:?} is malformed")));
                }
                isa.push(
                    value,
                    RiscvExtension {
                        name: token[..end].to_string(),
                        version,
                    },
                )?;
                continue;
            }
            // Single letters, each with an optional version.
            let mut text = token;
            while let Some(letter) = text.chars().next() {
                if !letter.is_ascii_lowercase() || matches!(letter, 'z' | 's' | 'x') {
                    return Err(invalid(value, &format!("{token:?} is malformed")));
                }
                let (version, after) = version(&text[1..]);
                text = after;
                if letter == 'g' {
                    if version.is_some() {
                        return Err(invalid(value, "g takes no version"));
                    }
                    for name in ["i", "m", "a", "f", "d", "zicsr", "zifencei"] {
                        isa.push(value, RiscvExtension::new(name))?;
                    }
                    continue;
                }
                isa.push(
                    value,
                    RiscvExtension {
                        name: letter.to_string(),
                        version,
                    },
                )?;
            }
        }
        if !matches!(isa.extensions[0].name.as_str(), "i" | "e") {
            return Err(invalid(value, "the base is not i, e or g"));
        }
        if isa.extensions[1..]
            .iter()
            .any(|extension| matches!(extension.name.as_str(), "i" | "e"))
        {
            return Err(invalid(value, "a second base"));
        }
        Ok(isa)
    }
}

impl<'de> Deserialize<'de> for RiscvIsaString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

impl From<RiscvIsaString> for String {
    fn from(value: RiscvIsaString) -> Self {
        value.to_string()
    }
}

/// Written as the toolchains write a canonical string: `rv64`, then every extension
/// with its version, separated by `_` (`rv64i2p1_m2p0_zicsr`).
impl fmt::Display for RiscvIsaString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rv{}", self.xlen)?;
        for (index, extension) in self.extensions.iter().enumerate() {
            if index > 0 {
                f.write_str("_")?;
            }
            write!(f, "{extension}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::RiscvIsaString;

    fn names(isa: &RiscvIsaString) -> Vec<String> {
        isa.extensions()
            .iter()
            .map(|extension| extension.to_string())
            .collect()
    }

    #[test]
    fn g_stands_for_its_extensions_and_letters_run_together() {
        let isa: RiscvIsaString = "rv64gc".parse().unwrap();
        assert_eq!(isa.xlen(), 64);
        assert_eq!(isa.isa().as_str(), "riscv64");
        assert_eq!(
            names(&isa),
            ["i", "m", "a", "f", "d", "zicsr", "zifencei", "c"]
        );
        assert!(isa.has("zicsr") && isa.has("C") && !isa.has("v"));
        let isa: RiscvIsaString = "RV32IMAC_Zba_zbb".parse().unwrap();
        assert_eq!(names(&isa), ["i", "m", "a", "c", "zba", "zbb"]);
        assert_eq!(isa.isa().as_str(), "riscv32");
        assert_eq!(isa.to_string(), "rv32i_m_a_c_zba_zbb");
    }

    #[test]
    fn versions_follow_each_name() {
        let text = "rv64i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0_zve32x1p0_zvl128b1p0_xtheadba";
        let isa: RiscvIsaString = text.parse().unwrap();
        let extensions = isa.extensions();
        assert_eq!(extensions[0].version, Some((2, 1)));
        assert_eq!(extensions[7].name, "zve32x");
        assert_eq!(extensions[7].version, Some((1, 0)));
        assert_eq!(extensions[8].name, "zvl128b");
        assert_eq!(extensions[9].version, None);
        assert!(extensions[0].is_single_letter() && !extensions[9].is_single_letter());
        // The canonical spelling reads back to itself.
        assert_eq!(isa.to_string(), text);
        assert_eq!(text.parse::<RiscvIsaString>().unwrap(), isa);
        // A lone major version is `.0`; letters with versions may run together.
        let isa: RiscvIsaString = "rv128e2m".parse().unwrap();
        assert_eq!(isa.xlen(), 128);
        assert_eq!(names(&isa), ["e2p0", "m"]);
        assert_eq!(isa.isa().as_str(), "riscv128");
        // A longer name with a lone major version.
        let isa: RiscvIsaString = "rv64i_zba2".parse().unwrap();
        assert_eq!(isa.extensions()[1].name, "zba");
        assert_eq!(isa.extensions()[1].version, Some((2, 0)));
    }

    #[test]
    fn malformed_strings_are_errors() {
        for text in [
            "",
            "rv",
            "rv64",
            "x86_64",
            "rv16i",
            "rv64m",
            "rv64imm",
            "rv64gm",
            "rv64g2",
            "rv64i_e",
            "rv64i__m",
            "rv64i_zba_zba",
            "rv64i_zba-1",
            "rv64izba",
            "rv64i_z",
            "rv64i_z2",
        ] {
            assert!(text.parse::<RiscvIsaString>().is_err(), "{text}");
        }
    }

    #[test]
    fn strings_serialize_canonically() {
        let isa: RiscvIsaString = "rv64gc".parse().unwrap();
        let json = serde_json::to_string(&isa).unwrap();
        assert_eq!(json, "\"rv64i_m_a_f_d_zicsr_zifencei_c\"");
        assert_eq!(serde_json::from_str::<RiscvIsaString>(&json).unwrap(), isa);
        assert!(serde_json::from_str::<RiscvIsaString>("\"rv64\"").is_err());
    }
}

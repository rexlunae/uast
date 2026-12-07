//! What an AMDGPU code object's header says about the processor its code is for.

use crate::amdgpu_header::AmdgpuHeader;
use uast_core::{AttributeValue, Processor};

/// `EF_AMDGPU_MACH` values and the processors they name, as LLVM's `ELF.h` lists them.
const MACHINES: &[(u32, &str)] = &[
    (0x01, "r600"),
    (0x02, "r630"),
    (0x03, "rs880"),
    (0x04, "rv670"),
    (0x05, "rv710"),
    (0x06, "rv730"),
    (0x07, "rv770"),
    (0x08, "cedar"),
    (0x09, "cypress"),
    (0x0a, "juniper"),
    (0x0b, "redwood"),
    (0x0c, "sumo"),
    (0x0d, "barts"),
    (0x0e, "caicos"),
    (0x0f, "cayman"),
    (0x10, "turks"),
    (0x20, "gfx600"),
    (0x21, "gfx601"),
    (0x22, "gfx700"),
    (0x23, "gfx701"),
    (0x24, "gfx702"),
    (0x25, "gfx703"),
    (0x26, "gfx704"),
    (0x28, "gfx801"),
    (0x29, "gfx802"),
    (0x2a, "gfx803"),
    (0x2b, "gfx810"),
    (0x2c, "gfx900"),
    (0x2d, "gfx902"),
    (0x2e, "gfx904"),
    (0x2f, "gfx906"),
    (0x30, "gfx908"),
    (0x31, "gfx909"),
    (0x32, "gfx90c"),
    (0x33, "gfx1010"),
    (0x34, "gfx1011"),
    (0x35, "gfx1012"),
    (0x36, "gfx1030"),
    (0x37, "gfx1031"),
    (0x38, "gfx1032"),
    (0x39, "gfx1033"),
    (0x3a, "gfx602"),
    (0x3b, "gfx705"),
    (0x3c, "gfx805"),
    (0x3d, "gfx1035"),
    (0x3e, "gfx1034"),
    (0x3f, "gfx90a"),
    (0x41, "gfx1100"),
    (0x42, "gfx1013"),
    (0x43, "gfx1150"),
    (0x44, "gfx1103"),
    (0x45, "gfx1036"),
    (0x46, "gfx1101"),
    (0x47, "gfx1102"),
    (0x48, "gfx1200"),
    (0x49, "gfx1250"),
    (0x4a, "gfx1151"),
    (0x4c, "gfx942"),
    (0x4e, "gfx1201"),
    (0x4f, "gfx950"),
    (0x50, "gfx1310"),
    (0x51, "gfx9-generic"),
    (0x52, "gfx10-1-generic"),
    (0x53, "gfx10-3-generic"),
    (0x54, "gfx11-generic"),
    (0x55, "gfx1152"),
    (0x57, "gfx1154"),
    (0x58, "gfx1153"),
    (0x59, "gfx12-generic"),
    (0x5a, "gfx1251"),
    (0x5b, "gfx12-5-generic"),
    (0x5c, "gfx1172"),
    (0x5d, "gfx1170"),
    (0x5e, "gfx1171"),
    (0x5f, "gfx9-4-generic"),
    (0x62, "gfx11-7-generic"),
    (0x63, "gfx13-generic"),
    (0xeb, "gfx1250-strict"),
];

/// `ELFOSABI_AMDGPU_HSA`, `_PAL` and `_MESA3D`.
const HSA: u8 = 64;
const PAL: u8 = 65;
const MESA3D: u8 = 66;

/// The processor attributes of an `EM_AMDGPU` image whose header has flags `flags`,
/// OS ABI `os_abi` and ABI version `abi_version`: the `processor` the low byte of the
/// flags names (`gfx90a`, `gfx1100`), and the `xnack` and `sramecc` settings the code
/// was built for, as `on`, `off` or `any`, where the flags state them.
///
/// The flags name the processor from code-object version 3 (HSA ABI version 1) on, and
/// for PAL and Mesa; version 3 marks a feature that is on with one bit, and later
/// versions spend two bits on each, distinguishing off, on, any and unsupported. A
/// version 2 code object names its processor in a note instead, so its flags give none.
/// A generic target (`gfx11-generic`) carries its version in the flags' top byte, kept
/// as `generic_version`.
pub(crate) fn attributes(flags: u32, os_abi: u8, abi_version: u8) -> Vec<(String, AttributeValue)> {
    header(flags, os_abi, abi_version).map_or_else(Vec::new, |header| header.attributes())
}

/// What the header says about the processor, with the processor as a type and the
/// settings beside it as the attributes that state them.
pub(crate) fn header(flags: u32, os_abi: u8, abi_version: u8) -> Option<AmdgpuHeader> {
    let text = |key: &str, value: &str| (key.to_string(), AttributeValue::Text(value.to_string()));
    match os_abi {
        HSA if abi_version >= 1 => {}
        PAL | MESA3D => {}
        _ => return None,
    }
    let (_, name) = MACHINES.iter().find(|(mach, _)| *mach == flags & 0xff)?;
    let processor: Processor = name.parse().ok()?;
    let mut settings = vec![];
    if os_abi == HSA && abi_version == 1 {
        for (bit, feature) in [(0x100, "xnack"), (0x200, "sramecc")] {
            if flags & bit != 0 {
                settings.push(text(feature, "on"));
            }
        }
    } else {
        for (shift, feature) in [(8, "xnack"), (10, "sramecc")] {
            let setting = match (flags >> shift) & 0b11 {
                1 => Some("any"),
                2 => Some("off"),
                3 => Some("on"),
                _ => None,
            };
            if let Some(setting) = setting {
                settings.push(text(feature, setting));
            }
        }
    }
    let generic = flags >> 24;
    if name.ends_with("generic") && generic != 0 {
        settings.push((
            "generic_version".to_string(),
            AttributeValue::Integer(i64::from(generic)),
        ));
    }
    Some(AmdgpuHeader {
        processor,
        settings,
    })
}

#[cfg(test)]
mod tests {
    use super::attributes;
    use uast_core::{AttributeValue, InstructionSet};

    fn texts(flags: u32, os_abi: u8, abi_version: u8) -> Vec<(String, String)> {
        attributes(flags, os_abi, abi_version)
            .into_iter()
            .map(|(key, value)| match value {
                AttributeValue::Text(text) => (key, text),
                AttributeValue::Integer(number) => (key, number.to_string()),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn the_flags_name_the_processor_and_its_features() {
        // clang's gfx90a object: code object version 5, xnack and sramecc any.
        assert_eq!(
            texts(0x53f, 64, 3),
            pairs(&[
                ("processor", "gfx90a"),
                ("xnack", "any"),
                ("sramecc", "any")
            ])
        );
        assert_eq!(texts(0x41, 64, 3), pairs(&[("processor", "gfx1100")]));
        assert_eq!(
            texts(0xe3f, 64, 2),
            pairs(&[("processor", "gfx90a"), ("xnack", "off"), ("sramecc", "on")])
        );
        // Version 3: one bit per feature that is on.
        assert_eq!(
            texts(0x12f, 64, 1),
            pairs(&[("processor", "gfx906"), ("xnack", "on")])
        );
        assert_eq!(
            texts(0x0100_0054, 64, 4),
            pairs(&[("processor", "gfx11-generic"), ("generic_version", "1")])
        );
        assert_eq!(texts(0x36, 65, 0), pairs(&[("processor", "gfx1030")]));
    }

    #[test]
    fn every_machine_is_a_registered_processor() {
        for &(_, name) in super::MACHINES {
            let processor: uast_core::Processor = name.parse().unwrap();
            assert!(
                matches!(
                    processor.isa(),
                    InstructionSet::AMDGCN | InstructionSet::R600
                ),
                "{name}"
            );
        }
    }

    #[test]
    fn a_version_2_object_or_an_unknown_machine_names_none() {
        assert!(texts(0x2c, 64, 0).is_empty());
        assert!(texts(0x27, 64, 3).is_empty());
        assert!(texts(0x2c, 0, 0).is_empty());
    }
}

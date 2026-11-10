//! What an ELF file says about the processor its code needs, beyond its machine: the
//! x86-64 level in a GNU property note, and the RISC-V ISA string in the RISC-V
//! attributes section.

use uast_core::{Processor, RiscvIsaString};

/// `NT_GNU_PROPERTY_TYPE_0`, and the property naming the x86 ISA levels the code needs.
const NT_GNU_PROPERTY_TYPE_0: u32 = 5;
const GNU_PROPERTY_X86_ISA_1_NEEDED: u32 = 0xc000_8002;
/// `Tag_File`, which holds the attributes of the whole file, and `Tag_RISCV_arch`.
const TAG_FILE: u64 = 1;
const TAG_RISCV_ARCH: u64 = 5;

fn word(data: &[u8], at: usize, big: bool) -> Option<u32> {
    let bytes: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(if big {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    })
}

fn align(value: usize, to: usize) -> Option<usize> {
    value.checked_add(to - 1).map(|value| value / to * to)
}

/// The x86-64 level a `.note.gnu.property` section's notes say the code needs: the
/// highest level of the `GNU_PROPERTY_X86_ISA_1_NEEDED` masks, OR-ed together. Notes
/// and properties are padded to `alignment` (8 in a 64-bit file, 4 in a 32-bit one).
pub(crate) fn x86_64_level(data: &[u8], alignment: usize, big: bool) -> Option<Processor> {
    let mut needed = 0u32;
    let mut at = 0;
    while at + 12 <= data.len() {
        let name_size = word(data, at, big)? as usize;
        let desc_size = word(data, at + 4, big)? as usize;
        let kind = word(data, at + 8, big)?;
        let desc = at + align(12 + name_size, alignment)?;
        let end = desc.checked_add(desc_size)?;
        let name = data.get(at + 12..at + 12 + name_size)?;
        let properties = data.get(desc..end)?;
        if kind == NT_GNU_PROPERTY_TYPE_0 && name == b"GNU\0" {
            let mut property = 0;
            while property + 8 <= properties.len() {
                let pr_type = word(properties, property, big)?;
                let size = word(properties, property + 4, big)? as usize;
                if pr_type == GNU_PROPERTY_X86_ISA_1_NEEDED && size >= 4 {
                    needed |= word(properties, property + 8, big)?;
                }
                property = align(property.checked_add(8 + size)?, alignment)?;
            }
        }
        at = align(end, alignment)?;
    }
    Processor::x86_64_level(needed)
}

/// A ULEB128 number at `*at`, which moves past it.
fn uleb(data: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    let mut shift = 0;
    loop {
        let byte = *data.get(*at)?;
        *at += 1;
        if shift < 64 {
            value |= u64::from(byte & 0x7f) << shift;
        }
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
    }
}

/// The ISA string a `.riscv.attributes` section's `Tag_RISCV_arch` gives: format
/// version `A`, then subsections (a length, a vendor name, `riscv`), each holding
/// `Tag_File` attributes: ULEB tags, an odd tag's value a NUL-terminated string and an
/// even tag's a ULEB number.
pub(crate) fn riscv_arch(data: &[u8], big: bool) -> Option<RiscvIsaString> {
    if data.first() != Some(&b'A') {
        return None;
    }
    let mut at = 1;
    while at < data.len() {
        let length = word(data, at, big)? as usize;
        let end = at
            .checked_add(length)
            .filter(|&end| end <= data.len() && length >= 4)?;
        let vendor_end = at + 4 + data.get(at + 4..end)?.iter().position(|&b| b == 0)?;
        if &data[at + 4..vendor_end] == b"riscv" {
            let mut sub = vendor_end + 1;
            while sub < end {
                // A tag, then its size counted from the tag.
                let tag_start = sub;
                let tag = uleb(data, &mut sub)?;
                let size = word(data, sub, big)? as usize;
                let sub_end = tag_start
                    .checked_add(size)
                    .filter(|&e| e <= end && e > sub)?;
                sub += 4;
                if tag == TAG_FILE {
                    while sub < sub_end {
                        let attribute = uleb(data, &mut sub)?;
                        if attribute % 2 == 1 {
                            let text_end =
                                sub + data.get(sub..sub_end)?.iter().position(|&b| b == 0)?;
                            if attribute == TAG_RISCV_ARCH {
                                return std::str::from_utf8(&data[sub..text_end])
                                    .ok()?
                                    .parse()
                                    .ok();
                            }
                            sub = text_end + 1;
                        } else {
                            uleb(data, &mut sub)?;
                        }
                    }
                }
                sub = sub_end.max(sub);
            }
        }
        at = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{riscv_arch, x86_64_level};

    /// A GNU property note holding `properties` (type, value), padded to 8.
    fn note(properties: &[(u32, u32)]) -> Vec<u8> {
        let mut desc = Vec::new();
        for &(kind, value) in properties {
            desc.extend(kind.to_le_bytes());
            desc.extend(4u32.to_le_bytes());
            desc.extend(value.to_le_bytes());
            desc.extend([0; 4]);
        }
        let mut bytes = Vec::new();
        bytes.extend(4u32.to_le_bytes());
        bytes.extend((desc.len() as u32).to_le_bytes());
        bytes.extend(5u32.to_le_bytes());
        bytes.extend(b"GNU\0");
        bytes.extend(desc);
        bytes
    }

    #[test]
    fn the_needed_levels_of_every_note_are_combined() {
        // The ISA-used property is not what the code needs; the needed masks OR.
        let mut data = note(&[(0xc001_0002, 0b1111), (0xc000_8002, 0b0100)]);
        assert_eq!(x86_64_level(&data, 8, false).unwrap().as_str(), "x86-64-v3");
        data.extend(note(&[(0xc000_8002, 0b0011)]));
        assert_eq!(x86_64_level(&data, 8, false).unwrap().as_str(), "x86-64-v3");
        // Only GNU's notes count, and a note cut short names nothing.
        let mut other = note(&[(0xc000_8002, 0b1000)]);
        other[12..16].copy_from_slice(b"XYZ\0");
        assert_eq!(x86_64_level(&other, 8, false), None);
        assert_eq!(x86_64_level(&data[..data.len() - 4], 8, false), None);
        assert_eq!(x86_64_level(&[], 8, false), None);
    }

    /// A `.riscv.attributes` section whose `Tag_File` holds `attributes`, after a
    /// `Tag_Section` whose own arch must not be taken for the file's.
    fn attributes(attributes: &[u8]) -> Vec<u8> {
        let mut file = vec![2];
        file.extend(12u32.to_le_bytes());
        file.extend(b"\x05rv32i\0");
        file.push(1);
        file.extend(((attributes.len() + 5) as u32).to_le_bytes());
        file.extend(attributes);
        let mut bytes = vec![b'A'];
        bytes.extend(((file.len() + 10) as u32).to_le_bytes());
        bytes.extend(b"riscv\0");
        bytes.extend(file);
        bytes
    }

    #[test]
    fn the_arch_attribute_is_found_among_the_others() {
        // Tag_RISCV_stack_align (4) = 16, a vendor's string tag (67), then
        // Tag_RISCV_arch (5).
        let mut list = vec![4, 16, 67];
        list.extend(b"x\0");
        list.push(5);
        list.extend(b"rv64gc_zba\0");
        list.extend([6, 1]);
        let arch = riscv_arch(&attributes(&list), false).unwrap();
        assert_eq!(arch.to_string(), "rv64i_m_a_f_d_zicsr_zifencei_c_zba");
        // No arch, a malformed one, a wrong format version or vendor: none.
        assert_eq!(riscv_arch(&attributes(&[4, 16]), false), None);
        let mut bad = vec![5];
        bad.extend(b"x86\0");
        assert_eq!(riscv_arch(&attributes(&bad), false), None);
        let mut wrong = attributes(&list);
        wrong[0] = b'B';
        assert_eq!(riscv_arch(&wrong, false), None);
        let mut vendor = attributes(&list);
        vendor[5] = b'R';
        assert_eq!(riscv_arch(&vendor, false), None);
        let whole = attributes(&list);
        assert_eq!(riscv_arch(&whole[..whole.len() - 3], false), None);
    }
}

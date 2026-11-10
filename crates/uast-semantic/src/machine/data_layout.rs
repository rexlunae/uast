use super::instruction_view::leaf_text;
use std::collections::BTreeMap;
use uast_core::{AttributeValue, ByteOrder, InstructionSet, MachineNode, NodeId, Tree};

/// One labelled run of initialized data in an assembly program: what a `.data`,
/// `.rodata` or `.bss` label names, or a `.comm` symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DataObject {
    /// Its bytes, in the order memory holds them.
    pub(crate) bytes: Vec<u8>,
    /// The width in bytes of every value the directives wrote, when they all wrote
    /// values of one width; `1` for strings, fills and mixed widths.
    pub(crate) unit: u16,
    /// An alignment directive followed its bytes: it places whatever comes next,
    /// and more bytes of this object after it would sit past padding.
    pub(crate) padded: bool,
}

/// The data objects of a program, by label. A label whose data this reader cannot
/// state exactly (a symbol's address, a float, padding inside the object) names no
/// object, so a reference to it stays untranslated rather than wrong.
pub(crate) fn data_objects(
    tree: &Tree,
    source: &[u8],
    program: NodeId,
    isa: InstructionSet,
    order: ByteOrder,
) -> BTreeMap<String, DataObject> {
    let mut objects = BTreeMap::new();
    let mut current: Option<(String, Option<DataObject>)> = None;
    let finish = |current: &mut Option<(String, Option<DataObject>)>,
                  objects: &mut BTreeMap<String, DataObject>| {
        if let Some((name, Some(object))) = current.take()
            && !object.bytes.is_empty()
        {
            objects.entry(name).or_insert(object);
        }
    };
    for id in tree.subtree_ids(program).into_iter().skip(1) {
        match MachineNode::from_type(tree.node(id).node_type) {
            Some(MachineNode::Label) => {
                finish(&mut current, &mut objects);
                if let Some(AttributeValue::Text(name)) = tree.node(id).attribute("name") {
                    current = Some((
                        name.clone(),
                        Some(DataObject {
                            bytes: vec![],
                            unit: 0,
                            padded: false,
                        }),
                    ));
                }
            }
            Some(MachineNode::Instruction | MachineNode::Data) => {
                // A label before code names code.
                current = None;
            }
            Some(MachineNode::Directive) => {
                let name = match tree.node(id).attribute("name") {
                    Some(AttributeValue::Text(name)) => name.to_ascii_lowercase(),
                    _ => continue,
                };
                let arguments: Vec<String> = tree
                    .node(id)
                    .children
                    .iter()
                    .map(|&child| leaf_text(tree, source, child).trim().to_string())
                    .collect();
                match name.as_str() {
                    ".type" | ".size" | ".globl" | ".global" | ".local" | ".weak" | ".hidden"
                    | ".protected" => {}
                    ".comm" | ".lcomm" => {
                        finish(&mut current, &mut objects);
                        if let [symbol, size, ..] = arguments.as_slice()
                            && let Some(size) = integer(size)
                            && let Ok(size) = usize::try_from(size)
                        {
                            objects.entry(symbol.clone()).or_insert(DataObject {
                                bytes: vec![0; size],
                                unit: 1,
                                padded: false,
                            });
                        }
                    }
                    ".p2align" | ".align" | ".balign" | ".p2alignw" | ".p2alignl" => {
                        // Alignment before the first byte places the object; after
                        // it, the next one, unless more of this object follows.
                        if let Some((_, Some(object))) = &mut current
                            && !object.bytes.is_empty()
                        {
                            object.padded = true;
                        }
                    }
                    _ => match current.as_mut() {
                        Some((_, Some(object))) if object.padded && is_data(&name) => {
                            // Padding inside the object, which this reader does not model.
                            current.as_mut().unwrap().1 = None;
                        }
                        Some((_, Some(object))) => {
                            if !append(object, &name, &arguments, isa, order) {
                                if is_data(&name) {
                                    current.as_mut().unwrap().1 = None;
                                } else {
                                    finish(&mut current, &mut objects);
                                }
                            }
                        }
                        Some((_, None)) if !is_data(&name) => current = None,
                        _ => {}
                    },
                }
            }
            _ => {}
        }
    }
    finish(&mut current, &mut objects);
    objects
}

fn is_data(name: &str) -> bool {
    width(name, InstructionSet::X86_64).is_some()
        || matches!(
            name,
            ".zero" | ".space" | ".skip" | ".ascii" | ".asciz" | ".string" | ".fill"
        )
        || name.starts_with(".float")
        || name.starts_with(".double")
        || name.starts_with(".single")
        || name.ends_with("leb128")
        || name == ".octa"
        || name == ".incbin"
}

/// The bytes one value directive writes.
fn width(name: &str, isa: InstructionSet) -> Option<u16> {
    Some(match name {
        ".byte" => 1,
        ".2byte" | ".short" | ".hword" | ".half" | ".value" => 2,
        // x86 assemblers keep the 16-bit machine's word.
        ".word" if isa == InstructionSet::X86 || isa == InstructionSet::X86_64 => 2,
        ".word" | ".4byte" | ".long" | ".int" => 4,
        ".8byte" | ".quad" | ".dword" | ".xword" => 8,
        _ => return None,
    })
}

/// Adds what a data directive writes; false when it writes something this reader
/// cannot state as bytes, or is not data.
fn append(
    object: &mut DataObject,
    name: &str,
    arguments: &[String],
    isa: InstructionSet,
    order: ByteOrder,
) -> bool {
    let unit = |object: &mut DataObject, unit: u16| {
        object.unit = if object.unit == 0 || object.unit == unit {
            unit
        } else {
            1
        };
    };
    if let Some(bytes) = width(name, isa) {
        for argument in arguments {
            let Some(value) = integer(argument) else {
                return false;
            };
            let bits = u32::from(bytes) * 8;
            let fits = if bits >= 128 {
                true
            } else {
                value >= -(1i128 << (bits - 1)) && value < (1i128 << bits)
            };
            if !fits {
                return false;
            }
            let le = (value as u128).to_le_bytes();
            let mut written = le[..usize::from(bytes)].to_vec();
            if order == ByteOrder::Big {
                written.reverse();
            }
            object.bytes.extend(written);
        }
        unit(object, bytes);
        return true;
    }
    match name {
        ".zero" | ".space" | ".skip" => {
            let (Some(count), fill) = (
                arguments.first().and_then(|a| integer(a)),
                arguments.get(1).map(|f| integer(f)),
            ) else {
                return false;
            };
            let fill = match fill {
                None => 0,
                Some(Some(value)) if (0..256).contains(&value) => value as u8,
                Some(_) => return false,
            };
            let Ok(count) = usize::try_from(count) else {
                return false;
            };
            object.bytes.extend(std::iter::repeat_n(fill, count));
            unit(object, 1);
            true
        }
        ".ascii" | ".asciz" | ".string" => {
            for argument in arguments {
                let Some(mut bytes) = string(argument) else {
                    return false;
                };
                if name != ".ascii" {
                    bytes.push(0);
                }
                object.bytes.extend(bytes);
            }
            unit(object, 1);
            true
        }
        _ => false,
    }
}

/// An integer in GNU assembler notation: decimal, `0x` hex, `0b` binary, `0`
/// octal, a character `'a'`, any of them negated.
pub(crate) fn integer(text: &str) -> Option<i128> {
    let text = text.trim();
    if let Some(rest) = text.strip_prefix('-') {
        return integer(rest).map(|v| -v);
    }
    if let Some(rest) = text.strip_prefix('\'') {
        let rest = rest.strip_suffix('\'').unwrap_or(rest);
        let mut chars = rest.chars();
        let c = chars.next()?;
        return (chars.next().is_none() && c.is_ascii()).then_some(c as i128);
    }
    let (digits, radix) =
        if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
            (hex, 16)
        } else if let Some(binary) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
            (binary, 2)
        } else if text.len() > 1 && text.starts_with('0') {
            (&text[1..], 8)
        } else {
            (text, 10)
        };
    i128::from_str_radix(digits, radix).ok()
}

/// The bytes of a GNU assembler string literal.
fn string(text: &str) -> Option<Vec<u8>> {
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let bytes = inner.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        if b != b'\\' {
            out.push(b);
            continue;
        }
        let e = *bytes.get(i)?;
        i += 1;
        out.push(match e {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'b' => 8,
            b'f' => 12,
            b'v' => 11,
            b'\\' => b'\\',
            b'"' => b'"',
            b'\'' => b'\'',
            b'0'..=b'7' => {
                let mut value = u32::from(e - b'0');
                for _ in 0..2 {
                    match bytes.get(i) {
                        Some(d @ b'0'..=b'7') => {
                            value = value * 8 + u32::from(d - b'0');
                            i += 1;
                        }
                        _ => break,
                    }
                }
                u8::try_from(value).ok()?
            }
            b'x' | b'X' => {
                let start = i;
                while bytes.get(i).is_some_and(u8::is_ascii_hexdigit) {
                    i += 1;
                }
                let digits = std::str::from_utf8(&bytes[start..i]).ok()?;
                // GNU keeps the low byte of a longer escape.
                (u32::from_str_radix(digits, 16).ok()? & 0xff) as u8
            }
            _ => return None,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals() {
        assert_eq!(integer("0x1f"), Some(31));
        assert_eq!(integer("-8"), Some(-8));
        assert_eq!(integer("017"), Some(15));
        assert_eq!(integer("'a'"), Some(97));
        assert_eq!(integer("sym"), None);
        assert_eq!(
            string(r#""\001\002\377a\n""#),
            Some(vec![1, 2, 255, b'a', b'\n'])
        );
        assert_eq!(string(r#""\x41""#), Some(vec![0x41]));
    }
}

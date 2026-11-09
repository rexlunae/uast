//! Decoded machine code agrees with the assembler that produced it.
//!
//! Each fixture in `tests/fixtures/*.enc` is LLVM's own encoding of the
//! `uast-asm` clang fixtures (`llvm-mc -show-encoding`), one instruction per
//! line as `hex bytes<TAB>text`. The bytes go through Capstone and the text
//! through the assembly reader, and the two trees must hold the same
//! instructions with the same mnemonics and the same registers. A round trip
//! through one tool would agree with itself; two independent tools agreeing on
//! each instruction is the check.

use std::collections::BTreeSet;

use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, AttributeValue, InstructionSet, MachineNode, NodeId, Tree};
use uast_machine::MachineReader;

struct Fixture {
    bytes: Vec<u8>,
    lengths: Vec<usize>,
    text: String,
}

fn fixture(name: &str, gaps: &[&str]) -> Fixture {
    let path = format!("{}/tests/fixtures/{name}.enc", env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(&path).expect("fixture");
    let mut fixture = Fixture {
        bytes: Vec::new(),
        lengths: Vec::new(),
        text: String::new(),
    };
    for line in source.lines() {
        let (hex, text) = line.split_once('\t').expect("hex<TAB>text");
        if gaps.contains(&hex) {
            continue;
        }
        let before = fixture.bytes.len();
        fixture.bytes.extend(
            hex.split(' ')
                .map(|byte| u8::from_str_radix(byte, 16).expect("hex byte")),
        );
        fixture.lengths.push(fixture.bytes.len() - before);
        fixture.text.push_str(text);
        fixture.text.push('\n');
    }
    assert!(!fixture.lengths.is_empty(), "{name} has instructions");
    fixture
}

/// What one instruction says, independent of how either tool spells it.
#[derive(Debug, PartialEq, Eq)]
struct Gist {
    mnemonic: String,
    registers: BTreeSet<String>,
}

fn text_of(tree: &Tree, source: Option<&str>, id: NodeId) -> String {
    let node = tree.node(id);
    if let Some((_, AttributeValue::Text(text))) =
        node.attributes.iter().find(|(key, _)| key == "text")
    {
        return text.clone();
    }
    let source = source.expect("a spanned node in a text tree");
    source[node.span.start as usize..node.span.end as usize].to_string()
}

fn instructions(tree: &Tree) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == MachineNode::Instruction.node_type())
        .collect()
}

fn gist(tree: &Tree, source: Option<&str>, instruction: NodeId) -> Gist {
    let mut mnemonic = String::new();
    let mut registers = BTreeSet::new();
    for id in tree.subtree_ids(instruction) {
        let kind = MachineNode::from_type(tree.node(id).node_type);
        match kind {
            Some(MachineNode::Mnemonic) if mnemonic.is_empty() => {
                mnemonic = text_of(tree, source, id).to_ascii_lowercase();
            }
            Some(MachineNode::Register) => {
                // The reader names each register canonically; a range names its ends.
                // A size or arrangement suffix (m68k `d3.l`) is a spelling of the
                // operand, not a different register.
                for (key, value) in &tree.node(id).attributes {
                    if let ("name" | "through", AttributeValue::Text(name)) = (key.as_str(), value)
                    {
                        let base = name.split('.').next().unwrap_or(name);
                        registers.insert(base.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    Gist {
        mnemonic,
        registers,
    }
}

/// One target's fixture and what is known to differ between the two tools.
struct Case {
    name: &'static str,
    isa: &'static str,
    syntax: AssemblySyntax,
    /// (decoded, written) mnemonics that name one instruction: an alias one tool
    /// prints and the other does not.
    aliases: &'static [(&'static str, &'static str)],
    /// Encodings the decoder does not read yet, as written in the fixture. Each must
    /// still come back as data, so the list shrinks when the decoder learns one.
    gaps: &'static [&'static str],
}

const CASES: &[Case] = &[
    Case {
        name: "x86-64",
        isa: "x86-64",
        syntax: AssemblySyntax::Intel,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "aarch64",
        isa: "aarch64",
        syntax: AssemblySyntax::Gnu,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "arm",
        isa: "arm",
        syntax: AssemblySyntax::Gnu,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "thumb",
        isa: "thumb",
        syntax: AssemblySyntax::Gnu,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "riscv64",
        isa: "riscv64",
        syntax: AssemblySyntax::Gnu,
        // `ret` is `jr ra`, which Capstone prints as itself.
        aliases: &[("jr", "ret")],
        gaps: &[],
    },
    Case {
        name: "mips",
        isa: "mips",
        syntax: AssemblySyntax::Gnu,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "powerpc64",
        isa: "powerpc64",
        syntax: AssemblySyntax::Gnu,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "s390x",
        isa: "s390x",
        syntax: AssemblySyntax::Gnu,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "sparcv9",
        isa: "sparcv9",
        syntax: AssemblySyntax::Gnu,
        aliases: &[],
        // `rd %pc, %o7`: Capstone 5 reads `rd` only from %y and the ancillary
        // state registers.
        gaps: &["9f 41 40 00"],
    },
    Case {
        name: "m68k",
        isa: "m68k",
        syntax: AssemblySyntax::Gnu,
        // `movea` is `move` to an address register; LLVM prints the general name.
        aliases: &[("movea", "move")],
        gaps: &[],
    },
];

fn bytes(hex: &str) -> Vec<u8> {
    hex.split(' ')
        .map(|byte| u8::from_str_radix(byte, 16).expect("hex byte"))
        .collect()
}

/// Every problem with one case, as lines for the failure message.
fn check(case: &Case) -> Vec<String> {
    let name = case.name;
    let isa: InstructionSet = case.isa.parse().expect("a registered ISA");
    let reader = MachineReader::new(isa);
    let mut problems = Vec::new();

    for gap in case.gaps {
        let tree = reader.read(&bytes(gap)).expect("decodes");
        if !instructions(&tree).is_empty() {
            problems.push(format!("{name}: {gap} now decodes; drop it from the gaps"));
        }
    }

    let fixture = fixture(name, case.gaps);
    let decoded = reader.read(&fixture.bytes).expect("decodes");
    let written = AssemblyReader::new(isa, case.syntax)
        .read(&fixture.text)
        .expect("reads");
    for id in decoded.pre_order_ids() {
        if decoded.node(id).node_type == MachineNode::Data.node_type() {
            let span = decoded.node(id).span;
            let run = &fixture.bytes[span.start as usize..span.end as usize];
            problems.push(format!("{name}: {run:02x?} did not decode"));
        }
    }
    let decoded_ids = instructions(&decoded);
    let written_ids = instructions(&written);
    if decoded_ids.len() != fixture.lengths.len() || written_ids.len() != fixture.lengths.len() {
        problems.push(format!(
            "{name}: {} decoded and {} written instructions for {} encodings",
            decoded_ids.len(),
            written_ids.len(),
            fixture.lengths.len()
        ));
        return problems;
    }

    for ((&d, &w), &length) in decoded_ids.iter().zip(&written_ids).zip(&fixture.lengths) {
        let span = decoded.node(d).span;
        if (span.end - span.start) as usize != length {
            problems.push(format!(
                "{name}: an instruction of {length} bytes spans {span:?}"
            ));
        }
        let mut decoded_gist = gist(&decoded, None, d);
        let written_gist = gist(&written, Some(&fixture.text), w);
        if let Some(&(_, written)) = case
            .aliases
            .iter()
            .find(|(from, to)| *from == decoded_gist.mnemonic && *to == written_gist.mnemonic)
        {
            // An alias may also leave implied operands unwritten (`ret` is `jr ra`).
            decoded_gist.mnemonic = written.to_string();
            decoded_gist
                .registers
                .retain(|r| written_gist.registers.contains(r));
        }
        if decoded_gist != written_gist {
            problems.push(format!(
                "{name}: decoded {decoded_gist:?} but LLVM wrote {written_gist:?}"
            ));
        }
    }
    problems
}

#[test]
fn decoded_machine_code_agrees_with_the_assembler() {
    let problems: Vec<String> = CASES.iter().flat_map(check).collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

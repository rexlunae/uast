//! Decoded machine code agrees with the assembler that produced it.
//!
//! Each fixture in `tests/fixtures/*.enc` is LLVM's own encoding of the
//! `uast-asm` clang fixtures (`llvm-mc -show-encoding`), one instruction per
//! line as `hex bytes<TAB>text`. The bytes go through Capstone and the text
//! through the assembly reader, and the two trees must hold the same
//! instructions with the same mnemonics and the same registers. A round trip
//! through one tool would agree with itself; two independent tools agreeing on
//! each instruction is the check. Registers are compared in operand order, so
//! swapped operands do not pass.

mod case;
mod fixture;
mod gist;

use case::Case;
use fixture::{Fixture, bytes};
use gist::Gist;
use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, InstructionSet, MachineNode, NodeId, Tree};
use uast_machine::MachineReader;

fn instructions(tree: &Tree) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == MachineNode::Instruction.node_type())
        .collect()
}

const CASES: &[Case] = &[
    Case {
        name: "x86-64",
        isa: "x86-64",
        syntax: AssemblySyntax::Intel,
        two_address: false,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "aarch64",
        isa: "aarch64",
        syntax: AssemblySyntax::Gnu,
        two_address: false,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "arm",
        isa: "arm",
        syntax: AssemblySyntax::Gnu,
        two_address: false,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "thumb",
        isa: "thumb",
        syntax: AssemblySyntax::Gnu,
        two_address: false,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "riscv64",
        isa: "riscv64",
        syntax: AssemblySyntax::Gnu,
        two_address: true,
        // `ret` is `jr ra`, which Capstone prints as itself.
        aliases: &[("jr", "ret")],
        gaps: &[],
    },
    Case {
        name: "mips",
        isa: "mips",
        syntax: AssemblySyntax::Gnu,
        two_address: false,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "powerpc64",
        isa: "powerpc64",
        syntax: AssemblySyntax::Gnu,
        two_address: false,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "s390x",
        isa: "s390x",
        syntax: AssemblySyntax::Gnu,
        two_address: false,
        aliases: &[],
        gaps: &[],
    },
    Case {
        name: "sparcv9",
        isa: "sparcv9",
        syntax: AssemblySyntax::Gnu,
        two_address: false,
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
        two_address: false,
        aliases: &[("movea", "move")],
        gaps: &[],
    },
];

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

    let fixture = Fixture::read(name, case.gaps);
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
        let mut decoded_gist = Gist::of(&decoded, None, d);
        let written_gist = Gist::of(&written, Some(&fixture.text), w);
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
        if case.two_address
            && decoded_gist.registers.len() + 1 == written_gist.registers.len()
            && let Some(destination) = decoded_gist.registers.first().cloned()
        {
            decoded_gist.registers.insert(1, destination);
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

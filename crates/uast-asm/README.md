# uast-asm

Assembly language read into the `machine` dialect of the
[uast](https://github.com/rexlunae/uast) tree model. `AssemblyReader` is
given an instruction set (`uast_core::InstructionSet`) and a syntax
(`uast_core::AssemblySyntax`), and reads a source text into a lossless tree:
every statement and comment is a node spanning its text, and nothing in the
source is dropped. A statement that does not balance (an unclosed `[`)
becomes an `Error` node and the read goes on.

The tree uses the node vocabulary that
[uast-machine](https://crates.io/crates/uast-machine) builds from decoded
bytes, so a program's assembly and its disassembly can be compared node for
node; uast-machine reads every decoder's printed text through this crate.

## What it reads

- Syntaxes: GNU `as` syntax for any instruction set (AT&T for x86); Intel,
  NASM and MASM for x86, with `.intel_syntax` and `.att_syntax` switching the
  statements after them; the WebAssembly text format's instructions (`wat`:
  `key=value` immediates, `(; ... ;)` comments); SPIR-V assembly as
  `spirv-dis` prints it (`spirv`: result ids marked `result`, enumerants as
  modifiers); Direct3D shader assembly as `fxc` prints it (`fxc`).
- Tested on `clang -S` output for x86-64 (AT&T and Intel), AArch64, Arm,
  Thumb, RISC-V, MIPS, PowerPC64, s390x, SPARC V9, LoongArch, m68k, AVR,
  MSP430, PTX and AMDGPU, on an `llvm-objdump` AMDGPU listing, and on a SASS
  listing in `nvdisasm`'s format.
- Instructions: `Prefix`es, the `Mnemonic` and its dotted `Modifier`s (`b.eq`
  is `b` and `.eq`; RISC-V `c.addi` is the prefix `c` and `addi`), and one
  `Operand` per operand.
- Operands: `Register`s, recognised against the instruction set's register
  file (`RegisterFile`) and named by their architectural name (Arm `ip` is
  `r12`, MIPS `$2` is `v0`, RISC-V `x10` is `a0`); `Immediate`s, with their
  `value` when it is an integer, constant expressions evaluated by each
  assembler's operator precedence (`Precedence`); `Memory` references,
  bracketed or `disp(base, index, scale)`, each term carrying its role
  (`base`, `index`, `scale`, `shift`, `displacement`); `Address`es (symbols
  and expressions); and `Modifier`s (`qword ptr`, `lsl`, AVX-512 `{z}`).
- Sections: `.section` and its shorthands, NASM `section`, MASM `SEGMENT` to
  `ENDS`, and PTX `.entry` and `.func` bodies.
- PTX: guards (`@%p1`, `@!%p1`) as `Predicate`s, every `%name` a register,
  type and state-space words as modifiers, declarations spanning lines.
- SASS (`nvdisasm` text): guards, `R`/`P`/`UR`/`UP`/`B` registers, `RZ`, `PT`
  and `SR_` special registers, negated and absolute operands, constant-bank
  memory (`c[0x0][0x160]`), and each instruction's `address` and `encoding`
  from the listing's comments.
- AMDGPU: `;` and `//` comments, the `.amdgpu_metadata` YAML kept whole as one
  `Data { format: yaml }`, dual-issue `a :: b` as one instruction, and
  `llvm-objdump` listings with their labels, addresses and encodings.
- What the decoders in uast-machine print for IA-64 (qualifying predicates,
  `=` dividing results from sources), VAX, Z80 and the 8051.
- Byte order, stated on the `Program` only where it changes meaning (a
  bi-endian instruction set such as MIPS), as spec 0001 §4.4 requires.

## Usage

```toml
[dependencies]
uast-asm = "0.1"
uast-core = "0.1"
```

```rust
use uast_asm::AssemblyReader;
use uast_core::{AssemblySyntax, AttributeValue, InstructionSet, MachineNode};

let source = "sum:\n  leaq -5(%rcx), %rax  # five less\n  ret\n";
let reader = AssemblyReader::new(InstructionSet::X86_64, AssemblySyntax::Gnu);
let tree = reader.read(source)?;
let kind = |id| MachineNode::from_type(tree.node(id).node_type);

let program = tree.body().unwrap();
let statements: Vec<_> = tree.node(program).children.iter()
    .map(|&id| kind(id).unwrap())
    .collect();
use MachineNode::{Comment, Instruction, Label, Register};
assert_eq!(statements, [Label, Instruction, Comment, Instruction]);

// Registers are typed and named without their sigil.
let registers: Vec<_> = tree.pre_order_ids().into_iter()
    .filter(|&id| kind(id) == Some(Register))
    .filter_map(|id| tree.node(id).attribute("name")?.as_text())
    .collect();
assert_eq!(registers, ["rcx", "rax"]);
# Ok::<(), uast_asm::AsmError>(())
```

`RegisterFile` answers the register questions on its own:

```rust
use uast_asm::RegisterFile;
use uast_core::InstructionSet;

let arm = RegisterFile::of(InstructionSet::ARM);
assert!(arm.contains("ip"));
assert_eq!(arm.canonical("ip"), "r12");
assert!(!RegisterFile::of(InstructionSet::X86_64).contains("r0"));
```

## Tree shape

```text
Root { language: code:machine }
└─ Program { isa, syntax, byte_order? }
   ├─ Comment | Label | Directive | Instruction | Error ...  (before any section)
   └─ Section { name }
      └─ Directive (the switch), then the statements it governs
```

## Limits

- Mnemonics are not validated: what an instruction set accepts is the
  machine-code reader's question.
- Hexagon and eBPF compilers print an algebraic syntax (`r0 = add(r1, r2)`,
  `{ ... }` packets), which is read losslessly but not yet into instruction
  structure.
- PowerPC's GNU syntax writes registers as bare numbers (`addi 3, 3, 1`),
  which text alone cannot tell from immediates; they read as immediates
  unless the source uses `-mregnames` spellings (`r3`).
- An instruction set with no register table here is read with `r0` to `r63`
  as its registers.
- Folded WebAssembly instructions are read as directives, not unfolded.

`AsmError` is returned only when the tree itself cannot be built; malformed
statements are `Error` nodes in the tree instead.

## Through `uast-grammar`

The `asm` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default, re-exports `AssemblyReader`, `AsmError`, `Lexicon` and
`RegisterFile` at the crate root (`uast_grammar::AssemblyReader`).
`Precedence` and `Quoting` are not re-exported; the core types
(`InstructionSet`, `AssemblySyntax`, `MachineNode`, `ByteOrder`) are, from
uast-core.

## License

MIT. See [LICENSE](LICENSE).

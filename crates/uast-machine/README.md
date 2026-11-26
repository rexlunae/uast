# uast-machine

Machine code decoded into the `machine` dialect of the
[uast](https://github.com/rexlunae/uast) tree model: the node vocabulary
[uast-asm](https://crates.io/crates/uast-asm) builds from assembly text, so a
program's binary and its source can be compared node for node.

An `Instruction` spans its encoding bytes and carries its `address`. Its parts
(mnemonic, operands, registers) are the text the decoder printed, read by
uast-asm and kept as `text` attributes, because an operand's bits are rarely a
byte range of their own. Bytes that do not decode are kept as `Data` runs,
never dropped, and the read resumes where the next instruction may start.
Byte order is stated on the `Program` only where it changes meaning (spec 0001
§4.4).

## What it reads

- `MachineReader`: a run of raw machine code for an `InstructionSet`, loaded
  at an address (`at`), in either byte order of a bi-endian set
  (`with_byte_order`).
  - Through Capstone (the `capstone` crate, which builds its bundled C
    library): x86 in 16, 32 and 64-bit modes, Arm and Thumb, AArch64, MIPS and
    MIPS64, PowerPC and PowerPC64, SPARC and SPARC V9, z/Architecture, RISC-V
    (32 and 64-bit, with compressed instructions), SuperH, m68k, the 6800
    family (6809, 68HC05, 68HC08, 68HC11, CPU12), the 6502 and 65C816,
    TMS320C6000, XCore, TriCore, eBPF and the EVM (`CapstoneTarget`).
  - Through decoder crates (`CrateTarget`): AVR, MSP430, SM83, PIC18, M16C, RX,
    Hexagon (a packet at a time) and IA-64 (a bundle of up to three
    instructions, each with its `slot`, `unit` and `stop`) with the yaxpeax
    decoders; VAX with `vax-disassembler`; Z80 with `ez80`; the 8051 with
    `i8051`.
  - On a `Processor` (`on`): the program states it, and an instruction that
    needs a feature the processor lacks is `Data { address, needs }` (x86-64
    and AArch64; only features the uast-core registry records are refused).
- `WasmReader`: WebAssembly binary modules through `wasmparser`. Sections are
  named as the text format names them; each function is a `Label`, a `local`
  directive and one `Instruction` per operator, its parts the text
  `wasmprinter` writes, read in the `wat` syntax; data segments are `Data`. A
  64-bit memory or table makes the module `wasm64`. Components are not read.
- `SpirvReader`: SPIR-V modules in either byte order through `rspirv`. The
  header gives `version` and `bound`; each instruction's parts are its
  `spirv-dis --raw-id` text, read in the `spirv` syntax.
- `DxbcReader`: Direct3D shader containers. A `Section` per chunk by FourCC;
  Shader Model 4 and 5 bytecode (`SHDR`, `SHEX`) decoded by the `dxbc` crate
  and read in the `fxc` syntax; DXIL (`DXIL`, `ILDB`) read as LLVM bitcode;
  other chunks kept as `Data`.
- `MetallibReader`: Metal libraries: the header, the function list, metadata
  and the bitcode region, each module labelled with its functions.
- `BitcodeReader`: LLVM bitcode, bare or wrapped, through a bitstream reader
  of its own (abbreviations, `BLOCKINFO`, arrays, char6, blobs). Blocks are
  `Section`s and records `Directive`s named as `llvm-bcanalyzer` (LLVM 18)
  names them, `INST_*` records `Instruction`s; each record states its
  `bit_offset` and `bit_length`.
- `SassReader`: NVIDIA SASS in a cubin, located rather than decoded (no
  decoder is published): one `Instruction` per word of the generation's
  width, Fermi to Volta and later, with its `encoding` as `nvdisasm` prints
  it, and Kepler's and Maxwell/Pascal's scheduling words as
  `Data { control }`.
- `AmdgpuReader`: AMDGPU GFX9 (Vega, CDNA) and GFX11 (RDNA 3) machine code,
  by tables generated from LLVM 18's disassembler: each `Instruction` has its
  `encoding`, encoding `family` and LLVM's mnemonic (both for a VOPD
  dual-issue pair). Operands are not decoded.

Each reader also has `program_into`, which builds its `Program` inside a
larger tree; [uast-object](https://crates.io/crates/uast-object) uses it for
the code sections of executables.

## Usage

```toml
[dependencies]
uast-machine = "0.1"
uast-core = "0.1"
```

```rust
use uast_core::{AttributeValue, InstructionSet, MachineNode};
use uast_machine::MachineReader;

// mov eax, 1; nop; ret
let bytes = [0xb8, 0x01, 0x00, 0x00, 0x00, 0x90, 0xc3];
let tree = MachineReader::new(InstructionSet::X86_64).at(0x1000).read(&bytes)?;
let of = |kind: MachineNode| -> Vec<_> {
    tree.pre_order_ids().into_iter()
        .filter(|&id| tree.node(id).node_type == kind.node_type())
        .collect()
};

let mnemonics: Vec<_> = of(MachineNode::Mnemonic).into_iter()
    .filter_map(|id| tree.node(id).attribute("name")?.as_text())
    .collect();
assert_eq!(mnemonics, ["mov", "nop", "ret"]);

// Each instruction spans its encoding and carries its address.
let ret = *of(MachineNode::Instruction).last().unwrap();
assert_eq!((tree.node(ret).span.start, tree.node(ret).span.end), (6, 7));
let address = tree.node(ret).attribute("address");
assert_eq!(address, Some(&AttributeValue::Integer(0x1006)));
# Ok::<(), uast_machine::MachineCodeError>(())
```

A WebAssembly module reads into the same nodes:

```rust
use uast_core::MachineNode;
use uast_machine::WasmReader;

// (module (func (result i32) i32.const 42))
let module = [
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // magic, version
    0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7f, // type section
    0x03, 0x02, 0x01, 0x00, // function section
    0x0a, 0x06, 0x01, 0x04, 0x00, 0x41, 0x2a, 0x0b, // code section
];
let tree = WasmReader::new().read(&module)?;
let mnemonics: Vec<_> = tree.pre_order_ids().into_iter()
    .filter(|&id| tree.node(id).node_type == MachineNode::Mnemonic.node_type())
    .filter_map(|id| tree.node(id).attribute("name")?.as_text())
    .collect();
assert_eq!(mnemonics, ["i32.const", "end"]);
# Ok::<(), uast_machine::MachineCodeError>(())
```

## Tree shape

```text
Root { language: code:machine }
└─ Program { isa, syntax, byte_order?, processor? }
   └─ Label | Instruction { address } | Data { address, needs? } ...
```

## Errors

Bytes that do not decode are not an error. `MachineCodeError` is an
instruction set no decoder here reads in the requested byte order, a
processor that does not execute the reader's instruction set, a decoder that
would not start, or a tree the builder refused. A module or container whose
structure does not parse (WebAssembly, SPIR-V, DXBC, bitcode, metallib) is an
error, since there is no next boundary to resume at.

## Through `uast-grammar`

The `machine` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default (it turns on `asm`), re-exports `MachineReader`,
`CapstoneTarget` and `MachineCodeError` at the crate root
(`uast_grammar::MachineReader`). The other readers (`WasmReader`,
`SpirvReader`, `DxbcReader`, `MetallibReader`, `BitcodeReader`, `SassReader`,
`AmdgpuReader`) and `CrateTarget` are not re-exported; depend on this crate
for them.

## License

MIT. See [LICENSE](LICENSE).

# Instruction sets: gaps and a plan to close them

*2026-11-09. Audit of how the UAST represents machine code and assembly, against
the CPU and GPU instruction sets in use today, and a plan to make both forms
readable for all of them.*

The ask is that the UAST handle every common CPU and GPU instruction set, for
every known processor and GPU, and that it understand **both** forms of a
program: the binary machine code a processor executes and the assembly
language a person writes. As with language coverage, "every" cannot be proven,
so this note asks a narrower question that can be: **for each instruction set,
can the UAST name it, read its assembly text into a tree, read its machine code
into the same tree, and find that code inside the files it ships in?**

## What exists today

| Question | Today |
|---|---|
| Can an instruction set be named? | No. There is no ISA type at all. `code:assembly` is one undifferentiated grammar name, with no way to say *which* assembly |
| Is there a node vocabulary for instructions? | No. Core has `Module`/`FunctionDef`/`Call`; nothing for an instruction, register, operand, label or directive |
| Can assembly text be parsed? | Only through the generic tree-sitter path, and no assembly grammar is wired in. The result would be `Group { role }` soup with no notion of a register or an addressing mode |
| Can machine code be decoded? | No. No decoder, no dependency that has one |
| Can an executable be opened? | No. `FileFormat` knows Zip, GGUF, disks and media, but not ELF, PE/COFF, Mach-O, WebAssembly, cubin, SPIR-V or DXBC, so even the *container* of machine code is unrecognised |
| Byte order | Each disk reader decodes its own fixed order. There is no `ByteOrder` type, and a bi-endian ISA (MIPS, PowerPC, ARM) has nothing to record its order in |
| GPU code | Only names: `cuda`, `glsl`, `hlsl`, `wgsl`, `opencl` are listed *source* grammars. No GPU ISA or IR is named |

So the gap is total but clean: nothing has to be undone. The spine, spans and
dialect mechanism are already fit for the job, because a binary reader can give
an instruction node the byte range of its encoding the same way the disk
readers give a partition its sectors, and an assembly reader gives the same
node a range of text.

## The instruction sets in scope

"Known processor" is too large to enumerate by hand, so the identity layer is
seeded from the registries that already enumerate them: the ELF `e_machine`
table (about 200 machines, the most complete public list), the PE/COFF
`Machine` field and the Mach-O `cputype` field. On top of that, the instruction
sets that matter in practice, and how far each can be read:

| Family | Instruction sets | Assembly text | Machine code |
|---|---|---|---|
| Desktop and server CPU | x86 (16/32/64), AArch64, ARM (A32, T32), RISC-V (RV32/64), PowerPC (32/64, both byte orders), z/Architecture, SPARC (V8, V9), MIPS (32/64, both byte orders), LoongArch, IA-64, Alpha, PA-RISC | yes | yes: Capstone covers x86, ARM, AArch64, RISC-V, MIPS, PowerPC, SPARC, SystemZ; others from pure-Rust decoders or our own tables |
| Embedded and legacy CPU | AVR, MSP430, Xtensa, ARC, Hexagon, SuperH, m68k, 6502, Z80, SM83 (Game Boy), 8051, PIC, TriCore, XCore, TMS320C64x, M680x, RX, M16C, VAX, PDP-11 | yes | Capstone (m68k, M680x, 6502, SH, TriCore, XCore, TMS320C64x), yaxpeax (AVR, MSP430, SM83, PIC, RX, M16C, Hexagon) |
| Virtual machines | eBPF, WebAssembly, EVM | yes | Capstone (BPF, EVM), wasmparser (WebAssembly) |
| NVIDIA GPU | PTX (virtual ISA), SASS by SM generation (sm_20 … sm_120) | PTX: yes. SASS: as `nvdisasm` prints it | PTX is text. SASS encodings are undocumented: instruction words are carried, located and attributed to their kernel, but not decoded into operands |
| AMD GPU | GCN, CDNA, RDNA (gfx6 … gfx12) | yes (LLVM AMDGPU syntax) | decoded from AMD's published machine-readable ISA specification |
| Portable GPU IR | SPIR-V, DXIL, DXBC, Metal AIR | SPIR-V: `spirv-dis` syntax | SPIR-V: yes (word stream, grammar from the Khronos registry). DXIL and AIR are LLVM bitcode in a container: the container and bitcode blocks are read |
| Mobile and other GPU | Intel Gen/Xe, Arm Mali (Midgard, Bifrost, Valhall), Qualcomm Adreno, Apple AGX, PowerVR, VideoCore | where a syntax is published | named; decoded where an open description exists (Mesa publishes Valhall, Bifrost and Adreno ir3 as XML), carried as words otherwise |

The honest limit is the last two rows: a vendor that has never published its
encoding (NVIDIA SASS, Apple AGX, PowerVR) can be *located* and *named* but not
decoded except by reverse engineering, and this plan does not reverse engineer.

## Gaps, most important first

### I-G1. No identity for an instruction set or a processor

Nothing can say "this is AArch64" or "this is gfx1100". A grammar name
(`code:assembly`) cannot carry it because one assembly syntax (GNU `as`) covers
dozens of instruction sets, and one instruction set (x86) has several syntaxes
(AT&T, Intel, NASM, MASM). The ISA, the syntax and the processor are three
facts.

### I-G2. No vocabulary for machine code

Without a dialect, every reader would invent its own `Group` roles and two
readers of the same program would disagree on shape. The key design point is
that assembly text and machine code must land in **one** vocabulary, so that
`decode(bytes)` and `parse(text)` of the same instruction produce the same
subtree and can be compared.

### I-G3. No reader for assembly text

Assembly is line-oriented and nearly regular across ISAs (labels, directives,
a mnemonic, comma-separated operands, a comment), but the details differ:
comment characters (`#`, `;`, `@`, `//`, `!`), register sigils (`%rax`,
`$t0`), immediates (`$5`, `#5`), memory operands (`8(%rbp)`, `[rbp+8]`,
`[x0, #8]!`), predicates (`@p0` in PTX), modifiers (`.u32`, `{sae}`).

### I-G4. No reader for machine code

Decoding needs a per-ISA decoder. Writing ours for 40 ISAs is neither sensible
nor what AGENTS.md asks; mature decoders exist.

### I-G5. No reader for the files machine code lives in

Code is almost never a bare byte string: it is a section of an ELF, PE/COFF or
Mach-O file, a function in a WebAssembly module, a kernel in a cubin inside a
fatbin, a shader in a DXBC container. Symbols give it labels, the header gives
it its ISA.

### I-G6. Byte order is not recorded

Readers hard-code their format's order, which is right for a format with one
order but leaves no way to say which order a bi-endian program is in. The
same four bytes `24 02 00 01` are `addiu v0, zero, 1` on big-endian MIPS and
an unrelated instruction on little-endian MIPS, so for those instruction sets
the order is part of the program's meaning and must be in the tree.

### I-G7. GPU code is a different shape

GPU programs carry facts CPU code does not: kernels and their launch metadata,
register and shared-memory budgets, predication, SIMT scheduling words
(control codes) interleaved with instructions, and SSA IRs (SPIR-V, DXIL) that
are graphs of ids rather than instruction streams over registers.

### I-G8. Nothing understands what machine code does

Reading a program's instructions is not understanding it. To translate machine
code or assembly into another language, `uast-semantic` has to know what each
instruction does to registers, flags and memory, where control goes, which
instructions form a function, and which branches are really loops and
conditionals. Today `uast-semantic` is a small structured IR (functions,
`If`, `While`, unbounded integers) that only source-language frontends feed;
it has no fixed-width integers, no memory and no notion of a jump.

## Design

### M1. Identity, byte order and vocabulary (closes I-G1, I-G2, I-G6)

- **`ByteOrder`** (`Little | Big`) in `uast-core`, shared with the protocol
  work, with checked readers, writers and an in-place `convert` that swaps a
  buffer between orders unit by unit.
- **Byte order in the grammar** (spec 0001 §4.4): a `byte_order` attribute
  (`little` | `big`), inherited like `language`, and stated **only where it
  changes meaning**. x86 code never carries it, because x86 has one order; a
  MIPS, PowerPC or Arm program always does, because the same bytes are a
  different program in the other order.
  `InstructionSet::stated_byte_order` makes that decision for a reader, and
  `Tree::byte_order_of` reads a node's effective order back.
- **`InstructionSet`**: a registered, closed set like `GrammarName`, held as a
  table row rather than an enum variant so adding one is a data change. Each
  row knows its name (`x86-64`, `aarch64`, `riscv64`, `ptx`, `amdgcn`,
  `spirv`…), its kind (CPU, GPU, virtual), its address width, its byte order
  (or that it is bi-endian), whether its encoding is fixed or variable width,
  and the ELF, PE/COFF and Mach-O codes that name it in a file header, so a
  container reader turns `e_machine = 183` into `aarch64` by lookup.
- **The `machine` dialect** (`MachineNode`), one vocabulary for both forms:
  `Program`, `Section`, `Label`, `Instruction`, `Prefix`, `Mnemonic`,
  `Operand`, `Register`, `Immediate`, `Memory`, `Address` (a code or data
  target), `Modifier`, `Predicate`, `Directive`, `Data` (bytes that are not
  instructions), `Comment`. The ISA is an attribute of `Program`/`Section`;
  an instruction's address is an attribute; in a binary tree the
  `Instruction` spans its encoding bytes, so its span is its encoding length,
  and in a text tree it spans its line.

### M2. Assembly reader (closes I-G3): new crate `uast-asm`

An `AssemblySyntax` type in `uast-core` (`gnu`, `intel`, `nasm`, `masm` to
start; `ptx` and `spirv` arrive with M7 and M6), stated as the `syntax`
attribute of a `Program`, so a tree says which spelling its text is in. Then
a hand-written lossless line reader, parameterised by `AssemblySyntax` and
`InstructionSet` (comment characters, register spelling, immediate and memory
forms), that emits the `machine` vocabulary with exact spans. Registers are
recognised against per-ISA register tables, so `%rax` is a `Register` and
`foo` is an `Address`. Unknown lines become `Error` nodes without stopping the
read, as the other readers do.

*Status: `uast-asm` reads GNU syntax for any instruction set and Intel, NASM
and MASM for x86, tested on `clang -S` output for x86-64 (AT&T and Intel),
AArch64, Arm, Thumb, RISC-V, MIPS, PowerPC64, s390x, SPARC V9, LoongArch,
m68k, AVR and MSP430. Hexagon and eBPF print an algebraic syntax
(`r0 = add(r1, r2)`, `{ … }` packets) that is read losslessly but not yet into
instruction structure; each gets a statement grammar of its own with its
decoder (M5). PowerPC's GNU syntax writes registers as bare numbers
(`addi 3, 3, 1`), which text alone cannot tell from immediates; they read as
immediates unless the source uses `-mregnames` spellings (`r3`).*

### M3. Machine-code reader (closes I-G4): new crate `uast-machine`

Decodes a byte range for an `InstructionSet` into the `machine` vocabulary.
The backend is **Capstone** (via the `capstone` crate, which builds its own C
library and needs no system package) for the 17 architectures it decodes,
**yaxpeax** pure-Rust decoders for the embedded ISAs Capstone lacks, and our
own tables only where neither exists. Each decoded instruction keeps its bytes'
span (whose width is its length), address and decoder text, and its operand subtree is built by
M2's operand reader from that text, so both readers share one operand grammar.

**Agreement check.** A decode, print and re-parse round trip through one tool
would agree with itself, so the check uses two independent tools instead. The
fixtures are LLVM's own encodings of M2's clang fixtures (`llvm-mc
-show-encoding`): Capstone decodes the bytes, M2 reads LLVM's text, and every
instruction must have the same length, the same mnemonic and the same
registers. Registers are compared by canonical name (`RegisterFile::canonical`:
Arm `ip` is `r12`, MIPS `$2` is `v0`, RISC-V `x1` is `ra`), because the two
tools spell them differently. The aliases one tool prints and the other does
not (`ret` for `jr ra`) and the encodings Capstone cannot decode yet are listed
per target in the test, and a listed gap that starts decoding fails the test so
the list only shrinks.

Writing this check found three real bugs, all fixed in M3: Thumb instructions
inside an `it` block lost their condition because the decoder was restarted per
instruction; RISC-V compressed mnemonics (`c.addi`) split at the dot into a
mnemonic `c`; and register aliases made identical instructions look different.

### M4. Executable and object containers (closes I-G5): new crate `uast-object`

ELF, PE/COFF, Mach-O (including universal binaries), XCOFF and `ar` static
libraries through the `object` crate (the gimli project, used by the Rust
toolchain). They share one dialect, `object` (registry id 31: `Image`,
`Header`, `Segment`, `Section`, `Symbol`, `Relocation`, `Archive`, `Member`),
and the format is the `language` (`code:elf`, `code:pe`, `code:coff`,
`code:mach-o`, `code:xcoff`, `code:ar`), as the wire dialect serves every
protocol. The header's machine number resolves to an `InstructionSet` through
the registry, and each code section opens a nested `machine` `Program`
decoded by M3, labelled with the symbol table; Arm mapping symbols split a
section into Arm, Thumb and data runs. Archives and universal binaries are an
`Archive` of `Member`s holding `Image`s. `FileFormat` learns the signatures,
in a new `Executable` family.

### M5. Embedded ISAs Capstone lacks

AVR, MSP430, SM83, PIC, RX, M16C, Hexagon through the yaxpeax decoders;
LoongArch, Xtensa and the rest of the ELF table get an assembly reader at
once (M2 is table-driven) and a decoder where a maintained crate exists.

*Status (M5a, yaxpeax decoders): `MachineReader` decodes AVR, MSP430, SM83, PIC18
(for ELF's `EM_PIC`), M16C, RX and Hexagon through the yaxpeax crates
(`CrateTarget`, then named `YaxpeaxTarget`), which come in two generations of the shared traits
(yaxpeax-arch 0.2 and 0.3, both depended on). Each instruction is decoded alone and
its printed text read by the assembly reader, as Capstone's is; bytes that do not
decode are `Data`, passed over a smallest instruction at a time, or for Hexagon to
the end of the packet its parse bits mark. Object files of these machines read their
code this way. Checks: clang-built AVR, MSP430 and Hexagon objects decode on every
boundary `llvm-objdump` finds (LLVM 18 reads too little AVR to check more; MSP430
agrees exactly), and known encodings of each set decode to their mnemonics and
lengths. Gaps: yaxpeax-hexagon 0.1 does not read `mpyi` with an immediate, and
Hexagon's algebraic text is not yet read into mnemonic and operands (as in M2).
M5b covers the rest of the embedded table.*

*Status (M5b, other decoder crates): IA-64, VAX, Z80 and 8051 decode through
`yaxpeax-ia64`, `vax-disassembler`, `ez80` and `i8051`. An IA-64 bundle becomes its
two or three instructions, each spanning the bundle's sixteen bytes at its address
and carrying its `slot`, its `unit` from the template and a `stop` where `;;`
follows; bundles are fetched little-endian in either byte order. VAX instructions
are printed in GNU syntax from the decoded operands (`$` immediates, `*` deferral,
PC-relative operands as the addresses they reach), and Z80 and 8051 branch targets
are absolute. The assembly reader learned what these decoders and GNU `as` write:
IA-64's `(p6)` qualifying predicate, `=` dividing the operands set (marked
`result`) from those read, `ar.pfs`-style and indirect (`pkr[r3]`) registers and
`//` comments; VAX registers, `$` immediates, `deferred` memory, absolute `*$addr`
and an index register after the base (`4(r1)[r2]`); Z80 parentheses as memory
(`(ix-5)`) and the shadow pair `af'`, which is no longer read as a quote; and the
8051's indirect `@r1`, `@a+dptr` and complemented bit `/0x21`. No tool here
assembles or disassembles these sets, so the checks are the crates' own test
vectors and encodings worked by hand from the manuals. LoongArch, Xtensa and the
rest have no maintained decoder crate; LLVM 18 disassembles LoongArch and Xtensa, so
tables taken from it, as M8b's are, remain the way to decode them.*

### M6. Virtual and portable ISAs: WebAssembly and SPIR-V

WebAssembly modules through `wasmparser` (sections, functions, instructions,
both binary and the instruction text of `.wat` bodies). SPIR-V binary through
the Khronos grammar shipped by the `spirv` crate, and `spirv-dis` text through
M2, into the same vocabulary with result ids as `Operand`s.

*Status (M6a, WebAssembly): `WasmReader` in `uast-machine` reads a binary module
through `wasmparser` into `Section`s named as the text format names them; in the
code section each function is a `Label` (name-section name, or `func<index>`
counting imports), a `local` `Directive` and one `Instruction` per operator spanning
its bytes, its `address` the offset in the module. Each instruction's parts are the
text `wasmprinter` writes for it, read by the assembly reader in the new `wat`
syntax, which also reads hand-written flat `.wat` bodies (`key=value` immediates,
`(; … ;)` comments, parenthesised declarations as directives), so binary and text
agree node for node. Data segments are `Data` at their memory address; a 64-bit
memory or table makes the module `wasm64`. Folded instructions are read as
directives, not unfolded. M6b covers SPIR-V.*

*Status (M6b, SPIR-V): `SpirvReader` in `uast-machine` reads a SPIR-V word stream
in either byte order (the magic number tells; big-endian modules state it) through
`rspirv`, which carries the Khronos grammar. The header becomes the program's
`version` and `bound`; each instruction is an `Instruction` over its words at its
byte offset, its parts the `spirv-dis --raw-id` text read by the assembly reader in
the new `spirv` syntax: the defined id is an `Operand` marked `result`, used ids are
`Address`es, enumerants and masks `Modifier`s, literals `Immediate`s. Float
constants print as numbers and extended instructions by name, so a module and its
disassembly read alike. An opcode the grammar does not know fails the read, since
later literal widths depend on it.*

### M7. NVIDIA: PTX, cubin, fatbin, SASS (with M8 and M9, closes I-G7)

PTX text through M2 with the PTX syntax (directives, `.entry` kernels,
predicates, typed modifiers). cubin is ELF with `EM_CUDA`, so M4 opens it;
the SM generation comes from `e_flags` and becomes a processor attribute.
fatbin is a small container of cubins and PTX, read here. SASS is located and
attributed per kernel, carried as instruction words of the generation's
width; `nvdisasm` text parses through M2.

In three parts. *Status (M7a, PTX text): the GNU reader for `ptx` follows PTX's
conventions. A guard (`@%p1`, `@!%p1`) is a `Predicate` holding its register,
`negated` when written with `!`. Every `%name` is a `Register`, since PTX declares
its virtual registers (`%r15`, `%rd7`, `%tid.x`, the range `%r<36>`), and names
keep their case. Type and state-space words (`.b32`, `.param`) are modifiers,
`0f…`/`0d…` floats are immediates, and a declaration runs over line breaks inside
its parentheses. Each `.entry` or `.func` with a body opens a `Section` named after
the function, from its declaration to the `}` closing its body; `{` and `}` are
directives of their own, and `.extern` declarations and prototypes open none.
Tested on `clang --target=nvptx64-nvidia-cuda -S` output.*

*Status (M7b, cubin, fatbin and SASS words): a cubin's image names the generation
its `e_flags` give as `processor` (`sm_70`; `sm_90a` for an architecture-specific
variant), reading the low byte before CUDA's ELF ABI version 8 and the second byte
from it, as LLVM does. Each kernel's `.text.<name>` section holds a `Program` from
`SassReader`: no SASS decoder is published, so every instruction word of the
generation's width (8 bytes before Volta, 16 from it) is an `Instruction` carrying
its `encoding` as `nvdisasm` prints it, and the scheduling control words of Kepler
(one per 64 bytes) and Maxwell/Pascal (one per 32) are `Data { control }`. A fat
binary, on its own (`code:fatbin`) or as a host's `.nv_fatbin` section, is an
`Archive { kind: fatbin }` of `Member { kind: cubin | ptx, processor, bits,
compressed?, debug? }`, holding the cubin's image or the PTX text's program;
compressed entries stay bytes. Tested on hand-built fixtures (`cuda.py`), since no
NVIDIA tool runs here. M7c parses `nvdisasm` text.*

*Status (M7c, `nvdisasm` text): the GNU reader for `sass` reads `nvdisasm` output.
A guard (`@P0`, `@!PT`) is a `Predicate`; `R`, `P`, `UR`, `UP`, `B` registers, `RZ`,
`PT` and `SR_…` special registers keep their case, and a register's dotted suffix
(`.reuse`, `.64`, `.H1_H1`) is a modifier. `-R2`, `!P0` and `|R5|` are the register
marked `negated`, `complemented` or `absolute`; `c[0x0][0x160]` is a `Memory { space:
constant }`; `` `(.L_x_0) `` is an `Address`. The `/*0040*/` comment before an
instruction gives its `address`, and the `/* 0x… */` words after it its `encoding`,
two from Volta on and one before (by the `.headerflags` generation), so the listing
and `SassReader` over the code it lists read to the same addresses and encodings.*

### M8. AMD: GCN, CDNA, RDNA

Code objects are ELF with `EM_AMDGPU` (M4), the gfx target from `e_flags`
and the note section. Assembly through M2 in LLVM's AMDGPU syntax. Machine
code decoded from tables generated out of AMD's machine-readable ISA XML.

In two parts. *Status (M8a, code objects and text): an `EM_AMDGPU` image names
the `processor` its `e_flags` give (`gfx90a`, `gfx1100`, `gfx11-generic` with its
`generic_version`) and the `xnack` and `sramecc` settings (`on`, `off`, `any`), by
code-object version as LLVM reads them; a version 2 object, which names its
processor in a note, states none. The assembly reader takes LLVM's `//` comments as
well as `;`, keeps the kernels' `.amdgpu_metadata` YAML as one `Data { format: yaml
}`, reads a dual-issue `a :: b` as one instruction with two mnemonics, and reads
`llvm-objdump` listings: its framing lines (the file format, `Disassembly of section`
opening a section, `<name>:` labels with their address) and the `// address: dwords`
comment giving each instruction its `address` and `encoding`. Fixtures are clang 18
output for gfx90a and gfx1100. M8b decodes the machine code itself, which needs
AMD's machine-readable ISA tables.*

*Status (M8b, machine code): AMD's ISA XML cannot be fetched here, so the tables come
from LLVM 18's disassembler instead. `uast-machine/tests/fixtures/amdgpu.py` names
each encoding family of GFX9 (gfx90a, Vega and CDNA) and GFX11 (gfx1100, RDNA 3) by
its word pattern and opcode fields, puts every opcode to `llvm-mc --disassemble`, and
writes `amdgpu_tables.rs`: each opcode's mnemonic, the dwords it always adds (a
literal it always carries), which sources take a literal at 255, its SDWA, DPP16 and
DPP8 forms (which LLVM names apart), and on GFX11 the length of each image
instruction's non-sequential addresses by opcode, dimension and `a16`. Lengths are
the dwords LLVM reads, found with a marker dword after each candidate length, not the
encoding it prints, which it re-encodes. `AmdgpuReader` reads a code section into
`Instruction { address, encoding, family }` nodes, each with LLVM's mnemonic (both
for a VOPD dual-issue pair) and no operands, and keeps dwords the tables do not know
as `Data`. An `EM_AMDGPU` image of either generation reads its code this way.
Checks: a corpus per generation of random instructions LLVM decoded (lengths and
mnemonics agree on all of them), the gfx1100 `llvm-objdump` listing (addresses,
encodings and mnemonics), and both compiled kernels decoding with no `Data`. Still
open: GFX6 to GFX8, GFX10 and GFX12, which need their own family patterns and a
probe run each, and operand decoding.*

### M9. Shader containers: DXBC/DXIL and Metal

DXBC's chunked container (DXBC bytecode decoded; DXIL is LLVM bitcode, read
as its bitstream blocks), and `metallib` with its AIR bitcode, through one
LLVM bitstream reader.

*Status (M9a, DXBC): `DxbcReader` reads a DXBC container into a `Program` (isa
`dxbc`, syntax `fxc`, the container's `hash`) holding a `Section` per chunk named by
its FourCC. The `SHDR`/`SHEX` program opens with a `Directive` named by its stage
and model (`ps_4_0`), then one `Instruction` per instruction token run (declarations
included), decoded by the `dxbc` crate and read by the assembly reader in the new
`AssemblySyntax::Fxc`: `_sat` and parenthesised mnemonic qualifiers, component
selections and bare keywords are modifiers, registers may be `negated` and
`absolute`, `l(…)` is an immediate. Other chunks are `Data`. Checked against three
of SDL's `fxc`-built shaders, whose listings `fxc` wrote beside the bytes: every
instruction's mnemonic, registers and operand shapes agree. The crate prints a
component selection only as wide as the destination uses (`r0.xyz` for `fxc`'s
`r0.xyzx`), so selections are compared as present, not as text. M9b reads the
`DXIL` chunk and `metallib` AIR through an LLVM bitstream reader.*

*Status (M9b, DXIL and AIR): `BitcodeReader` reads LLVM bitcode, bare or wrapped,
with its own bitstream reader (abbreviations, `BLOCKINFO`, arrays, char6 and blobs):
each block is a `Section` named as `llvm-bcanalyzer` names it, each record a
`Directive` (an `INST_*` record in a function block an `Instruction` with a
`Mnemonic`), its operands `Immediate`s and its blob `Data`. Records are not
byte-aligned, so each spans the bytes holding it with its `bit_offset` and
`bit_length`. `DxbcReader` reads a `DXIL` or `ILDB` chunk into a `Directive` named by
its model (`ps_6_0`) and the bitcode, and a container whose program is DXIL is of isa
`dxil`. `MetallibReader` reads a Metal library into its header and four regions, each
module in the bitcode region after a `Label` per function the function list places in
it. Fixtures are SDL's Direct3D 12 and Metal shaders, checked record by record against
`llvm-bcanalyzer-18 -dump`.*

### M10. Processors

A `Processor` registry beside `InstructionSet` that names the models and
generations that change what an ISA means: x86-64 levels v1–v4, ARMv8.x/v9.x
profiles, RISC-V extension strings, NVIDIA `sm_XX`, AMD `gfxNNNN`. A tree can
then say not just "x86-64" but "x86-64, znver4" and a decoder can refuse an
instruction the processor does not have.

*Status (M10a, the registry): `Processor` is a registered name like
`InstructionSet`, its `ProcessorRecord` giving its instruction set, its kind (level,
profile, model, generation), the processor it builds on and the features it adds, so
`features()`, `has()` and `includes()` follow the chain (Zen 4 includes x86-64-v4 by
features; Armv9.0 builds on Armv8.5). It registers the x86-64 levels and some Intel
and AMD models, the Armv8.x/v9.x profiles and some Cortex and Neoverse models, the
`sm_` targets (an `a` or `f` target building on its plain one), and every processor
the AMDGPU ELF flags name. RISC-V names its processors by extension strings instead:
`RiscvIsaString` reads `rv64gc_zba` and `rv64i2p1_m2p0_…` into a width and
`RiscvExtension`s. An ELF image now states its `processor` where the file says: the
x86-64 level a GNU property note needs, and the RISC-V attributes' ISA string.*

*Status (M10b, refusal): `MachineReader::on(processor)` states the processor on the
`Program` and keeps an instruction it lacks a feature of as `Data { address, needs }`
over its bytes, reading on after it. An x86-64 or AArch64 instruction's features are
Capstone's groups, named as LLVM names them, and where Capstone states none (FMA,
POPCNT, the later AVX-512 extensions; LSE, SVE, the dot products, half precision) its
mnemonic, its registers and, for AVX-512's EVEX encoding, its bytes. Only a feature some registered processor of the set has is
refused (`Processor::lacks`), so nothing is refused for what the registry does not
record; the x86 and Arm rows were checked against clang 18's predefined macros for
the features read here. The readers of executables do not pass their `processor` on,
because code dispatched at run time may use more than the file says it needs.*

### L1–L5. Lifting machine code into `uast-semantic` (closes I-G8)

Lifting reads the `machine` dialect tree, not decoder output, so it works the
same on assembly text (M2) and on decoded bytes (M3). It lives in
`uast-semantic` as a `machine` module and depends only on `uast-core`. Each
result is a typed structure that refers to tree nodes by `NodeId`, beside the
lossless tree rather than inside it, as `Analysis` is today.

- **L1. Instruction semantics.** Each instruction becomes a short list of
  register transfers: `dst := expr` over fixed-width bit-vectors, flags and
  memory, plus a control effect (fall through, jump, conditional branch, call,
  return, indirect, trap). Hand-written tables cover the common subset (moves,
  integer arithmetic and logic, shifts, compares, loads and stores, branches,
  calls and returns) for x86-64, AArch64, Arm and Thumb, RISC-V and MIPS first.
  Any instruction outside the table is kept as an opaque effect that names the
  registers it reads and writes, so lifting never fails on an unknown mnemonic.
  `uast-semantic` gains fixed-width integer types, pointers and memory to hold
  what these transfers mean.
- **L2. Control flow.** Basic blocks, edges and a control-flow graph per
  function. Function entry points come from labels in assembly text, from
  symbols and entry points in executables (M4), and from call targets. Jump
  tables and indirect branches are recorded as unresolved edges, not guessed.
- **L3. Data flow.** SSA over registers and flags, def-use chains, stack-slot
  recovery from frame-pointer and stack-pointer offsets, and the calling
  convention of each ABI (System V, Windows x64, AAPCS64, the RISC-V and MIPS
  ABIs). Together these give each function its parameters, return value and
  locals.
- **L4. Structuring.** Dominators, natural loops and if/else regions, turned
  into `If` and `While` statements. An irreducible region keeps an explicit
  `goto` instead of being forced into a wrong shape.
- **L5. Expressions and types.** Fold register transfers into expressions,
  remove flag computations whose only use is a branch condition (`cmp` then
  `jl` becomes `a < b`), and infer integer widths, signedness and pointers from
  how values are used. The output is a `uast_semantic::Program` that a
  translator can emit as another language. It lands in four parts:
  - **L5a.** The semantic IR gains what machine code computes: `Fixed`
    integers of a stated width and signedness whose arithmetic wraps,
    `Pointer`, bitwise and shift operators, `Convert`, `Load` and `Store`,
    labelled loops with `Break` and `Continue`, `Goto` and `Label`, and
    declarations of functions the program calls but does not define.
  - **L5b.** Each lifted function becomes a checked `Function`: registers,
    flags and recovered stack slots as variables, one assignment per
    transfer, the L4 regions as statements, and calls with the arguments
    and results L3 found. A semantic interpreter runs it against the same
    inputs as the machine interpreter.
  - **L5c.** `Program::simplify`: liveness over the structured body (through
    loops, `Break`, `Continue` and `Goto`) drops dead writes; single-use
    definitions fold into the expressions that use them, so flag
    computations fold into conditions; and peephole rules turn the flags
    of a subtraction back into the comparison (`sign != overflow` becomes
    a signed `a < b`).
  - **L5d.** `Program::infer_types`: widths, signedness and pointers are
    inferred from use, so a register read only as its low 32 bits becomes a
    32-bit variable, one read only as signed becomes signed, and a 64-bit one used
    only as the base of an address a pointer; a retyped parameter changes
    the function's signature and its callers convert what they pass. Return
    types keep the result register's width, since the callers outside the
    program cannot be seen.

Each step is tested against C sources compiled by clang: the lifted program
must have the source's functions, loops and conditionals, and where the
semantic checker can run it, the same results.

## Proposed order

1. **M1** identity, `ByteOrder` and byte order in the grammar, `machine` dialect.
2. **M2** assembly reader.
3. **M3** machine-code reader with the agreement check.
4. **M4** ELF, PE/COFF, Mach-O.
5. **L1** instruction semantics.
6. **L2** control flow.
7. **L3** data flow.
8. **L4** structuring.
9. **L5** expressions and types.
10. **M6** WebAssembly and SPIR-V.
11. **M7** NVIDIA.
12. **M8** AMD.
13. **M5** remaining embedded ISAs.
14. **M9** DXBC/DXIL and Metal.
15. **M10** processors.

Lifting comes straight after M4 because translation is the point of reading
machine code, and the CPU targets M1–M4 cover are where it pays first. GPU
lifting (predication, SIMT, SPIR-V's SSA graph) follows its readers.

Each step is one PR, carried through review, Devin, CI and merge before the
next starts.

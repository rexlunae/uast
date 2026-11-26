# uast-object

Executables, shared libraries, object files and static libraries read into
the `object` dialect of the [uast](https://github.com/rexlunae/uast) tree
model, through the [`object`](https://crates.io/crates/object) crate.
`ObjectReader` turns a file into an `Image` naming its format, instruction
set, word size and byte order, with its header, segments, sections,
relocations and symbols. Each node spans its bytes in the file where it has
any.

Code sections are decoded into the `machine` dialect by
[uast-machine](https://crates.io/crates/uast-machine), in the instruction set
the header names, and labelled with the symbols defined in them, so a binary
reads as the program it holds. A section whose instruction set no decoder
reads is left undecoded rather than failing the read.

## What it reads

- ELF (`code:elf`), PE (`code:pe`), COFF (`code:coff`), Mach-O
  (`code:mach-o`) and XCOFF (`code:xcoff`) images, 32 and 64-bit, in either
  byte order. The header's machine number resolves to a uast-core
  `InstructionSet` through the registry.
- Static libraries (`code:ar`) and Mach-O universal binaries, as an `Archive`
  of `Member`s, each holding its `Image`.
- Symbols from the symbol table, and from the dynamic symbol table where the
  symbol table does not already name them (`table: dynamic`), so a stripped
  executable's imports and exports still label its code. Section relocations
  and the loader's dynamic relocations, with their symbols and addends.
- Arm mapping symbols (`$a`, `$t`, `$x`, `$d`) split a code section into Arm,
  Thumb, AArch64 and data runs instead of naming anything.
- The part of the instruction set the code needs, where an ELF file says: the
  x86-64 level of a `.note.gnu.property` note, the ISA string of the RISC-V
  attributes section.
- NVIDIA cubins (ELF `EM_CUDA`): the GPU generation from `e_flags` as
  `processor` (`sm_70`, `sm_90a`), and each kernel's code as SASS
  instruction words. CUDA fat binaries (`code:fatbin`), alone or as a host's
  `.nv_fatbin` section: an `Archive { kind: fatbin }` of cubin and PTX
  `Member`s; compressed entries stay bytes.
- AMDGPU code objects (ELF `EM_AMDGPU`): the `processor` (`gfx90a`,
  `gfx1100`, `gfx11-generic`) and its `xnack` and `sramecc` settings from
  `e_flags`, and GFX9 and GFX11 code decoded to mnemonics.

## Usage

```toml
[dependencies]
uast-object = "0.1"
uast-core = "0.1"
```

The example builds a small ELF object in memory with the `object` crate's
writer (`object = { version = "0.39", features = ["write"] }`); any bytes read
from disk work the same way.

```rust
use object::write::{Object, Symbol, SymbolSection};
use object::{Architecture, BinaryFormat, Endianness, SectionKind};
use object::{SymbolFlags, SymbolKind, SymbolScope};
use uast_core::{MachineNode, ObjectNode};
use uast_object::ObjectReader;

// An x86-64 ELF object with one function, `one`: mov eax, 1; ret
let mut obj =
    Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
let text = obj.add_section(Vec::new(), b".text".to_vec(), SectionKind::Text);
obj.append_section_data(text, &[0xb8, 0x01, 0x00, 0x00, 0x00, 0xc3], 1);
obj.add_symbol(Symbol {
    name: b"one".to_vec(), value: 0, size: 6, kind: SymbolKind::Text,
    scope: SymbolScope::Linkage, weak: false,
    section: SymbolSection::Section(text), flags: SymbolFlags::None,
});
let bytes = obj.write()?;

let tree = ObjectReader::new().read(&bytes)?;
let image = tree.body().unwrap();
assert_eq!(tree.node(image).node_type, ObjectNode::Image.node_type());
let isa = tree.node(image).attribute("isa").and_then(|v| v.as_text());
assert_eq!(isa, Some("x86-64"));

// The code section holds the decoded program, labelled by the symbol table.
let listing: Vec<_> = tree.pre_order_ids().into_iter()
    .filter(|&id| matches!(MachineNode::from_type(tree.node(id).node_type),
        Some(MachineNode::Label | MachineNode::Mnemonic)))
    .filter_map(|id| tree.node(id).attribute("name")?.as_text())
    .collect();
assert_eq!(listing, ["one", "mov", "ret"]);
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Tree shape

```text
Root { language: code:elf | code:pe | code:coff | code:mach-o | code:xcoff }
└─ Image { kind, isa?, bits, byte_order, entry? }
   ├─ Header { machine, flags? }
   ├─ Segment { name?, address, size } ...
   ├─ Section { name, kind, address, size }
   │  ├─ Program { language: code:machine, isa, ... }   (code, per run)
   │  ├─ Data { address }                              (data among code)
   │  └─ Relocation { offset, kind, type?, symbol | section, addend? } ...
   ├─ Relocation { address, kind, type?, symbol?, addend? } ...   (the loader's)
   └─ Symbol { name, table, address?, size?, kind, binding, section? } ...
```

## Errors

`ObjectError::Format` is a file of no format read here, or a malformed one
(WebAssembly modules are read by uast-machine's `WasmReader`, not here);
`Machine` is a code section whose decoding failed for a reason other than an
unsupported instruction set; `Tree` is a tree the builder refused.

## Through `uast-grammar`

The `object` feature of [uast-grammar](https://crates.io/crates/uast-grammar),
on by default (it turns on `machine` and `asm`), re-exports `ObjectReader` and
`ObjectError` at the crate root (`uast_grammar::ObjectReader`).

## License

MIT. See [LICENSE](LICENSE).

use uast_core::{AttributeValue, MachineNode, NodeId, NodeType, ObjectNode, SourceLanguage, Tree};

use crate::ObjectReader;

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).expect("fixture")
}

fn read(name: &str) -> Tree {
    ObjectReader::new()
        .read(&fixture(name))
        .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn of_type(tree: &Tree, node_type: NodeType) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == node_type)
        .collect()
}

fn text<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t str> {
    tree.node(id)
        .attributes
        .iter()
        .find_map(|(name, value)| match value {
            AttributeValue::Text(text) if name == key => Some(text.as_str()),
            _ => None,
        })
}

fn integer(tree: &Tree, id: NodeId, key: &str) -> Option<i64> {
    tree.node(id)
        .attributes
        .iter()
        .find_map(|(name, value)| match value {
            AttributeValue::Integer(value) if name == key => Some(*value),
            _ => None,
        })
}

/// The `.text` section (or `__text`) of the first image in `tree`.
fn text_section(tree: &Tree) -> NodeId {
    of_type(tree, ObjectNode::Section.node_type())
        .into_iter()
        .find(|&id| matches!(text(tree, id, "name"), Some(".text" | "__text")))
        .expect("a text section")
}

/// The labels and mnemonics under `id`, in order, as `name:` and `mnemonic`.
fn listing(tree: &Tree, id: NodeId) -> Vec<String> {
    tree.subtree_ids(id)
        .into_iter()
        .filter_map(|id| match MachineNode::from_type(tree.node(id).node_type) {
            Some(MachineNode::Label) => text(tree, id, "name").map(|name| format!("{name}:")),
            Some(MachineNode::Mnemonic) => text(tree, id, "name").map(str::to_string),
            _ => None,
        })
        .collect()
}

#[test]
fn an_elf_object_reads_as_an_image_with_decoded_code() {
    let tree = read("x86_64-elf.o");
    assert_eq!(
        tree.language_of(tree.root()).unwrap(),
        "code:elf".parse::<SourceLanguage>().unwrap()
    );
    let image = tree.body().unwrap();
    assert_eq!(tree.node(image).node_type, ObjectNode::Image.node_type());
    assert_eq!(text(&tree, image, "isa"), Some("x86-64"));
    assert_eq!(text(&tree, image, "kind"), Some("relocatable"));
    assert_eq!(text(&tree, image, "byte_order"), Some("little"));
    assert_eq!(integer(&tree, image, "bits"), Some(64));

    let header = of_type(&tree, ObjectNode::Header.node_type())[0];
    assert_eq!(integer(&tree, header, "machine"), Some(62));
    assert_eq!(tree.node(header).span.end, 64);

    let section = text_section(&tree);
    let programs: Vec<NodeId> = tree
        .node(section)
        .children
        .iter()
        .copied()
        .filter(|&id| tree.node(id).node_type == MachineNode::Program.node_type())
        .collect();
    assert_eq!(programs.len(), 1);
    let program = programs[0];
    assert_eq!(tree.node(program).span, tree.node(section).span);
    assert_eq!(
        tree.language_of(program).unwrap(),
        "code:machine".parse::<SourceLanguage>().unwrap()
    );
    let listing = listing(&tree, program);
    assert_eq!(listing.first().map(String::as_str), Some("sum:"));
    assert!(listing.iter().any(|m| m == "ret"), "{listing:?}");

    // The store to `total` is relocated against it.
    let relocations = of_type(&tree, ObjectNode::Relocation.node_type());
    assert!(
        relocations
            .iter()
            .any(|&id| text(&tree, id, "symbol") == Some("total")),
        "{relocations:?}"
    );
    let symbols: Vec<(&str, &str)> = of_type(&tree, ObjectNode::Symbol.node_type())
        .into_iter()
        .filter_map(|id| Some((text(&tree, id, "name")?, text(&tree, id, "binding")?)))
        .collect();
    assert!(symbols.contains(&("sum", "global")), "{symbols:?}");
    assert!(symbols.contains(&("total", "global")), "{symbols:?}");
}

#[test]
fn every_instruction_spans_bytes_inside_its_section() {
    for name in [
        "x86_64-elf.o",
        "x86_64-elf.exe",
        "aarch64-elf.o",
        "armv7-elf.o",
        "mips-elf.o",
        "powerpc64-elf.o",
        "riscv64-elf.o",
        "x86_64-coff.obj",
        "x86_64-pe.exe",
        "arm64-macho.o",
        "x86_64-macho.o",
    ] {
        let tree = read(name);
        let section = text_section(&tree);
        let span = tree.node(section).span;
        let instructions: Vec<NodeId> = tree
            .subtree_ids(section)
            .into_iter()
            .filter(|&id| tree.node(id).node_type == MachineNode::Instruction.node_type())
            .collect();
        assert!(instructions.len() > 3, "{name}: {}", instructions.len());
        let mut covered = 0;
        for id in tree.subtree_ids(section) {
            let kind = MachineNode::from_type(tree.node(id).node_type);
            if matches!(kind, Some(MachineNode::Instruction | MachineNode::Data))
                && tree.parent_of(id).is_some_and(|parent| {
                    MachineNode::from_type(tree.node(parent).node_type)
                        == Some(MachineNode::Program)
                        || parent == section
                })
            {
                let own = tree.node(id).span;
                assert!(span.contains_span(own), "{name}: {own:?} in {span:?}");
                covered += own.end - own.start;
            }
        }
        // Every byte of code is an instruction or data, none dropped.
        assert_eq!(covered, span.end - span.start, "{name}");
        // Code decodes whole: the only data among it is the zero padding after a
        // function (PowerPC's empty traceback table), and Arm's marked literal pools.
        let bytes = fixture(name);
        for id in of_type(&tree, MachineNode::Data.node_type()) {
            let own = tree.node(id).span;
            let run = &bytes[own.start as usize..own.end as usize];
            assert!(
                name.starts_with("armv7") || run.iter().all(|&byte| byte == 0),
                "{name} has undecoded bytes {run:02x?}"
            );
        }
    }
}

#[test]
fn arm_mapping_symbols_split_arm_and_thumb_code() {
    let tree = read("armv7-elf.o");
    let section = text_section(&tree);
    let programs: Vec<(Option<&str>, Vec<String>)> = tree
        .node(section)
        .children
        .iter()
        .filter(|&&id| tree.node(id).node_type == MachineNode::Program.node_type())
        .map(|&id| (text(&tree, id, "isa"), listing(&tree, id)))
        .collect();
    let isas: Vec<Option<&str>> = programs.iter().map(|(isa, _)| *isa).collect();
    assert_eq!(isas, [Some("arm"), Some("thumb")], "{programs:?}");
    assert_eq!(programs[0].1.first().map(String::as_str), Some("sum:"));
    assert_eq!(programs[1].1.first().map(String::as_str), Some("twice:"));
    // No mapping symbol is listed as a symbol.
    assert!(
        of_type(&tree, ObjectNode::Symbol.node_type())
            .into_iter()
            .all(|id| !text(&tree, id, "name").unwrap_or("").starts_with('$'))
    );
}

#[test]
fn a_big_endian_image_and_its_code_state_their_order() {
    let tree = read("mips-elf.o");
    let image = tree.body().unwrap();
    assert_eq!(text(&tree, image, "byte_order"), Some("big"));
    assert_eq!(text(&tree, image, "isa"), Some("mips"));
    let program = of_type(&tree, MachineNode::Program.node_type())[0];
    assert_eq!(text(&tree, program, "byte_order"), Some("big"));
    assert!(listing(&tree, program).iter().any(|m| m == "jr"));
}

#[test]
fn executables_name_their_entry_point() {
    for name in ["x86_64-elf.exe", "x86_64-pe.exe"] {
        let tree = read(name);
        let image = tree.body().unwrap();
        assert_eq!(text(&tree, image, "kind"), Some("executable"), "{name}");
        let entry = integer(&tree, image, "entry").expect("an entry");
        let sum = of_type(&tree, ObjectNode::Symbol.node_type())
            .into_iter()
            .find(|&id| text(&tree, id, "name") == Some("sum"));
        if let Some(sum) = sum {
            assert_eq!(integer(&tree, sum, "address"), Some(entry), "{name}");
        }
        assert!(
            !of_type(&tree, ObjectNode::Segment.node_type()).is_empty() || name.ends_with("pe.exe")
        );
    }
}

#[test]
fn formats_name_their_language_and_processor() {
    for (name, language, isa) in [
        ("x86_64-coff.obj", "code:coff", "x86-64"),
        ("x86_64-pe.exe", "code:pe", "x86-64"),
        ("arm64-macho.o", "code:mach-o", "aarch64"),
        ("x86_64-macho.o", "code:mach-o", "x86-64"),
        ("powerpc64-elf.o", "code:elf", "powerpc64"),
        ("riscv64-elf.o", "code:elf", "riscv64"),
    ] {
        let tree = read(name);
        assert_eq!(
            tree.language_of(tree.root()).unwrap(),
            language.parse::<SourceLanguage>().unwrap(),
            "{name}"
        );
        assert_eq!(
            text(&tree, tree.body().unwrap(), "isa"),
            Some(isa),
            "{name}"
        );
    }
}

#[test]
fn a_static_library_holds_its_members_images() {
    let tree = read("libsum.a");
    let archive = tree.body().unwrap();
    assert_eq!(
        tree.node(archive).node_type,
        ObjectNode::Archive.node_type()
    );
    assert_eq!(text(&tree, archive, "kind"), Some("static-library"));
    let members: Vec<(Option<&str>, Option<&str>)> = tree
        .node(archive)
        .children
        .iter()
        .map(|&member| {
            let image = tree.node(member).children[0];
            (text(&tree, member, "name"), text(&tree, image, "isa"))
        })
        .collect();
    assert_eq!(
        members,
        [
            (Some("x86_64-elf.o"), Some("x86-64")),
            (Some("aarch64-elf.o"), Some("aarch64")),
        ]
    );
    // Each image opens the ELF grammar inside the archive, and its code spans the
    // member's bytes in the library.
    let image = tree.node(tree.node(archive).children[1]).children[0];
    assert_eq!(text(&tree, image, "language"), Some("code:elf"));
    let bytes = fixture("libsum.a");
    let instruction = of_type(&tree, MachineNode::Instruction.node_type())
        .into_iter()
        .rfind(|&id| listing(&tree, id) == ["ret"])
        .expect("an aarch64 ret");
    let span = tree.node(instruction).span;
    assert_eq!(
        &bytes[span.start as usize..span.end as usize],
        [0xc0, 0x03, 0x5f, 0xd6]
    );
}

#[test]
fn a_universal_binary_holds_one_image_per_architecture() {
    let tree = read("universal-macho.o");
    let archive = tree.body().unwrap();
    assert_eq!(text(&tree, archive, "kind"), Some("universal"));
    let isas: Vec<Option<&str>> = tree
        .node(archive)
        .children
        .iter()
        .map(|&member| text(&tree, tree.node(member).children[0], "isa"))
        .collect();
    assert_eq!(isas, [Some("x86-64"), Some("aarch64")]);
}

#[test]
fn bytes_of_no_known_format_are_refused() {
    assert!(ObjectReader::new().read(b"not an object file").is_err());
}

#[test]
fn a_stripped_library_keeps_its_dynamic_symbols_and_relocations() {
    let tree = read("libgreet.so");
    let image = tree.body().unwrap();
    assert_eq!(text(&tree, image, "kind"), Some("dynamic"));
    let symbols: Vec<(&str, &str, &str)> = of_type(&tree, ObjectNode::Symbol.node_type())
        .into_iter()
        .filter_map(|id| {
            Some((
                text(&tree, id, "name")?,
                text(&tree, id, "table")?,
                text(&tree, id, "binding")?,
            ))
        })
        .collect();
    assert_eq!(
        symbols,
        [
            ("puts", "dynamic", "undefined"),
            ("greet", "dynamic", "global")
        ]
    );
    // The PLT slot for `puts` is the loader's, so it hangs off the image.
    let plt = tree
        .node(image)
        .children
        .iter()
        .copied()
        .find(|&id| tree.node(id).node_type == ObjectNode::Relocation.node_type())
        .expect("a dynamic relocation");
    assert_eq!(text(&tree, plt, "symbol"), Some("puts"));
    assert!(integer(&tree, plt, "address").is_some());
    // An exported function still labels its code.
    let section = text_section(&tree);
    assert_eq!(
        listing(&tree, section).first().map(String::as_str),
        Some("greet:")
    );
}

#[test]
fn locals_of_one_name_in_different_sections_are_all_kept() {
    // Two sections at address 0 in a relocatable object, each with a local `helper`.
    use object::write::{Object as Writer, Symbol as Written, SymbolSection};
    use object::{
        Architecture, BinaryFormat, Endianness, SectionKind, SymbolFlags, SymbolKind, SymbolScope,
    };
    let mut writer = Writer::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    for name in [".text.a", ".text.b"] {
        let section = writer.add_section(Vec::new(), name.as_bytes().to_vec(), SectionKind::Text);
        writer.append_section_data(section, &[0xc3], 1);
        writer.add_symbol(Written {
            name: b"helper".to_vec(),
            value: 0,
            size: 1,
            kind: SymbolKind::Text,
            scope: SymbolScope::Compilation,
            weak: false,
            section: SymbolSection::Section(section),
            flags: SymbolFlags::None,
        });
    }
    let bytes = writer.write().unwrap();
    let tree = ObjectReader::new().read(&bytes).unwrap();
    let sections: Vec<&str> = of_type(&tree, ObjectNode::Symbol.node_type())
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("helper"))
        .filter_map(|id| text(&tree, id, "section"))
        .collect();
    assert_eq!(sections, [".text.a", ".text.b"]);
}

#[test]
fn an_amdgpu_code_object_names_its_processor() {
    let tree = read("amdgcn-gfx90a.o");
    let image = tree.body().unwrap();
    assert_eq!(text(&tree, image, "isa"), Some("amdgcn"));
    assert_eq!(text(&tree, image, "processor"), Some("gfx90a"));
    assert_eq!(text(&tree, image, "xnack"), Some("any"));
    assert_eq!(text(&tree, image, "sramecc"), Some("any"));
    let tree = read("amdgcn-gfx1100.o");
    let image = tree.body().unwrap();
    assert_eq!(text(&tree, image, "processor"), Some("gfx1100"));
    assert_eq!(text(&tree, image, "xnack"), None);
    // Each kernel is a symbol of the code section.
    let kernels: Vec<&str> = of_type(&tree, ObjectNode::Symbol.node_type())
        .into_iter()
        .filter(|&id| text(&tree, id, "kind") == Some("code"))
        .filter_map(|id| text(&tree, id, "name"))
        .collect();
    assert_eq!(kernels, ["scale", "sum"]);
}

#[test]
fn an_amdgpu_code_objects_kernels_are_decoded() {
    for (name, first) in [
        ("amdgcn-gfx90a.o", "s_load_dwordx2"),
        ("amdgcn-gfx1100.o", "s_load_b64"),
    ] {
        let tree = read(name);
        let program = of_type(&tree, MachineNode::Program.node_type())[0];
        // Every dword of the code is in an instruction the tables know.
        assert!(
            of_type(&tree, MachineNode::Data.node_type()).is_empty(),
            "{name}"
        );
        let children = &tree.node(program).children;
        let labels: Vec<&str> = children
            .iter()
            .filter(|&&id| tree.node(id).node_type == MachineNode::Label.node_type())
            .filter_map(|&id| text(&tree, id, "name"))
            .collect();
        assert_eq!(labels, ["scale", "sum"], "{name}");
        let mnemonic = of_type(&tree, MachineNode::Mnemonic.node_type())[0];
        assert_eq!(text(&tree, mnemonic, "text"), Some(first), "{name}");
        // The instructions tile the section.
        let instructions = of_type(&tree, MachineNode::Instruction.node_type());
        let mut at = tree.node(program).span.start;
        for id in instructions {
            assert_eq!(tree.node(id).span.start, at, "{name}");
            at = tree.node(id).span.end;
        }
        assert_eq!(at, tree.node(program).span.end, "{name}");
    }
}

/// Where `llvm-objdump` starts an instruction (a packet, for Hexagon) in the listing
/// `name`, by address, and where it starts bytes it could not decode.
fn llvm_starts(name: &str) -> (Vec<i64>, Vec<i64>) {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let listing = std::fs::read_to_string(path).unwrap();
    let mut starts = Vec::new();
    let mut unknown = Vec::new();
    for line in listing.lines() {
        let Some((address, rest)) = line.trim_start().split_once(':') else {
            continue;
        };
        let Ok(address) = i64::from_str_radix(address, 16) else {
            continue;
        };
        if rest.contains("<unknown>") {
            unknown.push(address);
        } else if !name.starts_with("hexagon") || rest.contains('{') {
            starts.push(address);
        }
    }
    (starts, unknown)
}

#[test]
fn embedded_code_capstone_lacks_is_decoded_on_llvms_boundaries() {
    // Hexagon's algebraic text (`{ p0 = cmp.gt(r1, #0); … }`) is not read into a
    // mnemonic and operands yet, as in the assembly reader.
    for (name, isa, first) in [
        ("avr-elf.o", "avr", Some("push")),
        ("msp430-elf.o", "msp430", Some("push")),
        ("hexagon-elf.o", "hexagon", None),
    ] {
        let tree = read(name);
        let image = tree.body().unwrap();
        assert_eq!(text(&tree, image, "isa"), Some(isa));
        let program = of_type(&tree, MachineNode::Program.node_type())[0];
        let starts: Vec<i64> = tree
            .node(program)
            .children
            .iter()
            .filter(|&&id| tree.node(id).node_type == MachineNode::Instruction.node_type())
            .map(|&id| integer(&tree, id, "address").unwrap())
            .collect();
        // Every start LLVM finds is one here, and every other one is inside four bytes
        // LLVM could not read (LLVM 18 reads too little AVR to say more).
        let (llvm, unknown) = llvm_starts(&name.replace(".o", ".objdump"));
        let missing: Vec<&i64> = llvm
            .iter()
            .filter(|start| !starts.contains(start))
            .collect();
        let unexplained: Vec<&i64> = starts
            .iter()
            .filter(|start| !llvm.contains(start))
            .filter(|&&start| !unknown.iter().any(|&at| (at..at + 4).contains(&start)))
            .collect();
        assert!(unexplained.is_empty(), "{name}: {unexplained:x?}");
        let data = of_type(&tree, MachineNode::Data.node_type());
        if isa == "hexagon" {
            // yaxpeax-hexagon 0.1 does not read `mpyi` with an immediate: its packet is
            // data, and the read takes up again at the packet after it.
            assert_eq!(missing, [&0x10], "{name}");
            assert_eq!(data.len(), 1, "{name}");
            assert_eq!(
                tree.node(data[0]).span.end - tree.node(data[0]).span.start,
                8
            );
        } else {
            assert!(missing.is_empty(), "{name}: {missing:x?} of {starts:x?}");
            assert!(data.is_empty(), "{name}");
        }
        if isa != "avr" {
            assert!(unknown.is_empty(), "{name}");
        }
        if let Some(first) = first {
            assert_eq!(listing(&tree, program)[..2], ["sum:", first], "{name}");
        }
    }
}

#[test]
fn an_elf_file_names_the_part_of_its_instruction_set_it_needs() {
    // GCC's object for x86-64-v3 says so in a GNU property note.
    let tree = read("x86_64-v3-elf.o");
    let image = tree.body().unwrap();
    assert_eq!(text(&tree, image, "isa"), Some("x86-64"));
    assert_eq!(text(&tree, image, "processor"), Some("x86-64-v3"));
    // An executable with no sections keeps the note in its PT_GNU_PROPERTY segment.
    let tree = read("x86_64-v3-nosections.exe");
    assert_eq!(
        text(&tree, tree.body().unwrap(), "processor"),
        Some("x86-64-v3")
    );
    // clang's x86-64 object has no note, so names none.
    let tree = read("x86_64-elf.o");
    assert_eq!(text(&tree, tree.body().unwrap(), "processor"), None);
    // The RISC-V attributes give the ISA string.
    let tree = read("riscv64-elf.o");
    let image = tree.body().unwrap();
    assert_eq!(
        text(&tree, image, "processor"),
        Some("rv64i2p1_m2p0_a2p1_f2p2_d2p2_c2p0_zicsr2p0")
    );
    // Every processor named reads as its instruction set's processor.
    for name in [
        "x86_64-v3-elf.o",
        "amdgcn-gfx90a.o",
        "amdgcn-gfx1100.o",
        "sm70.cubin",
    ] {
        let tree = read(name);
        let image = tree.body().unwrap();
        let processor: uast_core::Processor =
            text(&tree, image, "processor").unwrap().parse().unwrap();
        let isa = text(&tree, image, "isa").unwrap();
        assert_eq!(processor.isa().as_str(), isa, "{name}");
    }
}

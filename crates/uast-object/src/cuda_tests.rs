//! Cubins and fat binaries: the fixtures `sm70.cubin` and `kernels.fatbin` are written
//! by `tests/fixtures/cuda.py`.

use uast_core::{AttributeValue, MachineNode, NodeId, NodeType, ObjectNode, SourceLanguage, Tree};

use crate::ObjectReader;

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).expect("fixture")
}

fn of_type(tree: &Tree, under: NodeId, node_type: NodeType) -> Vec<NodeId> {
    tree.subtree_ids(under)
        .into_iter()
        .filter(|&id| tree.node(id).node_type == node_type)
        .collect()
}

fn attribute<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t AttributeValue> {
    tree.node(id).attribute(key)
}

fn text<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t str> {
    match attribute(tree, id, key) {
        Some(AttributeValue::Text(text)) => Some(text),
        _ => None,
    }
}

fn section(tree: &Tree, name: &str) -> NodeId {
    of_type(tree, tree.root(), ObjectNode::Section.node_type())
        .into_iter()
        .find(|&id| text(tree, id, "name") == Some(name))
        .unwrap_or_else(|| panic!("a section {name}"))
}

/// The labels and encodings of a SASS program, as `name:` and the encoding.
fn words(tree: &Tree, program: NodeId) -> Vec<String> {
    tree.node(program)
        .children
        .iter()
        .map(
            |&id| match MachineNode::from_type(tree.node(id).node_type) {
                Some(MachineNode::Label) => format!("{}:", text(tree, id, "name").unwrap()),
                Some(MachineNode::Instruction) => text(tree, id, "encoding").unwrap().to_string(),
                other => panic!("{other:?} among the words"),
            },
        )
        .collect()
}

#[test]
fn a_cubin_names_its_generation_and_carries_each_kernels_sass() {
    let bytes = fixture("sm70.cubin");
    let tree = ObjectReader::new().read(&bytes).unwrap();
    let image = tree.body().unwrap();
    assert_eq!(text(&tree, image, "isa"), Some("sass"));
    assert_eq!(text(&tree, image, "processor"), Some("sm_70"));

    let sum = section(&tree, ".text._Z3sumPfS_S_");
    let program = tree.node(sum).children[0];
    assert_eq!(text(&tree, program, "isa"), Some("sass"));
    assert_eq!(text(&tree, program, "processor"), Some("sm_70"));
    assert_eq!(
        words(&tree, program),
        [
            "_Z3sumPfS_S_:",
            "0x00000a0000017a02 0x000fc40000000f00",
            "0x000000000000794d 0x000fea0003800000",
            "0xfffffff000007947 0x000fc0000383ffff",
            "0x0000000000007918 0x000fc00000000000",
        ]
    );
    // Each word spans its sixteen bytes in the file, which hold its encoding.
    for id in of_type(&tree, program, MachineNode::Instruction.node_type()) {
        let span = tree.node(id).span;
        assert_eq!(span.end - span.start, 16);
        let low = u64::from_le_bytes(bytes[span.start as usize..][..8].try_into().unwrap());
        let printed = text(&tree, id, "encoding").unwrap();
        assert!(printed.starts_with(&format!("{low:#018x} ")));
    }
    assert_eq!(tree.node(program).span, tree.node(sum).span);

    let scale = section(&tree, ".text._Z5scalePff");
    let program = tree.node(scale).children[0];
    assert_eq!(words(&tree, program).len(), 1 + 3);
}

/// A member's kind, processor, `compressed` flag and number of children.
type Summary<'t> = (
    Option<&'t str>,
    Option<&'t str>,
    Option<&'t AttributeValue>,
    usize,
);

#[test]
fn a_fatbin_holds_its_cubin_its_ptx_and_a_compressed_entry() {
    let bytes = fixture("kernels.fatbin");
    let tree = ObjectReader::new().read(&bytes).unwrap();
    assert_eq!(
        tree.language_of(tree.root()).unwrap(),
        "code:fatbin".parse::<SourceLanguage>().unwrap()
    );
    let archive = tree.body().unwrap();
    assert_eq!(text(&tree, archive, "kind"), Some("fatbin"));
    let members = tree.node(archive).children.clone();
    let summary: Vec<Summary<'_>> = members
        .iter()
        .map(|&id| {
            (
                text(&tree, id, "kind"),
                text(&tree, id, "processor"),
                attribute(&tree, id, "compressed"),
                tree.node(id).children.len(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (Some("cubin"), Some("sm_70"), None, 1),
            (Some("ptx"), Some("sm_70"), None, 1),
            (
                Some("cubin"),
                Some("sm_80"),
                Some(&AttributeValue::Flag(true)),
                0
            ),
        ]
    );
    for &member in &members {
        assert_eq!(
            attribute(&tree, member, "bits"),
            Some(&AttributeValue::Integer(64))
        );
    }

    // The cubin is the same image read on its own, placed where it lies.
    let image = tree.node(members[0]).children[0];
    assert_eq!(
        tree.language_of(image).unwrap(),
        "code:elf".parse::<SourceLanguage>().unwrap()
    );
    assert_eq!(text(&tree, image, "processor"), Some("sm_70"));
    let span = tree.node(image).span;
    let cubin = fixture("sm70.cubin");
    assert_eq!(&bytes[span.start as usize..][..cubin.len()], &cubin[..]);

    // The PTX text is read as PTX, and its spans point into the fat binary.
    let program = tree.node(members[1]).children[0];
    assert_eq!(
        tree.language_of(program).unwrap(),
        "code:machine".parse::<SourceLanguage>().unwrap()
    );
    assert_eq!(text(&tree, program, "isa"), Some("ptx"));
    let mnemonics: Vec<&str> = of_type(&tree, program, MachineNode::Mnemonic.node_type())
        .into_iter()
        .map(|id| {
            let span = tree.node(id).span;
            std::str::from_utf8(&bytes[span.start as usize..span.end as usize]).unwrap()
        })
        .collect();
    assert_eq!(mnemonics, ["ret"]);
}

#[test]
fn a_host_executables_fatbin_section_is_read_as_a_fatbin() {
    use object::write::Object as Writer;
    use object::{Architecture, BinaryFormat, Endianness, SectionKind};
    let fatbin = fixture("kernels.fatbin");
    let mut writer = Writer::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let section = writer.add_section(
        Vec::new(),
        b".nv_fatbin".to_vec(),
        SectionKind::ReadOnlyData,
    );
    writer.append_section_data(section, &fatbin, 8);
    let bytes = writer.write().unwrap();
    let tree = ObjectReader::new().read(&bytes).unwrap();
    let held = section_children(&tree, ".nv_fatbin");
    assert_eq!(held.len(), 1);
    let archive = held[0];
    assert_eq!(text(&tree, archive, "kind"), Some("fatbin"));
    let span = tree.node(archive).span;
    assert_eq!(&bytes[span.start as usize..span.end as usize], &fatbin[..]);
    // The cubin inside reads its kernels' SASS from where they lie in the host file.
    let images = of_type(&tree, archive, ObjectNode::Image.node_type());
    assert_eq!(images.len(), 1);
    let first = of_type(&tree, images[0], MachineNode::Instruction.node_type())[0];
    let at = tree.node(first).span.start as usize;
    assert_eq!(
        u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap()),
        0x0000_0a00_0001_7a02
    );
}

fn section_children(tree: &Tree, name: &str) -> Vec<NodeId> {
    tree.node(section(tree, name)).children.clone()
}

#[test]
fn a_fatbin_that_overruns_its_bytes_is_refused() {
    let bytes = fixture("kernels.fatbin");
    for cut in [10, 20, 80, bytes.len() - 8] {
        assert!(
            ObjectReader::new().read(&bytes[..cut]).is_err(),
            "{cut} bytes"
        );
    }
    // A second container cut inside its header is not padding.
    let mut twice = bytes.clone();
    twice.extend(&bytes[..8]);
    assert!(ObjectReader::new().read(&twice).is_err());
}

#[test]
fn a_broken_fatbin_section_leaves_the_host_readable() {
    use object::write::Object as Writer;
    use object::{Architecture, BinaryFormat, Endianness, SectionKind};
    let fatbin = fixture("kernels.fatbin");
    let mut writer = Writer::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let section = writer.add_section(
        Vec::new(),
        b".nv_fatbin".to_vec(),
        SectionKind::ReadOnlyData,
    );
    // The cubin entry reads, and the PTX entry after it claims more bytes than its
    // container has.
    let mut broken = fatbin.clone();
    let ptx = 16 + 64 + fixture("sm70.cubin").len().next_multiple_of(8);
    broken[ptx + 8..ptx + 16].copy_from_slice(&u64::MAX.to_le_bytes());
    writer.append_section_data(section, &broken, 8);
    let bytes = writer.write().unwrap();
    let tree = ObjectReader::new().read(&bytes).unwrap();
    assert!(section_children(&tree, ".nv_fatbin").is_empty());
}

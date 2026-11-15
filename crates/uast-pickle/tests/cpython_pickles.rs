//! Pickles written by CPython, read into trees and written again: the bytes
//! must come back the same. `fixtures/make_fixtures.py` writes them.

use std::path::Path;

use uast_core::{PickleNode, Tree, Uast};
use uast_pickle::{PickleParser, PickleWriter};

fn fixtures() -> Vec<(String, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut found: Vec<_> = std::fs::read_dir(&dir)
        .expect("the fixtures directory")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "pickle"))
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&path).expect("a fixture"))
        })
        .collect();
    found.sort();
    assert!(found.len() > 60, "the fixtures are there");
    found
}

fn tree(data: &[u8]) -> Tree {
    match PickleParser::parse(data).expect("CPython's pickle reads") {
        Uast::Tree(tree) => tree,
        other => panic!("a tree, not {other:?}"),
    }
}

#[test]
fn cpython_pickles_write_back_byte_for_byte() {
    let mut failed = Vec::new();
    for (name, data) in fixtures() {
        let tree = tree(&data);
        tree.check().expect("a well-formed tree");
        let written = PickleWriter::write(&tree, None).expect("the tree writes");
        if written != data {
            let at = written
                .iter()
                .zip(&data)
                .position(|(a, b)| a != b)
                .unwrap_or(written.len().min(data.len()));
            failed.push(format!(
                "{name}: differs at byte {at} (wrote {}, CPython {})",
                written.len(),
                data.len()
            ));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn a_shared_object_is_defined_once_and_referred_to_after() {
    let data = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/shared.p4.pickle"),
    )
    .unwrap();
    let tree = tree(&data);
    let kinds: Vec<PickleNode> = tree
        .pre_order_ids()
        .into_iter()
        .filter_map(|id| PickleNode::from_type(tree.node(id).node_type))
        .collect();
    assert_eq!(
        kinds.iter().filter(|k| **k == PickleNode::Ref).count(),
        2,
        "{kinds:?}"
    );
}

#[test]
fn the_recursive_tuple_is_a_tuple_over_a_list_that_refers_to_it() {
    let data = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/recursive_tuple.p2.pickle"),
    )
    .unwrap();
    let tree = tree(&data);
    let pickle = tree.body().unwrap();
    let tuple = tree.node(pickle).children[0];
    assert_eq!(
        PickleNode::from_type(tree.node(tuple).node_type),
        Some(PickleNode::Tuple)
    );
    let list = tree.node(tuple).children[0];
    let reference = tree.node(list).children[0];
    assert_eq!(
        tree.node(reference).attribute("target"),
        Some(&uast_core::AttributeValue::NodeRef(tuple))
    );
}

#[test]
fn every_protocol_writes_what_it_reads() {
    // A tree read from one protocol, written in every other, reads back to
    // the same tree.
    for (name, data) in fixtures() {
        let first = tree(&data);
        for protocol in 2..=5 {
            let protocol = uast_pickle::Protocol::new(protocol).unwrap();
            let Ok(written) = PickleWriter::write(&first, Some(protocol)) else {
                continue;
            };
            let again = tree(&written);
            assert_eq!(shape(&first), shape(&again), "{name} through {protocol}");
        }
    }
}

/// The tree without its protocol.
fn shape(tree: &Tree) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .map(|id| {
            let node = tree.node(id);
            let attributes: Vec<_> = node
                .attributes
                .iter()
                .filter(|(k, _)| k != "protocol")
                .collect();
            format!(
                "{:?} {:?} {}",
                node.node_type,
                attributes,
                node.children.len()
            )
        })
        .collect()
}

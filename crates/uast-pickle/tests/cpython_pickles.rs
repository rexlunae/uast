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

fn fixture(name: &str) -> Tree {
    tree(
        &std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name),
        )
        .unwrap(),
    )
}

fn count(tree: &Tree, kind: PickleNode) -> usize {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| PickleNode::from_type(tree.node(id).node_type) == Some(kind))
        .count()
}

#[test]
fn objects_sharing_a_state_setter_each_keep_it() {
    // The second object's setter comes from the memo, as does a setter
    // named before its object: each object still has its Effect.
    for protocol in 0..=5 {
        let shared = fixture(&format!("shared_setter.p{protocol}.pickle"));
        assert_eq!(count(&shared, PickleNode::Effect), 2, "p{protocol}");
        let first = fixture(&format!("setter_first.p{protocol}.pickle"));
        assert_eq!(count(&first, PickleNode::Effect), 1, "p{protocol}");
        for tree in [shared, first] {
            for to in 2..=5 {
                let to = uast_pickle::Protocol::new(to).unwrap();
                let again = PickleWriter::write(&tree, Some(to)).unwrap();
                let again = self::tree(&again);
                assert_eq!(
                    count(&again, PickleNode::Effect),
                    count(&tree, PickleNode::Effect)
                );
            }
        }
    }
}

#[test]
fn a_nested_global_is_one_global_at_every_protocol() {
    let name = |tree: &Tree| -> Vec<String> {
        tree.pre_order_ids()
            .into_iter()
            .filter(|&id| {
                PickleNode::from_type(tree.node(id).node_type) == Some(PickleNode::Global)
            })
            .filter_map(|id| {
                tree.node(id)
                    .attribute("name")
                    .and_then(|v| v.as_text())
                    .map(str::to_string)
            })
            .collect()
    };
    let expected = ["Outer.Inner.Deep", "Outer.Inner", "Outer"];
    for protocol in 0..=5 {
        let tree = fixture(&format!("nested.p{protocol}.pickle"));
        assert_eq!(name(&tree), expected, "p{protocol}");
        assert_eq!(count(&tree, PickleNode::Call), 0, "p{protocol}");
    }
}

#[test]
fn a_buffer_the_memo_shares_is_written_once() {
    // NEXT_BUFFER, MEMOIZE, BINGET 0, TUPLE2: one buffer, twice.
    let data = b"\x80\x05\x97\x94h\x00\x86.";
    let tree = tree(data);
    assert_eq!(count(&tree, PickleNode::Buffer), 1);
    let written = PickleWriter::write(&tree, None).unwrap();
    let next_buffers = written.iter().filter(|&&b| b == 0x97).count();
    assert_eq!(next_buffers, 1, "{written:?}");
    assert_eq!(count(&self::tree(&written), PickleNode::Buffer), 1);
}

#[test]
fn protocol_0_text_escapes_only_after_an_odd_run_of_backslashes() {
    let text = |data: &[u8]| -> String {
        let tree = tree(data);
        let id = tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| PickleNode::from_type(tree.node(id).node_type) == Some(PickleNode::Str))
            .unwrap();
        tree.node(id)
            .attribute("value")
            .unwrap()
            .as_text()
            .unwrap()
            .to_string()
    };
    assert_eq!(text(b"V\\\\u0041\np0\n."), "\\\\u0041");
    assert_eq!(text(b"V\\\\\\u0041\np0\n."), "\\\\A");
    assert_eq!(text(b"V\\\\u00\np0\n."), "\\\\u00");
}

/// The `batches` of each node that has them, by kind.
fn batches(tree: &Tree) -> Vec<(PickleNode, String)> {
    tree.pre_order_ids()
        .into_iter()
        .filter_map(|id| {
            let node = tree.node(id);
            let sizes = node.attribute("batches")?.as_text()?.to_string();
            Some((PickleNode::from_type(node.node_type)?, sizes))
        })
        .collect()
}

#[test]
fn items_added_otherwise_than_cpython_adds_them_keep_their_batches() {
    // CPython's own pickles add items as it always does, and say nothing.
    for (name, data) in fixtures() {
        assert_eq!(batches(&tree(&data)), [], "{name}");
    }
    let text = |s: &str| {
        [
            b"X".as_slice(),
            &(s.len() as u32).to_le_bytes(),
            s.as_bytes(),
        ]
        .concat()
    };
    let (a, b) = (text("a"), text("b"));
    // Protocol 2, a SETITEM each, then a SETITEMS of two.
    let dict = [
        b"\x80\x02}".as_slice(),
        &a,
        b"K\x01s",
        &b,
        b"K\x02s(",
        &a,
        b"K\x03",
        &b,
        b"K\x04u.",
    ]
    .concat();
    assert_eq!(
        batches(&tree(&dict)),
        [(PickleNode::Dict, "1 1 [2]".to_string())]
    );
    // Protocol 2, an APPEND each onto a list and onto an object.
    let list = b"\x80\x02]K\x01aK\x02a.";
    assert_eq!(
        batches(&tree(list)),
        [(PickleNode::List, "1 1".to_string())]
    );
    let object = b"\x80\x02c__main__\nC\n)RK\x01aK\x02a.";
    assert_eq!(
        batches(&tree(object)),
        [(PickleNode::Extend, "1 1".to_string())]
    );
    // A list made with its items, then a marked batch of one.
    let made = b"\x80\x02(K\x01K\x02l(K\x03e.";
    assert_eq!(
        batches(&tree(made)),
        [(PickleNode::List, "(2) [1]".to_string())]
    );
    // Protocol 0 sets one at a time, as CPython writes it.
    assert_eq!(batches(&tree(b"(dVa\nI1\nsVb\nI2\ns.")), []);
}

/// Pickles that add items otherwise than CPython does, as CPython would
/// write them otherwise: the writer spells their batches again.
#[test]
fn batches_are_written_back_byte_for_byte() {
    let streams: [&[u8]; 7] = [
        // SETITEM each, then SETITEMS, onto a dict.
        b"\x80\x02}q\x00(X\x01\x00\x00\x00aq\x01K\x01uX\x01\x00\x00\x00bq\x02K\x02s.",
        // APPEND each, then APPENDS of one, onto a list.
        b"\x80\x02]q\x00K\x01aK\x02a(K\x03e.",
        // A list and a dict made with their items.
        b"\x80\x02(K\x01K\x02lq\x00K\x03a.",
        b"\x80\x02(X\x01\x00\x00\x00aq\x00K\x01dq\x01.",
        // Protocol 0: a dict made with an entry, then one set.
        b"(Va\np0\nI1\ndp1\nVb\np2\nI2\ns.",
        // APPEND each, then SETITEM each, onto an object.
        b"\x80\x02c__main__\nC\nq\x00)\x81q\x01K\x01aK\x02a.",
        b"\x80\x02c__main__\nC\nq\x00)\x81q\x01X\x01\x00\x00\x00aq\x02K\x01sX\x01\x00\x00\x00bq\x03K\x02s.",
    ];
    for data in streams {
        let tree = tree(data);
        tree.check().expect("a well-formed tree");
        assert_ne!(batches(&tree), [], "{data:?} keeps its batches");
        let written = PickleWriter::write(&tree, None).expect("the tree writes");
        assert_eq!(written, data, "{data:?}");
    }
}

/// A list or dict made with items that lead back to it is made inside
/// them, so the writer drops what it pushed and takes it from the memo, as
/// it does a tuple. Each written pickle loads in CPython 3.13 as one whose
/// `root[k][k] is root`, as the pickle read does.
#[test]
fn a_container_made_with_items_that_lead_back_to_it_is_written_once() {
    let cases: [(&[u8], &[u8]); 4] = [
        (
            b"\x80\x02]q\x000(h\x00lq\x01h\x00h\x01a0.",
            b"\x80\x02(]q\x00(h\x00lq\x01a1h\x01.",
        ),
        (
            b"\x80\x02}q\x000(X\x01\x00\x00\x00kq\x01h\x00dq\x02h\x00h\x01h\x02s0.",
            b"\x80\x02(X\x01\x00\x00\x00kq\x00}q\x01h\x00(h\x00h\x01dq\x02s1h\x02.",
        ),
        (
            b"(lp0\n0(g0\nlp1\ng0\ng1\na0.",
            b"((lp0\n(g0\nlp1\na00g1\n.",
        ),
        (
            b"(dp0\n0(Vk\np1\ng0\ndp2\ng0\ng1\ng2\ns0.",
            b"(Vk\np0\n(dp1\ng0\n(g0\ng1\ndp2\ns000g2\n.",
        ),
    ];
    for (read, expected) in cases {
        let written = PickleWriter::write(&tree(read), None).expect("the tree writes");
        assert_eq!(written, expected, "{read:?}");
        // What it writes reads as the same graph, and writes the same.
        let again = PickleWriter::write(&tree(&written), None).expect("the tree writes");
        assert_eq!(again, written, "{read:?}");
    }
}

/// Batch counts past `usize` count nothing: the writer adds the items as
/// CPython would.
#[test]
fn batches_whose_counts_overflow_are_written_as_cpython_writes() {
    let mut graph = uast_pickle::PickleGraph::new();
    let items = vec![graph.int(1), graph.int(2), graph.int(3)];
    let list = graph.holding(PickleNode::List, items);
    let huge = format!("[{}] [4] 1", usize::MAX);
    graph.set_attribute(list, "batches", uast_core::AttributeValue::Text(huge));
    let protocol = uast_pickle::Protocol::new(2).unwrap();
    let tree = graph.into_tree(list, protocol).expect("a tree");
    let written = PickleWriter::write(&tree, None).expect("the tree writes");
    assert_eq!(written, b"\x80\x02]q\x00(K\x01K\x02K\x03e.");
}

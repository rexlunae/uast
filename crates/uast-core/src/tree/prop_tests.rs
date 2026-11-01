// Property tests for the tree spine invariants of spec 0001.
//
// These generate randomized trees from scalar seeds and check, over many
// datapoints: construction is always well-formed (INV-1), a finished tree
// holds no holes (PR-2), subtree access visits exactly the recorded extent
// (spec layout), serde JSON round-trip is the identity including unknown
// dialects (G-1/G-2, INV-3), and filling a hole completes the tree while
// leaving the receiver untouched (INV-5/INV-6).

use crate::tree::{AttributeValue, Node, NodeId, NodeType, Span, Tree, TreeBuilder};
use proptest::prelude::*;

/// A deterministic, well-formed `depth`-node chain under a `Root`.
/// Every third value becomes an unknown-dialect opaque node, so dialect
/// opacity is exercised naturally. The innermost node is a leaf (`Token`
/// or an opaque dialect node); outer nodes are `GROUP` or opaque dialect
/// nodes so the chain obeys the leaf/production rules of spec 0001 §5.2.
fn next_u32(state: u32) -> u32 {
    let mut x = state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
}

fn build_forest(depth: u32, seed: u32) -> Tree {
    let mut builder = TreeBuilder::new();
    let mut state = seed + 0x9E37_79B9u32;
    let mut prev: Option<NodeId> = None;
    // Innermost node: a leaf. Dialects 1..7 are registry-unassigned
    // (opaque to consumers); dialect 0 is core and must never be minted
    // here, or we would accidentally build real core nodes like Barrier.
    if depth > 0 {
        state = next_u32(state);
        let v: u16 = (state & 0xFFFF) as u16;
        let leaf_type = if v.is_multiple_of(3) {
            NodeType::dialect(
                crate::DialectId::from_registry_id(1 + (v % 7) as u8),
                ((v as u32) >> 8) as u8,
            )
        } else {
            NodeType::TOKEN
        };
        let attrs = vec![("seed".to_string(), AttributeValue::Integer(v as i64))];
        prev = Some(
            builder
                .push_leaf(leaf_type, Span::EMPTY, attrs)
                .expect("leaf"),
        );
    }
    // Outer nodes: interior `GROUP` nodes (or opaque dialect nodes).
    for _ in 1..depth {
        state = next_u32(state);
        let v: u16 = (state & 0xFFFF) as u16;
        let interior = if v.is_multiple_of(3) {
            NodeType::dialect(
                crate::DialectId::from_registry_id(1 + (v % 7) as u8),
                ((v as u32) >> 8) as u8,
            )
        } else {
            NodeType::GROUP
        };
        let child = prev.expect("an interior node has a leaf/inner child");
        let attrs = vec![("seed".to_string(), AttributeValue::Integer(v as i64))];
        prev = Some(
            builder
                .push(interior, Span::EMPTY, attrs, &[child])
                .expect("interior node"),
        );
    }
    let root: NodeId;
    if let Some(body) = prev {
        root = builder
            .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[body])
            .expect("root");
    } else {
        let body = builder
            .push_leaf(NodeType::GROUP, Span::EMPTY, Vec::new())
            .expect("empty body");
        root = builder
            .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[body])
            .expect("root");
    }
    builder.finish(root).expect("well-formed")
}

/// A `Root`-wrapped `Token` with a seed attribute, for filling holes.
fn wrapped_token(seed: u32) -> Tree {
    let mut builder = TreeBuilder::new();
    let token = builder
        .push_leaf(
            NodeType::TOKEN,
            Span::EMPTY,
            vec![("seed".to_string(), AttributeValue::Integer(seed as i64))],
        )
        .expect("token");
    let root = builder
        .push(NodeType::ROOT, Span::EMPTY, Vec::new(), &[token])
        .expect("root");
    builder.finish(root).expect("wrapped token")
}

/// Builds `root -> sentence -> [word, hole(expect Token), period]`.
fn sentence_with_hole() -> (Tree, NodeId) {
    let mut builder = TreeBuilder::new();
    let word = builder
        .push_leaf(
            NodeType::TOKEN,
            Span::new(0, 5).expect("word span"),
            vec![("kind".to_string(), AttributeValue::Text("word".to_string()))],
        )
        .expect("word");
    let hole = builder
        .push_leaf(
            NodeType::HOLE,
            Span::EMPTY,
            vec![(
                "expect".to_string(),
                AttributeValue::Text("Token".to_string()),
            )],
        )
        .expect("hole");
    let period = builder
        .push_leaf(
            NodeType::TOKEN,
            Span::new(5, 6).expect("period span"),
            vec![(
                "kind".to_string(),
                AttributeValue::Text("symbol".to_string()),
            )],
        )
        .expect("period");
    let sentence = builder
        .push(
            NodeType::SENTENCE,
            Span::new(0, 6).expect("sentence span"),
            Vec::new(),
            &[word, hole, period],
        )
        .expect("sentence");
    let root = builder
        .push(
            NodeType::ROOT,
            Span::new(0, 6).expect("root span"),
            Vec::new(),
            &[sentence],
        )
        .expect("root");
    (builder.finish(root).expect("well-formed"), hole)
}

/// Builds a deliberately arbitrary arena: random node types, spans,
/// attributes, and child identifiers (possibly out of range, repeated, or
/// cyclic), plus a random root. This is for testing that `check` is total
/// — it must never panic, only return `Ok` (for genuinely well-formed
/// arenas) or `Err`.
fn arbitrary_arena(count: u32, seed: u32) -> (Vec<Node>, NodeId) {
    let mut nodes: Vec<Node> = Vec::new();
    let mut state = seed + 0x9E37_79B9u32;
    let mut n = 0u32;
    while n < count {
        n += 1;
        state = next_u32(state);
        let v: u32 = state;
        let node_type = match v % 3 {
            0 => NodeType::TOKEN,
            1 => NodeType::GROUP,
            _ => NodeType::dialect(
                crate::DialectId::from_registry_id(1 + (v % 7) as u8),
                ((v as u16) >> 8) as u8,
            ),
        };
        let start = (v % 40) as u64;
        let end = start + (v % 16) as u64;
        let span = Span::new(start, end).unwrap_or(Span::EMPTY);
        let child_count = (v >> 16) % 4;
        let mut children: Vec<NodeId> = Vec::new();
        let mut j = 0u32;
        while j < child_count {
            j += 1;
            state = next_u32(state);
            // span the arena plus out-of-range ids so check() sees them
            let max_id: u32 = if count == 0 { 1 } else { count + (state % 8) };
            children.push(NodeId::new(state % max_id));
        }
        let size = 1u32 + (v % 8);
        nodes.push(Node {
            node_type,
            span,
            attributes: vec![("seed".to_string(), AttributeValue::Integer(v as i64))],
            children,
            subtree_size: size,
        });
    }
    let root_index: u32 = if count == 0 { 0 } else { seed % count };
    (nodes, NodeId::new(root_index))
}

proptest! {
    #[test]
    fn check_is_total_over_arbitrary_arenas(count in 0u32..24, seed in 0u32..16536) {
        let (nodes, root) = arbitrary_arena(count, seed);
        // from_parts is internal but reachable from this crate module.
        let tree = Tree::from_parts(nodes, root);
        // The spine must never panic; it returns Ok or a coded error.
        if tree.check().is_ok() {
            // genuinely well formed: pre-order covers the arena exactly
            let ids = tree.pre_order_ids();
            prop_assert_eq!(ids.len() as u32, tree.node(tree.root()).subtree_size);
        }
    }

    #[test]
    fn constructed_trees_are_well_formed_and_round_trip(depth in 0u32..64, seed in 0u32..16536) {
        let tree = build_forest(depth, seed);
        // INV-1 / PR-1..PR-4
        tree.check().expect("constructed tree is well formed");
        // PR-2: no holes in a finished tree
        prop_assert!(tree.is_finished());
        // G-1 / INV-3: serde round trip is the identity
        let json = serde_json::to_string(&tree).expect("serialize tree");
        let decoded = serde_json::from_str::<Tree>(&json).expect("deserialize tree");
        prop_assert_eq!(decoded.clone(), tree.clone());
        decoded.check().expect("round-tripped tree is well formed");
        // pre-order covers exactly the arena
        prop_assert_eq!(tree.pre_order_ids().len() as u32, tree.node(tree.root()).subtree_size);
        let expected: u32 = depth + 1 + (if depth == 0 { 1 } else { 0 });
        prop_assert_eq!(tree.pre_order_ids().len() as u32, expected);
    }

    #[test]
    fn every_subtree_visits_exactly_its_extent(id in 0u32..128, depth in 0u32..64, seed in 0u32..16536) {
        let tree = build_forest(depth, seed);
        let count = tree.pre_order_ids().len();
        if (id as usize) < count {
            let node_id = NodeId::new(id);
            let ids = tree.subtree_ids(node_id);
            prop_assert_eq!(ids.len() as u32, tree.node(node_id).subtree_size);
            prop_assert_eq!(ids[0], node_id);
            for &subtree_id in &ids {
                let _ = tree.try_node(subtree_id).expect("subtree id in bounds");
            }
        }
    }

    #[test]
    fn filling_the_hole_completes_and_preserves_the_receiver(seed in 0u32..16536) {
        let (tree, hole) = sentence_with_hole();
        let replacement = wrapped_token(seed);
        let refilled = tree
            .fill_hole(hole, &replacement)
            .expect("fill a Token into a Token slot");
        refilled.check().expect("filled tree is well formed");
        prop_assert!(refilled.is_finished());
        // one node swapped: the hole is gone, the token body is in
        prop_assert_eq!(refilled.pre_order_ids().len() as u32, tree.pre_order_ids().len() as u32);
        // INV-6: the receiver is untouched
        prop_assert!(!tree.is_finished());
        prop_assert!(tree.holes().contains(&hole));
    }
}

//! Cycles the collector frees, whatever kind of value they run through.

mod common;
use common::{run, watched_after};

/// A tree of objects that refer to each other, and the ways a program
/// ties one more value into it (`t_<name>(root)`).
const SHAPES: &str = include_str!("cycles/shapes.py");

/// How many values are still watched after `count` trees were made, each
/// tied up by `shape` and let go.
fn watched(shape: &str, count: usize) -> usize {
    let class = if shape == "super" { "Sub" } else { "Node" };
    watched_after(&format!(
        "{SHAPES}\nfor _ in range({count}):\n    t_{shape}(tree({class}))\n"
    ))
}

/// The shapes whose trees are not freed yet. A generator that has not
/// finished keeps what its body holds on a stack of its own, where the
/// collector cannot count it (`chain` is one); an abstract class made for
/// each tree is kept by its abstract methods.
const KEPT: &[&str] = &["gen_stored", "chain", "try_finally_gen", "abc"];

/// Every tree is freed once it is let go: what is watched after many of
/// them is what is watched after a few.
#[test]
fn a_tree_let_go_is_freed_whatever_it_was_tied_up_with() {
    let shapes: Vec<&str> = SHAPES
        .lines()
        .filter_map(|line| line.strip_prefix("def t_")?.split('(').next())
        .collect();
    assert!(shapes.len() > 50, "{shapes:?}");
    let mut kept = vec![];
    for shape in shapes {
        if watched(shape, 60) > watched(shape, 3) {
            kept.push(shape);
        }
    }
    assert_eq!(kept, KEPT);
}

/// A tree the program still holds is whole after collections, whatever it
/// was tied up with: the collector frees only what nothing reaches.
#[test]
fn a_tree_still_held_is_left_whole() {
    let out = run(&format!(
        r#"{SHAPES}
held = []
for name, shape in sorted(globals().items()):
    if name.startswith("t_"):
        root = tree(Sub if name == "t_super" else Node)
        size = sum(1 for _ in root.walk())
        shape(root)
        held.append((root, size))
        for _ in range(20):
            shape(tree(Sub if name == "t_super" else Node))
gc.collect()
gc.collect()
print(len(held), all(sum(1 for _ in root.walk()) == size for root, size in held))
print(all(n.outer is c and c.outer is root for root, _ in held for c in root.inner for n in c.inner))
"#
    ));
    assert_eq!(out, "54 True\nTrue\n");
}

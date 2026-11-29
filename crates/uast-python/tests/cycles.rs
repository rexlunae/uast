//! Cycles the collector frees, whatever kind of value they run through.

mod common;
use common::{builtin_freed_after_discard, run, watched_after};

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

/// The shapes whose trees are not freed yet. An abstract base keeps every
/// class derived from it (`abc`), and with it the tree a derived class's
/// method closes over. A generator stopped part way keeps what its body
/// is in the middle of on a stack of its own, where the collector cannot
/// count it: the exception whose handler it stopped in (`gen_handling`),
/// which reaches the tree here. What a loop it stopped in has yet to go
/// through, and the variables of the turn it stopped in, are kept by the
/// generator itself and are counted.
const KEPT: &[&str] = &["abc", "gen_handling"];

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

/// Python's `object` and `tuple`, whose `__new__` is bound to them, are
/// freed with the interpreter, whether or not the program reached them.
#[test]
fn a_type_bound_to_its_own_new_is_freed_with_its_interpreter() {
    for name in ["object", "tuple"] {
        assert!(builtin_freed_after_discard("x = 1\n", name), "{name}");
        let source = format!("x = {name}.__new__.__self__\nclass C({name}):\n    pass\n");
        assert!(builtin_freed_after_discard(&source, name), "{name}");
    }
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
    assert_eq!(out, "82 True\nTrue\n");
}

/// An iterator over matches that has no more of them lets go of what it
/// searched, though the program keeps the iterator: each one kept is
/// then one value watched, and no more. One that is part way keeps what
/// it searches, and all that reaches.
#[test]
fn a_spent_finditer_lets_go_of_what_it_searched() {
    let kept = |count: usize, read: &str| {
        watched_after(&format!(
            "{SHAPES}\nclass Buffer(bytearray): pass\nkept = []\nfor _ in range({count}):\n    \
             held = Buffer(b'aa')\n    held.root = tree(Node)\n    \
             kept.append(re.finditer(b'a', held))\n    {read}\ndel held\n"
        ))
    };
    let each = |read: &str| (kept(60, read) - kept(3, read)) / 57;
    assert_eq!(each("list(kept[-1])"), 1);
    assert_eq!(each("[next(kept[-1], 0) for _ in range(3)]"), 1);
    assert!(each("next(kept[-1])") > 5);
}

/// Generators stopped part way (in a loop, giving another's values, in a
/// handler, not yet started) go on where they stopped after collections,
/// with what only the variable of a loop's turn held, and a closure made
/// in one that was itself let go still reads what the generator's body
/// held.
#[test]
fn a_stopped_generator_goes_on_after_collections() {
    let out = run(include_str!("cycles/stopped.py"));
    assert_eq!(out, "120\n780 40\n780\n780\n120\n40\n40 ['end', 'end']\n");
}

/// A program that keeps a lot and then builds one piece after another,
/// letting each go, has the pieces freed by collections of what it made
/// lately, which run more often than those of everything it keeps.
#[test]
fn what_was_made_lately_is_collected_more_often_than_everything() {
    let out = run(include_str!("cycles/steady.py"));
    assert_eq!(out, "131160 True True\n");
}

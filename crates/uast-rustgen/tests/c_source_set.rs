//! C files can be handed to the compiler one at a time, parsed when asked
//! for and dropped after, with the same result as holding every tree.
use uast_core::{Emitted, MappingError, NodeType, SourceLanguage, Tree, structural};
use uast_rustgen::{CSource, CSourceSet, Error};
use uast_treesitter::{KindMapper, group, parse_with};

struct Lossless;
impl KindMapper for Lossless {
    fn map(&self, node: tree_sitter::Node<'_>, _: &str) -> Result<Emitted, MappingError> {
        if node.parent().is_none() {
            structural(NodeType::MODULE, vec![])
        } else {
            group(node.kind())
        }
    }
}

fn parse(source: &str) -> Tree {
    let dialect: SourceLanguage = "code:c".parse().expect("dialect");
    parse_with(tree_sitter_c::LANGUAGE.into(), &dialect, &Lossless, source).expect("parses")
}

/// Holds source text only; each file is parsed when visited and its tree
/// dropped when the visit returns.
struct OnDemand<'a> {
    files: &'a [(&'a str, &'a str)],
    visits: Vec<usize>,
}
impl CSourceSet for OnDemand<'_> {
    fn len(&self) -> usize {
        self.files.len()
    }
    fn visit(
        &mut self,
        index: usize,
        visit: &mut dyn FnMut(&CSource<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        // Forward only, like a set that reads ahead: each pass starts at
        // file 0 and goes in order.
        let expected = match self.visits.last() {
            Some(&last) if last + 1 < self.files.len() => last + 1,
            _ => 0,
        };
        if index != expected {
            return Err(Error::Input(format!("asked for file {index} out of order")));
        }
        self.visits.push(index);
        let (path, source) = self.files[index];
        let tree = parse(source);
        visit(&CSource {
            path,
            source,
            tree: &tree,
            constants: &[],
        })
    }
}

const PROGRAM: [(&str, &str); 3] = [
    (
        "counter.c",
        "int count = 0;\nint *where(void) { return &count; }\n",
    ),
    (
        "step.c",
        "extern int count;\nint *where(void);\nint step(int by) { *where() += by; return count; }\n",
    ),
    (
        "main.c",
        "int step(int);\nint main(void) { step(2); return step(3) - 5; }\n",
    ),
];

#[test]
fn files_parsed_on_demand_compile_as_if_held() {
    let trees: Vec<Tree> = PROGRAM.iter().map(|(_, s)| parse(s)).collect();
    let held: Vec<CSource<'_>> = PROGRAM
        .iter()
        .zip(&trees)
        .map(|((path, source), tree)| CSource {
            path,
            source,
            tree,
            constants: &[],
        })
        .collect();
    let expected = uast_rustgen::compile_c_files(&held, "counter").unwrap();
    let mut set = OnDemand {
        files: &PROGRAM,
        visits: vec![],
    };
    let rendered = uast_rustgen::compile_c_set_files(&mut set, "counter").unwrap();
    assert_eq!(rendered, expected);
    // Every pass visits every file in order.
    assert!(set.visits.len() >= 2 * PROGRAM.len());
    for pass in set.visits.chunks(PROGRAM.len()) {
        assert_eq!(pass, [0, 1, 2]);
    }
}

#[test]
fn an_error_is_located_by_visiting_its_file_again() {
    let files = [
        ("a.c", "int f(void) { return 1; }\n"),
        (
            "x.c",
            "extern int missing;\nint g(void) { return missing; }\n",
        ),
    ];
    let mut set = OnDemand {
        files: &files,
        visits: vec![],
    };
    let error = uast_rustgen::compile_c_set_files(&mut set, "x")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(
            "x.c:2:22: uses the global `missing`, which the input declares but does not define"
        ),
        "{error}"
    );
}

#[test]
fn an_error_in_a_middle_file_is_located_by_an_ordered_pass() {
    let files = [
        ("a.c", "int f(void) { return 1; }\n"),
        ("u.c", "int g(int);\nint h(void) { return g(1); }\n"),
        ("z.c", "int z(void) { return 2; }\n"),
    ];
    let mut set = OnDemand {
        files: &files,
        visits: vec![],
    };
    let error = uast_rustgen::compile_c_set_files(&mut set, "u")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("u.c:2:22: calls `g`, which the input declares but does not define"),
        "{error}"
    );
}

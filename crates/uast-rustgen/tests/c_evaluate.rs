//! C lowered to the semantic layer runs in the evaluator as the C
//! compiler's build of the same source runs: each program's `main` gives
//! the same value under both.
use std::{fs, path::Path, process::Command};
use uast_core::{Emitted, MappingError, NodeType, SourceLanguage, Span, Tree, structural};
use uast_rustgen::CSource;
use uast_semantic::{Expression, ExpressionKind, Statement};
use uast_treesitter::{KindMapper, group, parse_with};

/// Keeps every grammar kind, as the C frontend expects.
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

/// What `main` returns when the evaluator runs `source`.
fn evaluated(source: &str) -> i128 {
    let dialect: SourceLanguage = "code:c".parse().expect("dialect");
    let tree: Tree =
        parse_with(tree_sitter_c::LANGUAGE.into(), &dialect, &Lossless, source).expect("parses");
    let mut files = [CSource {
        path: "main.c",
        source,
        tree: &tree,
        constants: &[],
    }];
    let (mut program, entry) = uast_rustgen::lower_c_set(files.as_mut_slice()).expect("lowers");
    let entry = entry.expect("defines main");
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: Expression::new(
            ExpressionKind::Call {
                function: entry,
                arguments: vec![],
            },
            Span::EMPTY,
        ),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    let module = interpreter
        .run(program)
        .unwrap_or_else(|e| panic!("runs: {:?}", e.value));
    let uast_eval::Value::Map(map) = module else {
        panic!("a module");
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => n,
        other => panic!("main gave {other:?}"),
    }
}

/// The exit status of `source` built by the C compiler.
fn compiled(name: &str, source: &str) -> i32 {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-rustgen-c-evaluate")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.c"), source).unwrap();
    let built = Command::new("cc")
        .arg("main.c")
        .arg("-o")
        .arg("main")
        .current_dir(&dir)
        .output()
        .expect("cc runs");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("main")).output().unwrap();
    ran.status.code().expect("exits")
}

/// Runs `source` both ways; `main` returns a value in 0..=255 so the exit
/// status holds all of it.
fn same(name: &str, source: &str) {
    let expected = compiled(name, source);
    assert_eq!(evaluated(source), i128::from(expected), "{name}");
}

#[test]
fn fixed_width_arithmetic_wraps_and_divides_toward_zero() {
    same(
        "arithmetic",
        "int main(void) {\n\
           unsigned char c = 250; c = c + 10;\n\
           signed char s = 127; s = s + 1;\n\
           unsigned int u = 0; u = u - 1;\n\
           int q = -7 / 2; int r = -7 % 2;\n\
           unsigned int h = 2166136261u;\n\
           for (int i = 0; i < 5; i++) { h ^= (unsigned)i; h *= 16777619u; }\n\
           return (c + (s == -128) + (u == 4294967295u) + (q == -3) + (r == -1) + (h >> 24)) & 255;\n\
         }\n",
    );
}

#[test]
fn records_copy_as_values() {
    same(
        "records",
        "struct P { int x; int y; };\n\
         struct P moved(struct P p) { p.x += 10; return p; }\n\
         int main(void) {\n\
           struct P a = {1, 2};\n\
           struct P b = a;\n\
           b.x = 5;\n\
           struct P c = moved(a);\n\
           return a.x + b.x * 2 + c.x * 4 + c.y;\n\
         }\n",
    );
}

#[test]
fn pointers_reach_locals_globals_and_array_elements() {
    same(
        "pointers",
        "int g = 3;\n\
         int table[4] = {1, 2, 3, 4};\n\
         int *gp = &g;\n\
         void bump(int *p) { *p += 1; }\n\
         int sum(int *p, int n) { int s = 0; for (int i = 0; i < n; i++) s += p[i]; return s; }\n\
         int main(void) {\n\
           int local = 7;\n\
           bump(&local);\n\
           bump(gp);\n\
           int *t = table;\n\
           t[2] = 30;\n\
           return local + g * 10 + sum(table, 4);\n\
         }\n",
    );
}

#[test]
fn strings_unions_and_recursion() {
    same(
        "strings",
        "union U { unsigned int word; unsigned char bytes[4]; };\n\
         unsigned long length(const char *s) { unsigned long n = 0; while (s[n]) n++; return n; }\n\
         int fib(int n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }\n\
         int main(void) {\n\
           union U u; u.word = 0x01020304u;\n\
           return (int)length(\"hello, world\") + u.bytes[0] + fib(10);\n\
         }\n",
    );
}

#[test]
fn nested_records_arrays_and_member_pointers() {
    same(
        "nested",
        "struct Point { int x, y; };\n\
         struct Shape { struct Point corners[3]; int id; };\n\
         struct Shape shapes[2] = { { { {1, 2}, {3, 4}, {5, 6} }, 7 }, { { {0} }, 8 } };\n\
         struct Point *first = &shapes[0].corners[0];\n\
         int grid[3][4];\n\
         void shift(struct Shape *s, int by) { for (int i = 0; i < 3; i++) s->corners[i].x += by; }\n\
         int main(void) {\n\
           struct Shape copy = shapes[0];\n\
           shift(&shapes[0], 100);\n\
           for (int r = 0; r < 3; r++) for (int c = 0; c < 4; c++) grid[r][c] = r * c;\n\
           int neg = -20; int shifted = neg >> 2;\n\
           unsigned big = 3000000000u;\n\
           return (copy.corners[2].x + first->x + shapes[1].id + grid[2][3] + shifted\n\
                   + (big > 5u) + (sizeof(struct Shape) == 28)) & 255;\n\
         }\n",
    );
}

/// A program whose pointers the semantic layer makes references runs in
/// the evaluator as the C compiler's build does: a reference there is the
/// address of what it reaches.
#[test]
fn references_reach_the_callers_variables() {
    same("references", include_str!("c/references.c"));
    same(
        "reference_fallbacks",
        include_str!("c/reference_fallbacks.c"),
    );
}

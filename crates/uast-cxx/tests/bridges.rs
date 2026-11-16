//! C++ that includes the header a cxx bridge would have been generated
//! as, which nothing writes: the bridge's items are declared from the Rust
//! file itself.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use uast_core::Span;
use uast_preprocessor::{Config, Files, preprocess};
use uast_semantic::bridge::Bridge;
use uast_semantic::{Expression, ExpressionKind, Statement};

/// Files in memory, whose Rust files' bridges are read with uast-rust.
struct Tree {
    files: HashMap<PathBuf, String>,
    bridges: HashMap<PathBuf, Rc<[Bridge]>>,
}

impl Files for Tree {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.files.get(path).map(|s| s.as_bytes().to_vec()))
    }

    fn bridge_headers(
        &mut self,
        source: &Path,
        bytes: &[u8],
    ) -> std::io::Result<Option<Vec<String>>> {
        let text = String::from_utf8_lossy(bytes);
        let bridges =
            uast_rust::bridges(&text).map_err(|e| std::io::Error::other(e.to_string()))?;
        if bridges.is_empty() {
            return Ok(None);
        }
        let mut headers = vec!["rust/cxx.h".to_string()];
        for b in &bridges {
            headers.extend(b.includes.iter().map(|i| i.file.clone()));
        }
        self.bridges.insert(source.to_path_buf(), Rc::from(bridges));
        Ok(Some(headers))
    }
}

/// What `main` of `main.cc` among `files` gives.
fn run(files: &[(&str, &str)]) -> Result<i128, String> {
    let mut tree = Tree {
        files: files
            .iter()
            .map(|(p, s)| (PathBuf::from(p), s.to_string()))
            .collect(),
        bridges: HashMap::new(),
    };
    let config = Config {
        cplusplus: true,
        include_dirs: vec![PathBuf::from("")],
        ..Default::default()
    };
    let preprocessed =
        preprocess(Path::new("main.cc"), &config, &mut tree).map_err(|e| e.to_string())?;
    let unit = uast_cxx::parse_bridged(&preprocessed, &tree.bridges);
    if !unit.errors.is_empty() {
        return Err(format!("{:?}", unit.errors));
    }
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower(&mut sema, "main").map_err(|e| e.to_string())?;
    let mut program = lowered.program;
    program
        .check()
        .map_err(|e| format!("does not check: {e:?}"))?;
    program.body.push(Statement::Let {
        name: "result".into(),
        value_type: None,
        value: Expression::new(
            ExpressionKind::Call {
                function: lowered.entry,
                arguments: vec![],
            },
            Span::EMPTY,
        ),
        span: Span::EMPTY,
    });
    let mut interpreter = uast_eval::Interpreter::new(uast_eval::BareHost);
    let module = interpreter
        .run(program)
        .map_err(|e| format!("runs: {:?}", e.value))?;
    let uast_eval::Value::Map(map) = module else {
        return Err("not a module".into());
    };
    let result = map.borrow().get_str("result");
    match result {
        Some(uast_eval::Value::Int(n)) => Ok(n),
        other => Err(format!("main gave {other:?}")),
    }
}

const CXX_H: &str = r#"
#pragma once
namespace rust {
inline namespace cxxbridge1 {
class Str { const char *ptr; unsigned long len; public: Str() : ptr(""), len(0) {} };
template <typename T> class Box { T *ptr; };
template <typename T> class Slice { T *ptr; unsigned long len; };
}
}
"#;

const GLUE: &str = r#"
#[cxx::bridge(namespace = "base::glue")]
mod ffi {
    #[derive(Clone)]
    struct Point {
        x: i32,
        #[cxx_name = "weight"]
        y: u8,
    }
    #[repr(u8)]
    enum Shade {
        Light = 3,
        Dark = 9,
    }
    unsafe extern "C++" {
        include!("base/context.h");
        type Context;
    }
    extern "Rust" {
        type Parser;
        fn parse(text: &str, context: &Context) -> Box<Parser>;
        fn count(self: &Parser) -> usize;
        #[namespace = "base::other"]
        fn shift(p: Point, bytes: &[u8]) -> Point;
    }
}
"#;

/// The records and enumerations a bridge shares are declared as C++
/// reads them, in their namespaces, with the names C++ gives their
/// members; its functions and opaque types are declared, with cxx's
/// types, for the calls that name them.
#[test]
fn a_bridge_header_is_declared_from_its_rust_file() {
    let main = r#"
#include "base/glue.rs.h"
int main() {
    base::glue::Point p{4, 200};
    static_assert(sizeof(base::glue::Shade) == 1);
    using Parsed = decltype(base::glue::parse(::rust::Str(), *(const base::glue::Context *)nullptr));
    using Counted = decltype(((const base::glue::Parser *)nullptr)->count());
    using Shifted = decltype(base::other::shift(base::glue::Point{}, ::rust::Slice<const unsigned char>()));
    Shifted q = p;
    return q.x + q.weight + static_cast<int>(base::glue::Shade::Dark) + sizeof(Parsed) + sizeof(Counted) * 2 + sizeof(Shifted) * 4;
}
"#;
    let got = run(&[
        ("main.cc", main),
        ("base/glue.rs", GLUE),
        (
            "base/context.h",
            "#pragma once\nnamespace base::glue { struct Context; }\n",
        ),
        ("rust/cxx.h", CXX_H),
    ]);
    // 4 + 200 + 9, rust::Box 8, size_t 8, Point 8.
    assert_eq!(got, Ok(4 + 200 + 9 + 8 + 16 + 32));
}

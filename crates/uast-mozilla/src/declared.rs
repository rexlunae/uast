use crate::moz_build::{
    assignment, build_module, literal_list, open_ended, strings, strip_comment,
};
use crate::resolve::join;
use crate::source_kind::{Kind, classify};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What one `moz.build` declares outright.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declared {
    /// The directory's path from the root, with `/`, and no trailing slash
    /// (empty at the root).
    pub directory: String,
    /// The targets it defines, by name, as the template call that made each.
    pub targets: BTreeMap<String, String>,
    /// The sources and public headers it lists, relative to the root.
    pub sources: Vec<String>,
    /// The `DIRS` and `TEST_DIRS` it reaches, relative to the root.
    pub dirs: Vec<String>,
    /// The preprocessor definitions `DEFINES` gives as literal lists, as
    /// `NAME` or `NAME=value`.
    pub defines: Vec<String>,
    /// `LOCAL_INCLUDES`, relative to the root.
    pub includes: Vec<String>,
    /// How many of its sources are C or C++.
    pub cpp: usize,
    /// The assignments whose value a static read cannot settle (a variable,
    /// a call, a condition), by name, each once.
    pub dynamic: Vec<String>,
    /// The build's own modules it imports (`mozbuild.*`, `mozpack.*`, ...).
    pub needs: Vec<String>,
    /// Whether it decides its targets, its `DIRS` or its sources while it
    /// runs (an `emitter`, a loop, a function definition).
    pub computed: bool,
}

impl Declared {
    /// Whether the build itself has to run for this file to be known: it
    /// imports the build's Python, or computes what the translation reads.
    pub fn needs_python(&self) -> bool {
        !self.needs.is_empty() || self.computed || !self.dynamic.is_empty()
    }
}

/// Notes `value` as an expression a static read cannot settle.
fn note_dynamic(out: &mut Declared, name: &str, value: &str) {
    let text = value.trim().lines().next().unwrap_or_default().trim();
    if text.is_empty() {
        out.computed = true;
        return;
    }
    let text = if text.len() > 80 {
        format!("{}…", &text[..80])
    } else {
        text.to_string()
    };
    let note = format!("{name} = {text}");
    if !out.dynamic.contains(&note) {
        out.dynamic.push(note);
    }
}

/// Records one statement of a `moz.build`.
fn record(out: &mut Declared, name: &str, value: &str) {
    let itemized = matches!(
        name,
        "SOURCES"
            | "UNIFIED_SOURCES"
            | "HOST_SOURCES"
            | "HOST_UNIFIED_SOURCES"
            | "EXPORTS"
            | "DEFINES"
            | "LOCAL_INCLUDES"
            | "DIRS"
            | "TEST_DIRS"
    );
    if !itemized {
        return;
    }
    if !literal_list(value) {
        note_dynamic(out, name, value);
        return;
    }
    match name {
        "SOURCES" | "UNIFIED_SOURCES" | "HOST_SOURCES" | "HOST_UNIFIED_SOURCES" | "EXPORTS" => {
            for item in strings(value) {
                let path = join(&out.directory, &item);
                if matches!(classify(&path), Kind::Cpp) {
                    out.cpp += 1;
                }
                if !out.sources.contains(&path) {
                    out.sources.push(path);
                }
            }
        }
        "DEFINES" => {
            for item in strings(value) {
                if !out.defines.contains(&item) {
                    out.defines.push(item);
                }
            }
            if value.contains('[') {
                note_dynamic(out, name, value);
            }
        }
        "LOCAL_INCLUDES" => {
            for item in strings(value) {
                let path = join(&out.directory, &item);
                if !out.includes.contains(&path) {
                    out.includes.push(path);
                }
            }
        }
        "DIRS" | "TEST_DIRS" => {
            for item in strings(value) {
                if item == "/" {
                    continue;
                }
                let path = join(&out.directory, &item);
                if !out.dirs.contains(&path) {
                    out.dirs.push(path);
                }
            }
        }
        _ => {}
    }
}

/// The imports a `moz.build` makes of the build's own Python.
fn imports(line: &str) -> Vec<String> {
    let line = strip_comment(line).trim();
    let mut found = vec![];
    if let Some(rest) = line.strip_prefix("from ") {
        let module = rest.split_whitespace().next().unwrap_or_default();
        if build_module(module) {
            let module = module.split('.').next().unwrap_or(module);
            if !found.iter().any(|f: &String| f == module) {
                found.push(module.to_string());
            }
        }
    } else if let Some(rest) = line.strip_prefix("import ") {
        for part in rest.split(',') {
            let module: String = part
                .trim()
                .chars()
                .take_while(|c: &char| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
                .collect();
            if build_module(&module) {
                let module = module.split('.').next().unwrap_or(&module).to_string();
                if !found.contains(&module) {
                    found.push(module);
                }
            }
        }
    }
    found
}

/// Whether `name` is a dictionary the build declares a key of:
/// `DEFINES["X"] = "1"` gives the definition `X=1`.
fn dictionary_key(out: &mut Declared, line: &str) -> bool {
    let Some((table, rest)) = line.split_once('[') else {
        return false;
    };
    if table.trim() != "DEFINES" {
        return false;
    }
    let Some((key, value)) = rest.split_once(']') else {
        return false;
    };
    let Some((_assignment, value)) = value.split_once('=') else {
        return false;
    };
    let key = key.trim().trim_matches('"');
    let value = strip_comment(value).trim().trim_matches(['"', '\'']);
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
    {
        let definition = format!("{key}={value}");
        if !out.defines.iter().any(|d| d.split('=').next() == Some(key)) {
            out.defines.push(definition);
        }
    }
    true
}

/// Reads a statement of a `moz.build` that is not an assignment, for what
/// it declares: the build's modules it imports, the targets it defines, and
/// whether it decides something while it runs.
fn resolved_line(out: &mut Declared, stripped: &str, directory: &str) {
    let _ = directory;
    for module in imports(stripped) {
        if !out.needs.contains(&module) {
            out.needs.push(module);
        }
    }
    if stripped.starts_with('@')
        || stripped.starts_with("def ")
        || stripped.starts_with("for ")
        || stripped.starts_with("while ")
        || stripped.starts_with("if ")
        || stripped.starts_with("with ")
        || stripped.starts_with("try:")
        || stripped.starts_with("class ")
    {
        out.computed = true;
    }
    let Some(open) = stripped.find('(') else {
        return;
    };
    let call = stripped[..open].trim();
    if !stripped.ends_with(')')
        || call.is_empty()
        || call.contains(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        || stripped.starts_with("return")
        || stripped.starts_with("yield")
    {
        return;
    }
    let arguments = stripped[open + 1..stripped.len() - 1].trim();
    let named = arguments
        .split(',')
        .find_map(|part| part.trim().split_once('='))
        .filter(|(key, _)| *key == "name");
    let name = match named {
        Some((_, value)) => value.trim(),
        None => arguments.split(',').next().unwrap_or_default().trim(),
    };
    let name = name.trim_matches('"');
    if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        out.targets
            .insert(name.to_string(), format!("{call}({arguments})"));
    }
}

/// A file split into the statements Python would run: each with its text and
/// whether it is a call of a template (`Library("xul")`) rather than an
/// assignment.
fn statements(text: &str) -> Vec<(String, bool)> {
    let make = |lines: Vec<&str>| -> (String, bool) {
        let text = lines.join("\n");
        let first = strip_comment(lines.first().copied().unwrap_or_default()).trim();
        let called = first
            .split_once('(')
            .map(|(call, _)| {
                let call = call.trim();
                !call.is_empty()
                    && !call.contains(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    && !first.contains('=')
            })
            .unwrap_or(false);
        (text, called)
    };
    let mut out = vec![];
    let mut current: Vec<&str> = vec![];
    let mut open = false;
    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        if line.trim().is_empty() || (indent > 0 && line.trim_start().starts_with('#')) {
            continue;
        }
        if !open && indent == 0 && !current.is_empty() {
            out.push(make(std::mem::take(&mut current)));
        }
        current.push(line);
        open = open_ended(&current.join("\n"));
    }
    if !current.is_empty() {
        out.push(make(current));
    }
    out
}

/// What `text`, a `moz.build` in `directory`, declares.
pub fn declared(directory: &str, text: &str) -> Declared {
    let mut out = Declared {
        directory: directory.to_string(),
        ..Declared::default()
    };
    for (text, called) in statements(text) {
        let first = strip_comment(&text).trim().to_string();
        let keyed = match text.split_once('[') {
            Some((table, rest)) if table.trim() == "DEFINES" => {
                rest.contains(']') && rest.contains('=')
            }
            _ => false,
        };
        if keyed {
            resolved_line(&mut out, &first, directory);
            dictionary_key(&mut out, &first);
            continue;
        }
        resolved_line(&mut out, &first, directory);
        if called {
            continue;
        }
        if let Some((name, _, value)) = assignment(&text) {
            record(&mut out, name, value);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{declared, strings, strip_comment};

    #[test]
    fn a_moz_build_declares_its_target_sources_and_directories() {
        let text = r#"
# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0.

DIRS += [
    "base",
    "tests",
]

UNIFIED_SOURCES += [
    "Foo.cpp",
    "Bar.h",
    "Baz.c",
]

DEFINES["FOO_RELEASE"] = "1"
LOCAL_INCLUDES += [
    "./include",
    "/project",
]

Library("foo")
"#;
        let declared = declared("xpcom/components", text);
        assert_eq!(
            declared.targets.get("foo").map(String::as_str),
            Some("Library(\"foo\")")
        );
        assert!(
            declared
                .sources
                .contains(&"xpcom/components/Foo.cpp".into())
        );
        assert!(declared.sources.contains(&"xpcom/components/Baz.c".into()));
        assert_eq!(declared.cpp, 2);
        assert_eq!(declared.defines, ["FOO_RELEASE=1"]);
        assert!(
            declared
                .includes
                .contains(&"xpcom/components/include".into())
        );
        assert!(declared.includes.contains(&"project".into()));
        assert_eq!(
            declared.dirs,
            ["xpcom/components/base", "xpcom/components/tests"]
        );
        assert!(!declared.computed);
    }

    #[test]
    fn a_computed_list_is_named_rather_than_invented() {
        let text = r#"
SOURCES += [
    f for f in files if f.endswith(".cpp")
]
DIRS += [get_dirs()]
"#;
        let declared = declared("", text);
        assert!(declared.sources.is_empty());
        assert_eq!(declared.dirs.len(), 0);
        assert_eq!(declared.dynamic.len(), 2, "{:?}", declared.dynamic);
        assert!(declared.needs_python());
    }

    #[test]
    fn an_import_of_the_build_is_named() {
        let text = r#"import os, sys
from mozbuild.util import memoize
from collections import defaultdict

Program("app")
"#;
        let declared = declared("", text);
        assert_eq!(declared.needs, ["mozbuild"]);
        assert_eq!(declared.targets.len(), 1);
        assert!(declared.needs_python());
    }

    #[test]
    fn a_multi_line_list_is_read_whole() {
        let text = r#"
SOURCES = [
    "a.c",
    "b.c",
]
"#;
        let declared = declared("d", text);
        assert_eq!(declared.sources, ["d/a.c", "d/b.c"]);
    }

    #[test]
    fn a_comment_inside_a_string_is_part_of_it() {
        assert_eq!(strings(r#"[ "a#b.cc" ] # note"#), ["a#b.cc"]);
        assert_eq!(strip_comment(r#"[ "a#b.cc" ] # note"#), r#"[ "a#b.cc" ] "#);
    }
}

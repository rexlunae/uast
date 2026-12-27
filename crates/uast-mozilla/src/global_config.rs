use crate::backend;
use std::collections::BTreeMap;
use std::path::Path;

/// The flags a configured build sets for every unit of the tree, from the
/// top-level `config/autoconf.mk` the export's directory holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlobalConfig {
    /// The C++ compiler the build was configured with (`CXX`).
    pub compiler: Option<String>,
    /// The C compiler the build was configured with (`CC`).
    pub cc_compiler: Option<String>,
    /// The definitions every unit is compiled with (`DEFINES`).
    pub defines: Vec<String>,
    /// The include directories every unit searches, as written.
    pub include_dirs: Vec<String>,
    /// The flags every language is compiled with (`CPPFLAGS`, `OS_CPPFLAGS`).
    pub flags: Vec<String>,
    /// The flags C++ is compiled with (`COMPUTED_CXXFLAGS` or `CXXFLAGS`).
    pub flags_cpp: Vec<String>,
    /// The flags C is compiled with (`COMPUTED_CFLAGS` or `CFLAGS`).
    pub flags_c: Vec<String>,
}

impl GlobalConfig {
    /// The top-level configured flags of the build in `build_dir` of `root`,
    /// if the export holds them. The object directory's own
    /// `config/autoconf.mk` is preferred over the checkout's.
    pub fn read(root: &Path, build_dir: &str) -> Option<Self> {
        let candidates = [
            root.join(build_dir).join("config/autoconf.mk"),
            root.join("config/autoconf.mk"),
        ];
        let text = candidates
            .into_iter()
            .find(|path| path.is_file())
            .and_then(|path| std::fs::read_to_string(path).ok())?;
        Some(Self::parse(&text))
    }

    /// The global flags `text`, a make fragment, sets.
    pub fn parse(text: &str) -> Self {
        let variables = variables(text);
        let list = |name: &str| -> Vec<String> { variables.get(name).cloned().unwrap_or_default() };
        let first = |name: &str| -> Option<String> { list(name).into_iter().next() };
        let mut flags = list("CPPFLAGS");
        flags.extend(list("OS_CPPFLAGS"));
        flags.extend(list("MOZ_CPPFLAGS"));
        let flags_cpp = if variables.contains_key("COMPUTED_CXXFLAGS") {
            list("COMPUTED_CXXFLAGS")
        } else {
            let mut flags = list("CXXFLAGS");
            flags.extend(list("OS_CXXFLAGS"));
            flags
        };
        let flags_c = if variables.contains_key("COMPUTED_CFLAGS") {
            list("COMPUTED_CFLAGS")
        } else {
            let mut flags = list("CFLAGS");
            flags.extend(list("OS_CFLAGS"));
            flags
        };
        let mut include_dirs: Vec<String> = vec![];
        let mut push_dir = |dir: &str| {
            let dir = dir.strip_prefix("-I").unwrap_or(dir);
            let dir = dir.trim_end_matches('/');
            if !dir.is_empty() && !include_dirs.iter().any(|kept| kept == dir) {
                include_dirs.push(dir.to_string());
            }
        };
        for item in list("LOCAL_INCLUDES") {
            push_dir(&item);
        }
        for flag in flags.iter().chain(&flags_cpp).chain(&flags_c) {
            if let Some(dir) = flag.strip_prefix("-I")
                && !dir.is_empty()
            {
                push_dir(dir);
            }
        }
        Self {
            compiler: first("CXX"),
            cc_compiler: first("CC"),
            defines: list("DEFINES"),
            include_dirs,
            flags,
            flags_cpp,
            flags_c,
        }
    }
}

/// Every variable a make fragment assigns, with its own variables expanded
/// as make expands them and `:=`/`::=` replacing while `+=` appends.
fn variables(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut own: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut logical = String::new();
    for line in text.lines() {
        let trimmed = line.trim_end();
        let continued = trimmed.ends_with('\\');
        logical.push_str(trimmed.trim_end_matches('\\'));
        if continued {
            logical.push(' ');
            continue;
        }
        statement(&mut own, &logical);
        logical.clear();
    }
    if !logical.is_empty() {
        statement(&mut own, &logical);
    }
    own
}

/// One assignment of a make fragment, recorded in `own`.
fn statement(own: &mut BTreeMap<String, Vec<String>>, line: &str) {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') || line.starts_with("include ") {
        return;
    }
    let mut found = None;
    for operator in [":=", "::=", "+=", "?=", "="] {
        let Some((name, value)) = line.split_once(operator) else {
            continue;
        };
        let name = name.trim_end();
        if name.is_empty()
            || name.contains(char::is_whitespace)
            || name.contains('/')
            || name.contains(':')
        {
            return;
        }
        let replaces = matches!(operator, "=" | ":=" | "::=");
        found = Some((name.to_string(), replaces, operator == "+=", value.trim()));
        break;
    }
    let Some((name, replaces, appends, value)) = found else {
        return;
    };
    let mut items = vec![];
    for word in value.split_whitespace() {
        match expand(word, own) {
            Some(text) => items.extend(text.split_whitespace().map(str::to_string)),
            None => items.push(word.to_string()),
        }
    }
    if replaces {
        own.insert(name, items);
    } else if appends {
        own.entry(name).or_default().extend(items);
    } else {
        own.entry(name).or_insert(items);
    }
}

/// `word` with the fragment's own variables substituted; `None` when it
/// names a variable the fragment does not set.
fn expand(word: &str, own: &BTreeMap<String, Vec<String>>) -> Option<String> {
    let mut out = String::new();
    let mut rest = word;
    while let Some(at) = rest.find("$(") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let end = after.find(')')?;
        out.push_str(&own.get(&after[..end])?.join(" "));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    (!out.contains("${")).then_some(out)
}

/// Resolve a global include directory the build writes to a path from the
/// source root.
pub fn global_tree_path(directory: &str) -> Option<String> {
    backend::tree_path("", directory)
}

#[cfg(test)]
mod tests {
    use super::GlobalConfig;

    #[test]
    fn global_configured_flags_are_read_from_autoconf_make() {
        let config = GlobalConfig::parse(
            "CXX = clang++\n\
             DEFINES += -DMOZ_BUILD=1 -DMOZILLA_INTERNAL_API\n\
             OS_CPPFLAGS += -include mozilla-config.h\n\
             COMPUTED_CXXFLAGS += -fno-rtti -I$(DEPTH)/dist/include\n",
        );
        assert_eq!(config.compiler.as_deref(), Some("clang++"));
        assert_eq!(config.defines, ["-DMOZ_BUILD=1", "-DMOZILLA_INTERNAL_API"]);
        assert_eq!(config.flags, ["-include", "mozilla-config.h"]);
        assert_eq!(config.flags_cpp, ["-fno-rtti", "-I$(DEPTH)/dist/include"]);
        assert_eq!(config.include_dirs, ["$(DEPTH)/dist/include"]);
    }
}

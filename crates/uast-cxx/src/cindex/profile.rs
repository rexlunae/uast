//! What clang 24 predefines for x86-64 Linux, and how it answers the
//! `__has_*` queries headers ask: the compiler a unit read through
//! [`super::Invocation`] is read as if built with.

use std::collections::HashMap;

use super::{Flags, X86Feature};

/// The macros predefined for `-std=c++20` with no other flags, as
/// `clang -dM -E` lists them.
const CXX20: &str = include_str!("clang_x86_64_linux.defines");

/// Each `__has_*` query headers are known to ask, with clang's answer.
const QUERIES: &str = include_str!("clang_queries.txt");

/// How each other standard changes [`CXX20`], as libclang 24 shows it.
const STANDARDS: &str = include_str!("clang_standards.txt");

/// What `-std=c++<version>` (`98`, `1z`, ...) takes away from and sets in
/// [`CXX20`].
fn standard(version: &str) -> (Vec<&'static str>, Vec<(&'static str, &'static str)>) {
    let mut gone = vec![];
    let mut set = vec![];
    let mut this = false;
    for line in STANDARDS.lines().filter(|l| !l.starts_with('#')) {
        if let Some(names) = line.strip_prefix("== ") {
            this = names.split(' ').any(|n| n == version);
        } else if this {
            match line.split_once(' ') {
                Some(("-", name)) => gone.push(name),
                Some((_, rest)) => set.push(rest.split_once(' ').unwrap_or((rest, ""))),
                None => {}
            }
        }
    }
    (gone, set)
}

/// The macros clang predefines for these flags, as `NAME=value`.
pub fn predefines(flags: &Flags) -> Vec<String> {
    let mut defines: Vec<(String, String)> = CXX20
        .lines()
        .filter_map(|l| l.strip_prefix("#define "))
        .map(|l| {
            let (n, v) = l.split_once(' ').unwrap_or((l, ""));
            (n.to_string(), v.to_string())
        })
        .collect();
    let mut gone: Vec<&str> = vec![];
    let mut set: Vec<(&str, &str)> = vec![];
    let gnu = flags.standard.gnu;
    let (by_standard, set_by_standard) = standard(flags.standard.version.as_str());
    gone.extend(by_standard);
    set.extend(set_by_standard);
    if gnu {
        gone.push("__STRICT_ANSI__");
        set.extend([
            ("__GLIBCXX_BITSIZE_INT_N_0", "128"),
            ("__GLIBCXX_TYPE_INT_N_0", "__int128"),
            ("linux", "1"),
            ("unix", "1"),
        ]);
    }
    if !flags.exceptions {
        gone.extend(["__EXCEPTIONS", "__cpp_exceptions"]);
    }
    if !flags.rtti {
        gone.extend(["__GXX_RTTI", "__cpp_rtti"]);
    }
    if flags.optimize {
        gone.push("__NO_INLINE__");
        set.push(("__OPTIMIZE__", "1"));
    }
    match (flags.pic, flags.pie) {
        (0, _) => gone.extend(["__PIC__", "__pic__", "__PIE__", "__pie__"]),
        (level, pie) => {
            let level = if level == 1 { "1" } else { "2" };
            set.extend([("__PIC__", level), ("__pic__", level)]);
            if pie {
                set.extend([("__PIE__", level), ("__pie__", level)]);
            } else {
                gone.extend(["__PIE__", "__pie__"]);
            }
        }
    }
    if flags.unsigned_char {
        set.push(("__CHAR_UNSIGNED__", "1"));
    }
    if !flags.math_errno {
        set.push(("__NO_MATH_ERRNO__", "1"));
    }
    if !flags.threadsafe_statics {
        gone.push("__cpp_threadsafe_static_init");
    }
    if !flags.aligned_new {
        gone.push("__cpp_aligned_new");
    }
    if !flags.char8_t {
        gone.extend([
            "__CLANG_ATOMIC_CHAR8_T_LOCK_FREE",
            "__GCC_ATOMIC_CHAR8_T_LOCK_FREE",
            "__cpp_char8_t",
        ]);
    }
    if flags.stack_protector {
        set.push(("__SSP__", "1"));
    }
    for (name, on) in features(&flags.features) {
        if on {
            set.push((name, "1"));
        } else {
            gone.push(name);
        }
    }
    defines.retain(|(n, _)| !gone.contains(&n.as_str()));
    for (n, v) in set {
        match defines.iter_mut().find(|(m, _)| m == n) {
            Some(d) => d.1 = v.to_string(),
            None => defines.push((n.to_string(), v.to_string())),
        }
    }
    defines
        .into_iter()
        .map(|(n, v)| format!("{n}={v}"))
        .collect()
}

/// The macros each `-m` instruction set flag defines, with those it
/// implies, as clang has them; `-mno-` ones undefine theirs.
fn features(given: &[(X86Feature, bool)]) -> Vec<(&'static str, bool)> {
    let mut out = vec![];
    for &(feature, on) in given {
        let macros = feature.macros();
        // Turning one off turns off only its own macro, not what it
        // implies.
        let macros = if on {
            macros
        } else {
            &macros[macros.len().saturating_sub(1)..]
        };
        out.extend(macros.iter().map(|m| (*m, on)));
    }
    out
}

/// Clang's answer to each `__has_*` query headers are known to ask, keyed
/// as the preprocessor keys them, for these flags.
pub fn queries(flags: &Flags) -> HashMap<String, i64> {
    let mut answers: HashMap<String, i64> = QUERIES
        .lines()
        .filter_map(|l| {
            let (k, v) = l.rsplit_once(' ')?;
            Some((k.to_string(), v.parse().ok()?))
        })
        .collect();
    if !flags.exceptions {
        answers.insert("__has_feature(cxx_exceptions)".into(), 0);
    }
    if !flags.rtti {
        answers.insert("__has_feature(cxx_rtti)".into(), 0);
    }
    answers
}

//! What clang 24 predefines for x86-64 Linux, and how it answers the
//! `__has_*` queries headers ask: the compiler a unit read through
//! [`super::Invocation`] is read as if built with.

use std::collections::HashMap;

use super::Flags;

/// The macros predefined for `-std=c++20` with no other flags, as
/// `clang -dM -E` lists them.
const CXX20: &str = include_str!("clang_x86_64_linux.defines");

/// Each `__has_*` query headers are known to ask, with clang's answer.
const QUERIES: &str = include_str!("clang_queries.txt");

/// What C++17 and earlier do not define of C++20's feature macros.
const NOT_IN_17: &[&str] = &[
    "__CLANG_ATOMIC_CHAR8_T_LOCK_FREE",
    "__GCC_ATOMIC_CHAR8_T_LOCK_FREE",
    "__cpp_aggregate_paren_init",
    "__cpp_char8_t",
    "__cpp_concepts",
    "__cpp_conditional_explicit",
    "__cpp_consteval",
    "__cpp_constexpr_dynamic_alloc",
    "__cpp_constinit",
    "__cpp_designated_initializers",
    "__cpp_impl_coroutine",
    "__cpp_impl_three_way_comparison",
    "__cpp_modules",
    "__cpp_using_enum",
];

/// What C++14 and earlier do not define beyond [`NOT_IN_17`].
const NOT_IN_14: &[&str] = &[
    "__cpp_aggregate_bases",
    "__cpp_aligned_new",
    "__cpp_capture_star_this",
    "__cpp_deduction_guides",
    "__cpp_enumerator_attributes",
    "__cpp_fold_expressions",
    "__cpp_guaranteed_copy_elision",
    "__cpp_hex_float",
    "__cpp_if_constexpr",
    "__cpp_inline_variables",
    "__cpp_namespace_attributes",
    "__cpp_nested_namespace_definitions",
    "__cpp_noexcept_function_type",
    "__cpp_nontype_template_args",
    "__cpp_nontype_template_parameter_auto",
    "__cpp_structured_bindings",
    "__cpp_template_auto",
    "__cpp_variadic_using",
];

/// What C++23 and later define beyond C++20.
const SINCE_23: &[(&str, &str)] = &[
    ("__cpp_explicit_this_parameter", "202110L"),
    ("__cpp_if_consteval", "202106L"),
    ("__cpp_implicit_move", "202207L"),
    ("__cpp_multidimensional_subscript", "202211L"),
    ("__cpp_range_based_for", "202211L"),
    ("__cpp_size_t_suffix", "202011L"),
];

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
    let gnu = flags.standard.starts_with("gnu");
    match flags
        .standard
        .trim_start_matches("gnu++")
        .trim_start_matches("c++")
    {
        "98" | "03" | "11" | "0x" | "14" | "1y" => {
            gone.extend(NOT_IN_17);
            gone.extend(NOT_IN_14);
            set.extend([
                ("__cplusplus", "201402L"),
                ("__cpp_constexpr", "201304L"),
                ("__cpp_generic_lambdas", "201304L"),
                ("__cpp_init_captures", "201304L"),
                ("__cpp_range_based_for", "200907"),
            ]);
        }
        "17" | "1z" => {
            gone.extend(NOT_IN_17);
            set.extend([
                ("__cplusplus", "201703L"),
                ("__cpp_constexpr", "201603L"),
                ("__cpp_generic_lambdas", "201304L"),
                ("__cpp_init_captures", "201304L"),
            ]);
        }
        "23" | "2b" => {
            set.extend([("__cplusplus", "202302L"), ("__cpp_constexpr", "202211L")]);
            set.extend(SINCE_23);
        }
        "26" | "2c" => {
            set.extend([("__cplusplus", "202400L"), ("__cpp_constexpr", "202406L")]);
            set.extend(SINCE_23);
        }
        _ => {}
    }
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
fn features(given: &[String]) -> Vec<(&'static str, bool)> {
    const SSE3: &[&str] = &["__SSE3__"];
    const SSSE3: &[&str] = &["__SSE3__", "__SSSE3__"];
    const SSE41: &[&str] = &["__SSE3__", "__SSSE3__", "__SSE4_1__"];
    const SSE42: &[&str] = &[
        "__SSE3__",
        "__SSSE3__",
        "__SSE4_1__",
        "__SSE4_2__",
        "__CRC32__",
        "__POPCNT__",
    ];
    const AVX: &[&str] = &[
        "__SSE3__",
        "__SSSE3__",
        "__SSE4_1__",
        "__SSE4_2__",
        "__CRC32__",
        "__POPCNT__",
        "__AVX__",
        "__XSAVE__",
    ];
    const AVX2: &[&str] = &[
        "__SSE3__",
        "__SSSE3__",
        "__SSE4_1__",
        "__SSE4_2__",
        "__CRC32__",
        "__POPCNT__",
        "__AVX__",
        "__XSAVE__",
        "__AVX2__",
    ];
    const FMA: &[&str] = &[
        "__SSE3__",
        "__SSSE3__",
        "__SSE4_1__",
        "__SSE4_2__",
        "__CRC32__",
        "__POPCNT__",
        "__AVX__",
        "__XSAVE__",
        "__FMA__",
    ];
    let mut out = vec![];
    for f in given {
        let (on, name) = match f.strip_prefix("no-") {
            Some(n) => (false, n),
            None => (true, f.as_str()),
        };
        let macros: &[&'static str] = match name {
            "sse3" => SSE3,
            "ssse3" => SSSE3,
            "sse4.1" => SSE41,
            "sse4.2" | "sse4" => SSE42,
            "avx" => AVX,
            "avx2" => AVX2,
            "fma" => FMA,
            "popcnt" => &["__POPCNT__"],
            "lzcnt" => &["__LZCNT__"],
            "bmi" => &["__BMI__"],
            "bmi2" => &["__BMI2__"],
            "aes" => &["__AES__"],
            "pclmul" => &["__PCLMUL__"],
            "cx16" => &["__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16"],
            "f16c" => &["__F16C__"],
            _ => &[],
        };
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
/// as the preprocessor keys them.
pub fn queries() -> HashMap<String, i64> {
    QUERIES
        .lines()
        .filter_map(|l| {
            let (k, v) = l.rsplit_once(' ')?;
            Some((k.to_string(), v.parse().ok()?))
        })
        .collect()
}

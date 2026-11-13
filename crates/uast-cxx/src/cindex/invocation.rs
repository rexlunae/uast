use std::path::PathBuf;

use uast_preprocessor::Config;

use super::profile;

/// A clang command line for one C++ translation unit, read as clang's
/// driver reads it: the include search path it builds, and the macros
/// the target compiler (clang 24 for x86-64 Linux) predefines for the
/// language standard and flags given, then `-D` and `-U` in order.
/// Flags that do not change what the unit means (warnings, code
/// generation, output) are passed over.
#[derive(Debug, Clone, Default)]
pub struct Invocation {
    /// The source file named on the command line, if one was.
    pub source: Option<PathBuf>,
    pub config: Config,
}

impl Invocation {
    pub fn new(args: &[String]) -> Invocation {
        let mut source = None;
        let mut quote = vec![];
        let mut include = vec![];
        let mut system = vec![];
        let mut after = vec![];
        let mut macros: Vec<(bool, String)> = vec![];
        let mut flags = super::Flags::default();
        let mut resource: Option<PathBuf> = None;
        let (mut imacros, mut includes) = (vec![], vec![]);
        let mut sysroot: Option<PathBuf> = None;
        let (mut no_std_inc, mut no_builtin_inc, mut no_std_lib_inc) = (false, false, false);
        let mut i = 0;
        // A flag's value: joined (`-Ifoo`, `--sysroot=foo`) or the next
        // argument.
        let value = |i: &mut usize, flag: &str, a: &str| -> Option<String> {
            let rest = a.strip_prefix(flag)?;
            let rest = rest.strip_prefix('=').unwrap_or(rest);
            if !rest.is_empty() {
                return Some(rest.to_string());
            }
            *i += 1;
            args.get(*i).cloned()
        };
        while i < args.len() {
            let a = args[i].as_str();
            if let Some(d) = a.strip_prefix("-D") {
                let d = if d.is_empty() {
                    i += 1;
                    args.get(i).cloned().unwrap_or_default()
                } else {
                    d.to_string()
                };
                macros.push((true, d));
            } else if let Some(u) = a.strip_prefix("-U") {
                let u = if u.is_empty() {
                    i += 1;
                    args.get(i).cloned().unwrap_or_default()
                } else {
                    u.to_string()
                };
                macros.push((false, u));
            } else if a.starts_with("-isystem") {
                system.extend(value(&mut i, "-isystem", a).map(PathBuf::from));
            } else if a.starts_with("-iquote") {
                quote.extend(value(&mut i, "-iquote", a).map(PathBuf::from));
            } else if a.starts_with("-idirafter") {
                after.extend(value(&mut i, "-idirafter", a).map(PathBuf::from));
            } else if a.starts_with("-isysroot") {
                sysroot = value(&mut i, "-isysroot", a).map(PathBuf::from);
            } else if a.starts_with("--sysroot") {
                sysroot = value(&mut i, "--sysroot", a).map(PathBuf::from);
            } else if a.starts_with("-imacros") {
                imacros.extend(value(&mut i, "-imacros", a).map(PathBuf::from));
            } else if a.starts_with("-include") && !a.starts_with("-include-pch") {
                includes.extend(value(&mut i, "-include", a).map(PathBuf::from));
            } else if a.starts_with("-resource-dir") {
                resource = value(&mut i, "-resource-dir", a).map(PathBuf::from);
            } else if let Some(d) = a.strip_prefix("-I") {
                let d = if d.is_empty() {
                    i += 1;
                    args.get(i).cloned().unwrap_or_default()
                } else {
                    d.to_string()
                };
                include.push(PathBuf::from(d));
            } else if a == "-nostdinc" {
                no_std_inc = true;
            } else if a == "-nobuiltininc" {
                no_builtin_inc = true;
            } else if a == "-nostdlibinc" {
                no_std_lib_inc = true;
            } else if matches!(
                a,
                "-x" | "-target"
                    | "-include-pch"
                    | "-Xclang"
                    | "-o"
                    | "-MF"
                    | "-MT"
                    | "-MQ"
                    | "-arch"
                    | "-mllvm"
            ) {
                // A flag whose value is the next argument.
                i += 1;
            } else if a.starts_with('-') {
                flags.read(a);
            } else {
                source = Some(PathBuf::from(a));
            }
            i += 1;
        }
        let mut config = Config {
            cplusplus: true,
            quote_dirs: quote,
            include_dirs: include,
            ..Default::default()
        };
        config.system_dirs = system;
        if !no_std_inc {
            if !no_builtin_inc && let Some(r) = &resource {
                config.system_dirs.push(r.join("include"));
            }
            if !no_std_lib_inc {
                let root = sysroot.unwrap_or_else(|| PathBuf::from("/"));
                for d in [
                    "usr/local/include",
                    "usr/include/x86_64-linux-gnu",
                    "include/x86_64-linux-gnu",
                    "include",
                    "usr/include",
                ] {
                    config.system_dirs.push(root.join(d));
                }
            }
        }
        config.system_dirs.extend(after);
        config.defines = profile::predefines(&flags);
        for (define, m) in macros {
            if define {
                config.defines.push(m);
            } else {
                config.defines.retain(|d| macro_name(d) != m);
            }
        }
        config.queries = profile::queries(&flags);
        config.imacros = imacros;
        config.includes = includes;
        Invocation { source, config }
    }
}

/// The name a `-D` definition defines: `F` of `F(x)=x` and of `F=1`.
fn macro_name(define: &str) -> &str {
    define.split(['=', '(']).next().unwrap_or(define)
}

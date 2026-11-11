//! GN paths: source-absolute (`//base/x.cc`), system-absolute (`/usr/include`)
//! or relative to a directory. Directories end with `/`.

/// `path` with `.` and `..` components resolved. A source-absolute path
/// keeps its `//`, a system-absolute one its `/`; a trailing `/` is kept.
pub(crate) fn normalize(path: &str) -> String {
    let (prefix, rest) = if let Some(rest) = path.strip_prefix("//") {
        ("//", rest)
    } else if let Some(rest) = path.strip_prefix('/') {
        ("/", rest)
    } else {
        ("", path)
    };
    let mut parts: Vec<&str> = vec![];
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|p| *p != "..") {
                    parts.pop();
                } else if prefix != "/" {
                    parts.push("..");
                }
            }
            _ => parts.push(part),
        }
    }
    let mut out = String::from(prefix);
    out.push_str(&parts.join("/"));
    let trailing = path.ends_with('/')
        || path.ends_with("/.")
        || path.ends_with("/..")
        || rest == "."
        || rest == "..";
    if trailing && !out.ends_with('/') && !out.is_empty() {
        out.push('/');
    }
    if out.is_empty() {
        out.push_str("./");
    }
    out
}

/// Whether `path` is absolute, in the source tree or the system.
pub(crate) fn is_absolute(path: &str) -> bool {
    path.starts_with('/')
}

/// `input` resolved against `dir` (which ends with `/`).
pub(crate) fn resolve(dir: &str, input: &str) -> String {
    if is_absolute(input) {
        normalize(input)
    } else {
        normalize(&format!("{dir}{input}"))
    }
}

/// The directory `input` names, resolved against `dir`, ending with `/`.
pub(crate) fn resolve_dir(dir: &str, input: &str) -> String {
    let mut out = resolve(dir, input);
    if !out.ends_with('/') {
        out.push('/');
    }
    out
}

/// The directory of a file path, ending with `/`.
pub(crate) fn dir_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "",
    }
}

/// The last component of a path.
pub(crate) fn file_part(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[i + 1..],
        None => path,
    }
}

/// A source-absolute directory (`//a/b/`) without its trailing `/`, as labels
/// write it (`//a/b`; the root stays `//`).
pub(crate) fn label_dir(dir: &str) -> &str {
    if dir == "//" {
        dir
    } else {
        dir.strip_suffix('/').unwrap_or(dir)
    }
}

/// The relative path from directory `from` to `to`, both absolute in the
/// same way (source or system). `.` when they are the same.
pub(crate) fn relative(from: &str, to: &str) -> String {
    let split = |p: &str| -> Vec<String> {
        p.trim_start_matches('/')
            .split('/')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (from, trailing) = (split(from), to.ends_with('/'));
    let to = split(to);
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".into(); from.len() - common];
    parts.extend(to[common..].iter().cloned());
    let mut out = parts.join("/");
    if out.is_empty() {
        out.push('.');
    }
    if trailing && !out.ends_with('/') {
        out.push('/');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_normalize() {
        assert_eq!(normalize("//a/./b/../c.cc"), "//a/c.cc");
        assert_eq!(normalize("//a/b/"), "//a/b/");
        assert_eq!(normalize("//a/.."), "//");
        assert_eq!(normalize("/usr/../lib"), "/lib");
        assert_eq!(resolve("//a/b/", "../c"), "//a/c");
        assert_eq!(resolve("//a/", "//x"), "//x");
        assert_eq!(relative("//out/Default/", "//base/x.cc"), "../../base/x.cc");
        assert_eq!(relative("//a/", "//a/"), "./");
        assert_eq!(relative("//a/b", "//a/b"), ".");
    }
}

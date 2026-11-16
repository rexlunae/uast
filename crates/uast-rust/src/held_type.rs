//! Types read as they are written: what a wrapper holds, and the path a
//! type is named by.

/// The type a `Result<T, E>` or an `Option<T>` holds when all is well
/// (`T`), through any nesting of the two and behind references; any other
/// type is itself.
pub(crate) fn held_type(written: &str) -> &str {
    let mut ty = written.trim();
    loop {
        ty = ty.trim_start_matches('&').trim_start();
        let Some(open) = ty.find('<') else {
            return ty;
        };
        let head = ty[..open].trim();
        let head = head.rsplit("::").next().unwrap_or(head).trim();
        if !matches!(head, "Result" | "Option") || !ty.ends_with('>') {
            return ty;
        }
        let inner = &ty[open + 1..ty.len() - 1];
        let mut depth = 0i32;
        let mut end = inner.len();
        for (at, c) in inner.char_indices() {
            match c {
                '<' | '(' | '[' => depth += 1,
                '>' | ')' | ']' => depth -= 1,
                ',' if depth == 0 => {
                    end = at;
                    break;
                }
                _ => {}
            }
        }
        ty = inner[..end].trim();
    }
}

/// The segments of the path a type is written as, without its generic
/// arguments (`a::b::C<T>` is `a`, `b`, `C`); none for a type that is not
/// a path (a tuple, an array, a reference).
pub(crate) fn type_path(written: &str) -> Vec<String> {
    let path = written.split('<').next().unwrap_or(written).trim();
    let segments: Vec<String> = path.split("::").map(|s| s.trim().to_string()).collect();
    let named = |s: &String| {
        !s.is_empty()
            && s.chars().all(|c| c.is_alphanumeric() || c == '_')
            && !s.starts_with(|c: char| c.is_ascii_digit())
    };
    if segments.iter().all(named) {
        segments
    } else {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::{held_type, type_path};

    #[test]
    fn a_result_or_option_holds_its_first_argument() {
        assert_eq!(held_type("Result<Version, String>"), "Version");
        assert_eq!(held_type("Option<u32>"), "u32");
        assert_eq!(held_type("&Option<Result<a::B<C, D>, E>>"), "a::B<C, D>");
        assert_eq!(held_type("io::Result<(u8, u8)>"), "(u8, u8)");
        assert_eq!(held_type("Vec<u32>"), "Vec<u32>");
        assert_eq!(held_type("u32"), "u32");
    }

    #[test]
    fn a_types_path_leaves_out_its_arguments() {
        assert_eq!(type_path("a::b::C<T>"), ["a", "b", "C"]);
        assert_eq!(type_path("Version"), ["Version"]);
        assert!(type_path("(u8, u8)").is_empty());
        assert!(type_path("[u8; 4]").is_empty());
        assert!(type_path("&str").is_empty());
    }
}

use std::path::Path;

/// What a compiled source is, for counting what a static read carries.
pub(crate) enum Kind {
    Cpp,
    Other,
}

/// What `path` is, by its extension.
pub(crate) fn classify(path: &str) -> Kind {
    let extension = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "cpp" | "cc" | "cxx" | "c++" | "h" | "hh" | "hpp" | "hxx" | "inc" => Kind::Cpp,
        _ => Kind::Other,
    }
}

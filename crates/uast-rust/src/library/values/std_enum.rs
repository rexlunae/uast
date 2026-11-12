/// The standard library's enums whose fieldless variants the host gives
/// as values of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StdEnum {
    /// `std::io::ErrorKind`.
    ErrorKind,
    /// `std::sync::atomic::Ordering`.
    AtomicOrdering,
}

impl StdEnum {
    /// The enum a path names (`ErrorKind`, `io::ErrorKind`,
    /// `atomic::Ordering`).
    pub fn from_path(path: &str) -> Option<StdEnum> {
        match path.rsplit("::").next()? {
            "ErrorKind" => Some(StdEnum::ErrorKind),
            "Ordering" if path.ends_with("atomic::Ordering") => Some(StdEnum::AtomicOrdering),
            _ => None,
        }
    }
}

impl std::fmt::Display for StdEnum {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            StdEnum::ErrorKind => "io::ErrorKind",
            StdEnum::AtomicOrdering => "atomic::Ordering",
        })
    }
}

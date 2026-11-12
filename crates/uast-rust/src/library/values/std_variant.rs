use super::StdEnum;

/// A fieldless variant of one of the standard library's enums, such as
/// `io::ErrorKind::NotFound` or `atomic::Ordering::SeqCst`: shown as its
/// name, and equal only to the same variant of the same enum.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StdVariant {
    pub family: StdEnum,
    pub name: String,
}

impl std::fmt::Display for StdVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

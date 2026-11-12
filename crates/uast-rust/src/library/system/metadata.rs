/// What `std::fs::metadata` says of a path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    pub is_dir: bool,
    pub is_file: bool,
    pub is_symlink: bool,
    pub len: u64,
    /// When it last changed, in seconds and nanoseconds since 1970.
    pub modified: (u64, u32),
    pub readonly: bool,
}

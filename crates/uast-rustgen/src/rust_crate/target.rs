/// A platform a crate is built for, as Rust's `cfg` names it: the values of
/// `target_os` (`linux`, `macos`, `windows`, `android`, ...) and
/// `target_arch` (`x86_64`, `aarch64`, `arm`, `riscv64`, ...).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Target {
    pub os: String,
    pub arch: String,
}

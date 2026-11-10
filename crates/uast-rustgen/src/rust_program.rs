/// Rust source compiled from a UAST.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustProgram {
    /// A complete `main.rs`: the program's functions and its top-level code
    /// as `fn main`.
    pub main_rs: String,
    /// Whether the code uses `num_bigint::BigInt`, the representation of the
    /// UAST's unbounded integers, and so needs the `num-bigint` crate.
    pub needs_bigint: bool,
}

impl RustProgram {
    /// A `Cargo.toml` for a binary package named `name` that builds
    /// [`main_rs`](Self::main_rs) as `src/main.rs`.
    pub fn cargo_toml(&self, name: &str) -> String {
        let mut manifest = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n"
        );
        if self.needs_bigint {
            manifest.push_str("num-bigint = \"0.4\"\n");
        }
        manifest
    }
}

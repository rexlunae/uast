/// The values a configuration (or a target itself) contributes.
#[derive(Default, Clone)]
pub(crate) struct Flags {
    pub defines: Vec<String>,
    pub include_dirs: Vec<String>,
    pub cflags: Vec<String>,
    pub cflags_c: Vec<String>,
    pub cflags_cc: Vec<String>,
    pub asmflags: Vec<String>,
    pub rustflags: Vec<String>,
}

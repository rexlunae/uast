use crate::{scope::Scope, value::Value};
use std::{collections::HashMap, rc::Rc};

/// A toolchain the build is evaluated in.
pub(crate) struct ToolchainState {
    /// Its label (`//build/toolchain/linux:clang_x64`).
    pub label: String,
    /// The build arguments that override `declare_args` defaults in it.
    pub overrides: HashMap<Rc<str>, Value>,
    /// The built-in variables, under everything else.
    pub pre: Scope,
    /// The scope `BUILDCONFIG.gn` left, which every file starts from; `None`
    /// while it runs.
    pub base: Option<Scope>,
    /// Imported files' results, by file and by whether `base` was there.
    pub imports: HashMap<(String, bool), Scope>,
    /// Its output directory, source-absolute without a trailing `/`
    /// (`//out/Default`, `//out/Default/clang_x86`).
    pub out_dir: String,
}

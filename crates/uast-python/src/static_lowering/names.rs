//! Rust-safe names for Python identifiers in the static subset.
//!
//! Python identifiers may hold characters Rust does not, and two names of one
//! module must never collide after spelling. Every name is prefixed by its
//! kind and encoded injectively: ASCII letters and digits stay, `_` becomes
//! `__`, and any other character becomes `_x<hex>_`.

pub(crate) struct Names {
    module: String,
}

impl Names {
    pub(crate) fn new(module: impl Into<String>) -> Self {
        Self {
            module: module.into(),
        }
    }

    pub(crate) fn module(&self) -> &str {
        &self.module
    }

    fn encode(text: &str) -> String {
        let mut out = String::new();
        for character in text.chars() {
            if character.is_ascii_alphanumeric() {
                out.push(character);
            } else if character == '_' {
                out.push_str("__");
            } else {
                out.push_str(&format!("_x{:x}_", u32::from(character)));
            }
        }
        out
    }

    pub(crate) fn variable(&self, name: &str) -> String {
        format!("py_v_{}", Self::encode(name))
    }

    pub(crate) fn function(&self, name: &str) -> String {
        format!(
            "py_f_{}__{}",
            Self::encode(&self.module),
            Self::encode(name)
        )
    }

    pub(crate) fn method(&self, class: &str, method: &str) -> String {
        format!(
            "py_m_{}__{}__{}",
            Self::encode(&self.module),
            Self::encode(class),
            Self::encode(method)
        )
    }

    pub(crate) fn constructor(&self, class: &str) -> String {
        format!(
            "py_c_{}__{}",
            Self::encode(&self.module),
            Self::encode(class)
        )
    }

    pub(crate) fn type_name(&self, class: &str) -> String {
        format!(
            "py_t_{}__{}",
            Self::encode(&self.module),
            Self::encode(class)
        )
    }

    pub(crate) fn exception_type(&self, class: &str) -> String {
        format!(
            "py_e_{}__{}",
            Self::encode(&self.module),
            Self::encode(class)
        )
    }

    pub(crate) fn field(&self, name: &str) -> String {
        format!("py_fld_{}", Self::encode(name))
    }

    /// The module's initializer, which runs its top-level statements when an
    /// importer reaches it. Its name does not collide with a user function,
    /// whose name is always `py_f_<module>__<name>`.
    pub(crate) fn init(&self) -> String {
        format!("py_init_{}", Self::encode(&self.module))
    }

    /// The run-once flag guarding the module's initializer.
    pub(crate) fn init_guard(&self) -> String {
        format!("py_init_guard_{}", Self::encode(&self.module))
    }
}

/// A module key: the module's full dotted path, so same-named modules in
/// different packages cannot share names. A file at the top level of a
/// package uses its package as its module name when it is `__init__.py`.
pub(crate) fn module_key(file: &str, package: &str, name: &str) -> String {
    let path = std::path::Path::new(file);
    if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
        if stem == "__init__" {
            if !package.is_empty() {
                return package.to_string();
            }
            if let Some(parent) = path.parent().and_then(|parent| parent.file_name())
                && let Some(parent) = parent.to_str()
            {
                return parent.to_string();
            }
        } else if package.is_empty() {
            return stem.to_string();
        } else {
            return format!("{package}.{stem}");
        }
    }
    if name.ends_with(".__init__") {
        return name.trim_end_matches(".__init__").to_string();
    }
    name.to_string()
}

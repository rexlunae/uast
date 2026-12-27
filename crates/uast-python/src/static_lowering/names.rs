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
}

/// A module key derived from a file path or dotted module name.
pub(crate) fn module_key(file: &str, name: &str) -> String {
    let path = std::path::Path::new(file);
    if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
        if stem == "__init__" {
            if let Some(parent) = path.parent().and_then(|parent| parent.file_name())
                && let Some(parent) = parent.to_str()
            {
                return parent.to_string();
            }
        } else {
            return stem.to_string();
        }
    }
    name.rsplit('.').next().unwrap_or(name).to_string()
}

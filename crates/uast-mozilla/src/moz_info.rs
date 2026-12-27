use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The options of a configured build, as its `build/mozinfo.json` records
/// them.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MozInfo {
    /// The operating system the build is for (`linux`, `win32`, ...).
    #[serde(default)]
    pub os: Option<String>,
    /// The processor the build is for (`x86_64`, `aarch64`, ...).
    #[serde(default)]
    pub processor: Option<String>,
    /// The operating system the build runs on.
    #[serde(default)]
    pub build_os: Option<String>,
    /// The processor the build runs on.
    #[serde(default)]
    pub build_processor: Option<String>,
    /// Everything else the file holds.
    #[serde(flatten)]
    pub options: BTreeMap<String, serde_json::Value>,
}

impl MozInfo {
    /// The options in `path`, relative to `root`.
    pub fn read(root: &Path, path: &str) -> Result<Self> {
        let file = root.join(path);
        let text = std::fs::read(&file)
            .with_context(|| format!("read the build's options from {}", file.display()))?;
        serde_json::from_slice(&text)
            .with_context(|| format!("parse the build's options from {}", file.display()))
    }

    /// A boolean option, as the build decided it.
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.options.get(name).and_then(serde_json::Value::as_bool)
    }

    /// The string an option was given, when it was given one.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.options.get(name).and_then(serde_json::Value::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::MozInfo;

    #[test]
    fn the_options_are_read_as_the_build_recorded_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("mozinfo.json"),
            r#"{"os": "linux", "processor": "x86_64", "debug": true, "artifact": false,
                "MOZ_WIDGET_GTK": "3"}"#,
        )
        .unwrap();
        let info = MozInfo::read(root, "mozinfo.json").unwrap();
        assert_eq!(info.os.as_deref(), Some("linux"));
        assert_eq!(info.processor.as_deref(), Some("x86_64"));
        assert_eq!(info.flag("debug"), Some(true));
        assert_eq!(info.flag("artifact"), Some(false));
        assert_eq!(info.flag("nonexistent"), None);
        assert_eq!(info.text("MOZ_WIDGET_GTK"), Some("3"));
    }
}

use crate::ensure;
use crate::failure::Result;

/// The name of a Cargo feature of the output crate, such as `chromeos`:
/// what tells apart two platforms Rust's `cfg` names alike (ChromeOS and
/// Linux are both `target_os = "linux"`). Cargo's rule for a feature name
/// is checked, so the name can be declared in the manifest as it is.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct CargoFeature(String);

impl CargoFeature {
    /// `name`: a letter, digit or `_`, then letters, digits, `_`, `-`, `+`
    /// or `.`; not `default`.
    pub fn new(name: &str) -> Result<Self> {
        let mut chars = name.chars();
        let first = chars.next();
        ensure!(
            first.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || "_-+.".contains(c)),
            "`{name}` is not a Cargo feature name"
        );
        // Cargo turns `default` on in a plain build, so the platform
        // without a feature could not be built.
        ensure!(
            name != "default",
            "`default` is on in every build that does not turn it off, so it cannot select a platform"
        );
        Ok(Self(name.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for CargoFeature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for CargoFeature {
    type Error = crate::Error;

    fn try_from(name: String) -> Result<Self> {
        Self::new(&name)
    }
}

impl From<CargoFeature> for String {
    fn from(value: CargoFeature) -> String {
        value.0
    }
}

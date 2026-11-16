use serde::{Deserialize, Serialize};

/// A function the declaring side defines for a bridge, as the foreign
/// side's program names it where it calls it: the file the bridge is
/// written in and the function's path from the top of that file (the
/// modules around the bridge's declaration, then the function's name on
/// the declaring side).
///
/// The foreign side's program calls it as a function it declares and does
/// not define, named by [`symbol`](Self::symbol); whatever runs the
/// program gives that name the declaring side's function, lowered from
/// the file.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BridgeTarget {
    pub file: String,
    pub path: Vec<String>,
}

impl BridgeTarget {
    const PREFIX: &'static str = "bridge:";

    /// The name the foreign side's program declares the function under:
    /// `bridge:<file>#<path>`, the path's segments joined by `::`.
    pub fn symbol(&self) -> String {
        format!("{}{}#{}", Self::PREFIX, self.file, self.path.join("::"))
    }

    /// The function a name made by [`symbol`](Self::symbol) stands for;
    /// `None` for any other name.
    pub fn from_symbol(symbol: &str) -> Option<BridgeTarget> {
        let rest = symbol.strip_prefix(Self::PREFIX)?;
        let (file, path) = rest.rsplit_once('#')?;
        if file.is_empty() || path.is_empty() {
            return None;
        }
        Some(BridgeTarget {
            file: file.to_string(),
            path: path.split("::").map(str::to_string).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symbol_names_its_target_again() {
        let target = BridgeTarget {
            file: "base/logging/rust_logger/lib.rs".into(),
            path: vec!["inner".into(), "init_rust_logging".into()],
        };
        let symbol = target.symbol();
        assert_eq!(
            symbol,
            "bridge:base/logging/rust_logger/lib.rs#inner::init_rust_logging"
        );
        assert_eq!(BridgeTarget::from_symbol(&symbol), Some(target));
        assert_eq!(BridgeTarget::from_symbol("printf"), None);
    }
}

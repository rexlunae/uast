use crate::Error;
use crate::source_tree::SourceTree;
use uast_core::NodeId;
use uast_semantic::bridge::BridgeDerive;

/// What the attributes before an item of a bridge say of it.
#[derive(Default)]
pub(crate) struct ItemAttributes {
    /// `cxx::bridge`, which makes a module a bridge, with the namespace
    /// it names (`#[cxx::bridge(namespace = "a::b")]`) or none.
    pub bridge: Option<Vec<String>>,
    /// `namespace = "a::b"`, outermost first.
    pub namespace: Option<Vec<String>>,
    /// `cxx_name = "…"`.
    pub cxx_name: Option<String>,
    /// `rust_name = "…"`.
    pub rust_name: Option<String>,
    /// `Self = "…"`: the type a function belongs to.
    pub of_type: Option<String>,
    /// `derive(…)` operations supported by CXX.
    pub derives: Vec<BridgeDerive>,
    /// `repr(…)`'s argument.
    pub repr: Option<String>,
    /// `cfg(…)`'s argument; several are joined in `all(…)`.
    pub condition: Option<String>,
}

impl ItemAttributes {
    /// Reads the `#[…]` items `attributes`.
    pub fn read(t: &SourceTree, attributes: &[NodeId]) -> Result<Self, Error> {
        let mut read = Self::default();
        for &item in attributes {
            let Some(&attribute) = t.children(item).first() else {
                continue;
            };
            let Some(&path) = t.all_children(attribute).first() else {
                continue;
            };
            let value = t.field(attribute, "value");
            let arguments = t.field(attribute, "arguments").map(|n| inside(t.text(n)));
            match (t.text(path).trim_start_matches("::"), value, arguments) {
                ("cxx::bridge", _, arguments) => {
                    read.bridge = Some(match arguments.filter(|a| !a.is_empty()) {
                        None => Vec::new(),
                        Some(arguments) => bridge_namespace(arguments)
                            .ok_or_else(|| t.error(item, "a bridge takes `namespace = …` only"))?,
                    });
                }
                ("namespace", Some(value), _) => {
                    read.namespace = Some(path_of(&written(t, value)?));
                }
                ("cxx_name", Some(value), _) => read.cxx_name = Some(written(t, value)?),
                ("rust_name", Some(value), _) => read.rust_name = Some(written(t, value)?),
                ("Self", Some(value), _) => read.of_type = Some(written(t, value)?),
                ("derive", _, Some(arguments)) => {
                    for name in arguments
                        .split(',')
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                    {
                        let derive = match name {
                            "Clone" => BridgeDerive::Clone,
                            "Debug" => BridgeDerive::Debug,
                            "PartialEq" => BridgeDerive::PartialEq,
                            "Eq" => BridgeDerive::Eq,
                            _ => {
                                return Err(t.error(
                                    item,
                                    "CXX supports Clone, Debug, PartialEq, and Eq derives",
                                ));
                            }
                        };
                        read.derives.push(derive);
                    }
                }
                ("repr", _, Some(arguments)) => read.repr = Some(arguments.to_string()),
                ("cfg", _, Some(arguments)) => {
                    read.condition = both(read.condition.take(), Some(arguments.to_string()));
                }
                _ => {}
            }
        }
        Ok(read)
    }
}

/// The condition that holds when `outer` and `inner` both do.
pub(crate) fn both(outer: Option<String>, inner: Option<String>) -> Option<String> {
    match (outer, inner) {
        (Some(outer), Some(inner)) => Some(format!("all({outer}, {inner})")),
        (outer, inner) => outer.or(inner),
    }
}

/// A name path (`a::b`) as its parts.
pub(crate) fn path_of(path: &str) -> Vec<String> {
    path.split("::")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// What stands between the brackets of a token tree.
pub(crate) fn inside(tree: &str) -> &str {
    let mut characters = tree.chars();
    characters.next();
    characters.next_back();
    characters.as_str().trim()
}

/// An attribute's value: a string's contents, or a path as written.
fn written(t: &SourceTree, value: NodeId) -> Result<String, Error> {
    let text = t.text(value).trim();
    if is_string_literal(text) {
        return syn::parse_str::<syn::LitStr>(text)
            .map(|literal| literal.value())
            .map_err(|_| {
                t.error(
                    value,
                    "an attribute's string value is a Rust string literal",
                )
            });
    }
    Ok(normalize_path(text))
}

fn is_string_literal(text: &str) -> bool {
    text.starts_with('"')
        || (text.starts_with('r') && text[1..].trim_start_matches('#').starts_with('"'))
}

fn normalize_path(text: &str) -> String {
    text.split("::")
        .map(|part| part.trim().strip_prefix("r#").unwrap_or(part.trim()))
        .collect::<Vec<_>>()
        .join("::")
}

/// The namespace of `namespace = "a::b"` (or `namespace = a::b`), the
/// one argument a bridge takes.
fn bridge_namespace(arguments: &str) -> Option<Vec<String>> {
    let arguments = arguments
        .trim()
        .strip_suffix(',')
        .unwrap_or(arguments.trim())
        .trim();
    let value = arguments
        .strip_prefix("namespace")?
        .trim_start()
        .strip_prefix('=')?;
    let value = value.trim();
    let value = if is_string_literal(value) {
        syn::parse_str::<syn::LitStr>(value).ok()?.value()
    } else {
        normalize_path(value)
    };
    Some(path_of(&value))
}

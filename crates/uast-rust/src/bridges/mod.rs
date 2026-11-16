//! The bridges a Rust file declares to another language.
//!
//! A `#[cxx::bridge]` module says what Rust and C++ call of each other
//! and which types both know. It is read here into the semantic layer's
//! [`Bridge`], which is all the two sides need to reach each other once
//! both are lowered there: nothing is generated from it.
mod bridge_block;
mod bridge_reader;
mod item_attributes;

use crate::Error;
use crate::source_tree::SourceTree;
use bridge_reader::BridgeReader;
use uast_semantic::bridge::Bridge;

/// Every bridge `source` declares, in order: the `#[cxx::bridge]`
/// modules at its top and inside its inline modules.
///
/// A function the Rust side defines for a bridge is the function of its
/// Rust name in the module that holds the bridge's module, and a method
/// is the method of that name of its receiver's type there.
pub fn bridges(source: &str) -> Result<Vec<Bridge>, Error> {
    let tree = crate::parse(source)?;
    let reader = BridgeReader {
        t: SourceTree {
            tree: &tree,
            source,
        },
    };
    let mut found = Vec::new();
    let root = tree.body().unwrap_or(tree.root());
    reader.bridges_in(root, &mut Vec::new(), None, &mut found)?;
    Ok(found)
}

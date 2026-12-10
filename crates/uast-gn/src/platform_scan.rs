//! The platforms a GN build declares, read from its files: each string its
//! conditions compare the target's or the current toolchain's operating
//! system or processor with.
use crate::exec::{kind, parts, text};
use crate::parsed_file::ParsedFile;
use crate::{BinaryOp, NodeKind, kind_of};
use uast_build::PlatformNames;

/// The variables that name the operating system a build is for.
const OS: &[&str] = &["target_os", "current_os"];
/// The variables that name the processor a build is for.
const CPU: &[&str] = &["target_cpu", "current_cpu"];

/// The operating systems and processors `files` compare the build's with
/// (`==` or `!=` between one of [`OS`] or [`CPU`] and a plain string), in
/// every branch, taken or not: a file names what it handles, whichever
/// platform it was read for.
pub(crate) fn platform_names<'a>(files: impl IntoIterator<Item = &'a ParsedFile>) -> PlatformNames {
    let mut names = PlatformNames::default();
    for file in files {
        for id in file.tree.pre_order_ids() {
            // The tree's own root is not a GN node.
            if kind_of(&file.tree, id) != Some(NodeKind::Binary) {
                continue;
            }
            let p = parts(file, id);
            let [left, op, right] = p.as_slice() else {
                continue;
            };
            if !matches!(
                BinaryOp::from_text(text(file, *op)),
                Some(BinaryOp::Eq | BinaryOp::Ne)
            ) {
                continue;
            }
            let (left, right) = (unwrapped(file, *left), unwrapped(file, *right));
            for (variable, value) in [(left, right), (right, left)] {
                if kind(file, variable) != NodeKind::Identifier
                    || kind(file, value) != NodeKind::String
                {
                    continue;
                }
                let Some(literal) = plain(text(file, value)) else {
                    continue;
                };
                let variable = text(file, variable);
                if OS.contains(&variable) {
                    names.os.insert(literal.to_string());
                } else if CPU.contains(&variable) {
                    names.cpu.insert(literal.to_string());
                }
            }
        }
    }
    names
}

/// `id` with the parentheses around it taken off: `((target_os))` is
/// `target_os`.
fn unwrapped(file: &ParsedFile, mut id: uast_core::NodeId) -> uast_core::NodeId {
    while kind(file, id) == NodeKind::Parenthesized {
        match parts(file, id).as_slice() {
            [inner] => id = *inner,
            _ => break,
        }
    }
    id
}

/// The contents of the quoted string `quoted` when it is a name, with nothing
/// to expand or escape and not empty (`target_os == ""` asks whether one was
/// set, and names none).
fn plain(quoted: &str) -> Option<&str> {
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.is_empty() && !inner.contains(['$', '\\'])).then_some(inner)
}

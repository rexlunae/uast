//! What the URDF, SDFormat and MJCF readers share.

use std::collections::{HashMap, HashSet};

use uast_core::{Decimal, Quantity, Unit};

use crate::{ModelIssue, RigidBody, RigidJoint};

/// The numbers in a whitespace-separated list, or `None` when any is not a
/// number.
pub(crate) fn decimals(text: &str) -> Option<Vec<Decimal>> {
    text.split_whitespace()
        .map(|part| part.parse().ok())
        .collect()
}

/// Exactly `N` numbers, or `None`.
pub(crate) fn fixed<const N: usize>(text: &str) -> Option<[Decimal; N]> {
    decimals(text)?.try_into().ok()
}

/// A value in a unit named in UCUM, which every caller names correctly.
pub(crate) fn quantity(value: Decimal, ucum: &str) -> Quantity {
    Quantity::new(value, Unit::from_ucum(ucum).expect("a UCUM unit"))
}

/// Whether a number is below zero.
pub(crate) fn negative(value: Decimal) -> bool {
    value.significand() < 0
}

/// The full name of `name` seen from `scope`: SDFormat's `::` path.
pub(crate) fn scoped(scope: Option<&str>, name: &str) -> String {
    match scope {
        Some(scope) if !scope.is_empty() => format!("{scope}::{name}"),
        _ => name.to_string(),
    }
}

/// Checks that the bodies the joints join form a forest: no body is the
/// child of two joints and no chain of parents comes back to where it
/// started. With `single_root`, as URDF requires, only one body may have no
/// parent. Joints whose ends are not both bodies are left out.
pub(crate) fn check_tree(
    bodies: &[RigidBody],
    joints: &[RigidJoint],
    single_root: bool,
    issues: &mut Vec<ModelIssue>,
) {
    let full = |scope: &Option<String>, name: &str| scoped(scope.as_deref(), name);
    let known: HashSet<String> = bodies
        .iter()
        .filter_map(|body| body.name.as_ref().map(|name| full(&body.scope, name)))
        .collect();
    // Each child's parent and the joint that makes it so.
    let mut parent_of: HashMap<String, (String, u64)> = HashMap::new();
    for joint in joints {
        let (Some(parent), Some(child)) = (&joint.parent, &joint.child) else {
            continue;
        };
        let (parent, child) = (full(&joint.scope, parent), full(&joint.scope, child));
        if !known.contains(&parent) || !known.contains(&child) {
            continue;
        }
        if parent_of.contains_key(&child) {
            issues.push(ModelIssue::MultipleParents {
                offset: joint.offset,
                body: child,
            });
            continue;
        }
        parent_of.insert(child, (parent, joint.offset));
    }

    let mut in_loop: HashSet<String> = HashSet::new();
    for body in bodies {
        let Some(name) = &body.name else { continue };
        let start = full(&body.scope, name);
        if in_loop.contains(&start) {
            continue;
        }
        let mut seen = vec![start.clone()];
        let mut at = start.clone();
        while let Some((parent, _)) = parent_of.get(&at) {
            if *parent == start {
                in_loop.extend(seen);
                // Reported at the joint that makes the body a child.
                issues.push(ModelIssue::KinematicLoop {
                    offset: parent_of[&start].1,
                    body: start.clone(),
                });
                break;
            }
            if seen.contains(parent) {
                // A loop further up, reported from one of its own bodies.
                break;
            }
            seen.push(parent.clone());
            at = parent.clone();
        }
    }

    if single_root {
        let roots = bodies.iter().filter(|body| {
            body.name
                .as_ref()
                .is_some_and(|name| !parent_of.contains_key(&full(&body.scope, name)))
        });
        for body in roots.skip(1) {
            issues.push(ModelIssue::MultipleRoots {
                offset: body.offset,
                body: body.name.clone().unwrap_or_default(),
            });
        }
    }
}

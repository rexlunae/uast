use crate::make_rule::MakeRule;
use std::collections::{BTreeMap, BTreeSet};

/// Everything read from a Makefile and its includes.
#[derive(Debug, Clone)]
pub(crate) struct MakeFile {
    /// The variables at the end of reading.
    pub variables: BTreeMap<String, String>,
    /// Every explicit and pattern rule, in file order.
    pub rules: Vec<MakeRule>,
    /// Targets declared `.PHONY`.
    pub phony: BTreeSet<String>,
    /// The first default target the file defines, before `.DEFAULT_GOAL`.
    pub default_goal: Option<String>,
}

//! A tokenizer's configuration as a grammar: the vocabulary, its merges and its pipeline.
//!
//! A `tokenizer.json` is JSON, and `uast-json` already reads it — as data. What this crate reads is
//! the *grammar* the document states: which algorithm the vocabulary is for, which id addresses each
//! token, which pairs the merge table ranks, which strings are added on top with which flags, and
//! which stages normalize, split, post-process and decode. Those are closed sets stored as strings
//! and positions in the document, which is exactly the difference dialect `19` exists to make.

mod tokenizer_added_token;
mod tokenizer_agreement;
mod tokenizer_component;
mod tokenizer_component_kind;
mod tokenizer_difference;
mod tokenizer_difference_kind;
mod tokenizer_error;
mod tokenizer_file;
mod tokenizer_limits;
mod tokenizer_merge;
mod tokenizer_model_kind;
mod tokenizer_report;
mod tokenizer_stage_role;
mod tokenizer_token;

pub use tokenizer_added_token::TokenizerAddedToken;
pub use tokenizer_agreement::TokenizerAgreement;
pub use tokenizer_component::TokenizerComponent;
pub use tokenizer_component_kind::TokenizerComponentKind;
pub use tokenizer_difference::TokenizerDifference;
pub use tokenizer_error::TokenizerError;
pub use tokenizer_file::TokenizerFile;
pub use tokenizer_limits::TokenizerLimits;
pub use tokenizer_merge::TokenizerMerge;
pub use tokenizer_model_kind::TokenizerModelKind;
pub use tokenizer_stage_role::TokenizerStageRole;
pub use tokenizer_token::TokenizerToken;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}

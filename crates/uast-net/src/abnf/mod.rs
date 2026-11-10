//! ABNF (RFC 5234, with RFC 7405's case-sensitive strings): a protocol's
//! specification as a tree.
//!
//! Text protocols are specified in ABNF, so reading a rule list makes a
//! protocol's grammar as representable as its messages. The tree uses the
//! core vocabulary: the rule list is a `Module`, each rule an `Assignment`
//! naming its rule, alternations and concatenations `Group`s, repetitions
//! and options `Loop`s with their bounds, rule references `Name`s that
//! point at the rule they mean, quoted strings `String`s and numeric and
//! prose values `Literal`s. Comments are comment tokens.

mod abnf_document;
mod abnf_error;
mod abnf_issue;
mod abnf_reader;
mod combinator;
mod core_rules;
mod element;
mod emitter;
mod numeric;
mod parser;
mod rule;

#[cfg(test)]
mod tests;

pub use abnf_document::AbnfDocument;
pub use abnf_error::AbnfError;
pub use abnf_issue::AbnfIssue;
pub use abnf_reader::AbnfReader;

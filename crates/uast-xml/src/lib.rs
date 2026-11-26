//! XML documents as UAST trees.
//!
//! [`XmlParser`] reads XML 1.0 into the `xml` dialect ([`uast_core::XmlNode`]):
//! a lossless tree in which every byte of the document lies in exactly one
//! token and every tag, attribute, text run, reference, comment, CDATA section
//! and processing instruction has the span it was read from. Namespaces are
//! resolved, references are decoded beside their spans, and well-formedness is
//! checked. [`XmlDocument`] reads names, attributes and text back out of the
//! tree for the format readers built on it.

mod open_element;
mod opened;
mod pending_attribute;
mod xml_document;
mod xml_error;
mod xml_parser;
mod xml_reader;

pub use xml_document::XmlDocument;
pub use xml_error::XmlError;
pub use xml_parser::XmlParser;
#[cfg(test)]
mod tests;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}

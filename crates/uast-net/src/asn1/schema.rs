use super::{Component, Kind};

/// What a protocol's ASN.1 module says an element holds, as far as reading
/// it needs: names for components, and how primitives decode. Elements a
/// schema does not describe are still read, named by their universal type.
#[derive(Debug)]
pub enum Schema {
    /// Any element: a universal one read by its type, a constructed one's
    /// elements read the same way, anything else kept as bytes.
    Any,
    /// A primitive element whose contents read as `Kind`.
    Value(Kind),
    /// A SEQUENCE or SET of named components, matched by tag in order.
    Sequence(&'static [Component]),
    /// A SEQUENCE OF or SET OF: every element read as the schema, under the
    /// name.
    SequenceOf(&'static str, &'static Schema),
    /// A CHOICE: the alternative whose tag the element has, under its name.
    Choice(&'static [Component]),
    /// An explicit tag around one element: the tag and the element it holds
    /// become one node.
    Explicit(&'static Schema),
    /// An OCTET STRING (or BIT STRING) whose contents are another element:
    /// an X.509 extension's value, SNMPv3's security parameters.
    Encapsulated(&'static Schema),
}

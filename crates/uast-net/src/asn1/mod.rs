//! ASN.1's basic and distinguished encoding rules (X.690), and the protocols
//! written in them: SNMP, LDAP, Kerberos and X.509 certificates.
//!
//! Every element becomes a field over its bytes. A protocol's schema names
//! the components its module defines and says how primitives decode; what a
//! schema does not describe is still read, by its universal type.

mod asn1_reader;
pub(crate) mod ber_reader;
mod component;
mod element;
mod kerberos;
mod kind;
mod ldap;
mod oid;
mod schema;
mod snmp;
mod tag;
mod tag_class;
pub(crate) mod x509;

#[cfg(test)]
mod tests;

pub use asn1_reader::Asn1;
pub use component::Component;
pub use kerberos::Kerberos;
pub use kind::Kind;
pub use ldap::Ldap;
pub use schema::Schema;
pub use snmp::Snmp;
pub use tag::Tag;
pub use tag_class::TagClass;
pub use x509::X509;

use crate::DissectorTable;

/// Registers the ASN.1 readers.
pub(crate) fn register(table: &mut DissectorTable) {
    table.register(Asn1);
    table.register(Kerberos);
    table.register(Ldap);
    table.register(Snmp);
    table.register(X509);
}

/// Shorthands for the schemas protocols build from.
pub(crate) mod prelude {
    pub(crate) use super::{Component, Kind, Schema, Tag};

    pub(crate) static ANY: Schema = Schema::Any;
    pub(crate) static INTEGER: Schema = Schema::Value(Kind::Integer);
    pub(crate) static UNSIGNED: Schema = Schema::Value(Kind::Unsigned);
    pub(crate) static BOOLEAN: Schema = Schema::Value(Kind::Boolean);
    pub(crate) static NULL: Schema = Schema::Value(Kind::Null);
    pub(crate) static OID: Schema = Schema::Value(Kind::ObjectIdentifier);
    pub(crate) static TEXT: Schema = Schema::Value(Kind::Text);
    pub(crate) static OCTETS: Schema = Schema::Value(Kind::Octets);
    pub(crate) static BITS: Schema = Schema::Value(Kind::Bits);
    pub(crate) static UNIVERSAL: Schema = Schema::Value(Kind::Universal);
    pub(crate) static ADDRESS: Schema = Schema::Value(Kind::Address);

    pub(crate) const fn u(number: u32) -> Tag {
        Tag::universal(number)
    }
    pub(crate) const fn app(number: u32) -> Tag {
        Tag::application(number)
    }
    pub(crate) const fn ctx(number: u32) -> Tag {
        Tag::context(number)
    }

    /// The universal tags components are most often tagged with.
    pub(crate) const BOOL_TAG: Tag = u(1);
    pub(crate) const INT_TAG: Tag = u(2);
    pub(crate) const BITS_TAG: Tag = u(3);
    pub(crate) const OCTETS_TAG: Tag = u(4);
    pub(crate) const OID_TAG: Tag = u(6);
    pub(crate) const ENUM_TAG: Tag = u(10);
    pub(crate) const SEQ_TAG: Tag = u(16);
    pub(crate) const SET_TAG: Tag = u(17);
}

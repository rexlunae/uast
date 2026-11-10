use super::ber_reader::BerReader;
use super::prelude::*;
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// An X.509 version 3 certificate (RFC 5280) in DER: the signed body —
/// serial number, signature algorithm, issuer, validity, subject, public
/// key and extensions — then the algorithm and signature over it. Names are
/// their relative distinguished names, each attribute's type named where it
/// is a well-known one; an extension's value is read as the element it
/// holds.
pub struct X509;

static ALGORITHM: Schema = Schema::Sequence(&[
    Component::new("algorithm", OID_TAG, &OID),
    Component::untagged("parameters", &ANY),
]);

static ATTRIBUTE: Schema = Schema::Sequence(&[
    Component::new("type", OID_TAG, &OID),
    Component::untagged("value", &UNIVERSAL),
]);

static RDN: Schema = Schema::SequenceOf("attribute", &ATTRIBUTE);
static NAME: Schema = Schema::SequenceOf("rdn", &RDN);

static VALIDITY: Schema = Schema::Sequence(&[
    Component::untagged("not_before", &UNIVERSAL),
    Component::untagged("not_after", &UNIVERSAL),
]);

static PUBLIC_KEY_INFO: Schema = Schema::Sequence(&[
    Component::new("algorithm", SEQ_TAG, &ALGORITHM),
    Component::new("subject_public_key", BITS_TAG, &BITS),
]);

static EXTENSION_VALUE: Schema = Schema::Encapsulated(&ANY);

static EXTENSION: Schema = Schema::Sequence(&[
    Component::new("extn_id", OID_TAG, &OID),
    Component::optional("critical", BOOL_TAG, &BOOLEAN),
    Component::new("extn_value", OCTETS_TAG, &EXTENSION_VALUE),
]);

static EXTENSIONS: Schema = Schema::SequenceOf("extension", &EXTENSION);
static E_EXTENSIONS: Schema = Schema::Explicit(&EXTENSIONS);
static E_INTEGER: Schema = Schema::Explicit(&INTEGER);

static TBS_CERTIFICATE: Schema = Schema::Sequence(&[
    Component::optional("version", ctx(0), &E_INTEGER),
    Component::new("serial_number", INT_TAG, &INTEGER),
    Component::new("signature", SEQ_TAG, &ALGORITHM),
    Component::new("issuer", SEQ_TAG, &NAME),
    Component::new("validity", SEQ_TAG, &VALIDITY),
    Component::new("subject", SEQ_TAG, &NAME),
    Component::new("subject_public_key_info", SEQ_TAG, &PUBLIC_KEY_INFO),
    Component::optional("issuer_unique_id", ctx(1), &BITS),
    Component::optional("subject_unique_id", ctx(2), &BITS),
    Component::optional("extensions", ctx(3), &E_EXTENSIONS),
]);

/// The certificate schema, for readers of protocols that carry one.
pub(crate) static CERTIFICATE: Schema = Schema::Sequence(&[
    Component::new("tbs_certificate", SEQ_TAG, &TBS_CERTIFICATE),
    Component::new("signature_algorithm", SEQ_TAG, &ALGORITHM),
    Component::new("signature_value", BITS_TAG, &BITS),
]);

impl Dissector for X509 {
    fn protocol(&self) -> GrammarName {
        "x.509".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let len = unit.len();
        let (node, end) =
            BerReader::new(unit, true).read(0, len, &CERTIFICATE, Some("certificate"))?;
        unit.header.push(node);
        if end != len {
            return Err(NetError::Malformed(format!(
                "{} bytes after the certificate",
                len - end
            )));
        }
        Ok(Handoff::none())
    }
}

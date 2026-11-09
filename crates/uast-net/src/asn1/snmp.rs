use super::asn1_reader::rest;
use super::ber_reader::BerReader;
use super::element::Element;
use super::prelude::*;
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// SNMP versions 1 (RFC 1157), 2c (RFC 1901, 3416) and 3 (RFC 3412, 3414):
/// a version, then a community string and a PDU, or in version 3 a header,
/// the user-based security model's parameters and a scoped PDU (or its
/// encryption). Variable bindings name an object and give its value, typed
/// by SNMP's own application types: addresses, counters, gauges and ticks.
pub struct Snmp;

static VALUE: Schema = Schema::Choice(&[
    Component::new("integer", INT_TAG, &INTEGER),
    Component::new("string", OCTETS_TAG, &UNIVERSAL),
    Component::new("object_id", OID_TAG, &OID),
    Component::new("null", u(5), &NULL),
    Component::new("ip_address", app(0), &ADDRESS),
    Component::new("counter32", app(1), &UNSIGNED),
    Component::new("gauge32", app(2), &UNSIGNED),
    Component::new("time_ticks", app(3), &UNSIGNED),
    Component::new("opaque", app(4), &OCTETS),
    Component::new("counter64", app(6), &UNSIGNED),
    Component::new("no_such_object", ctx(0), &NULL),
    Component::new("no_such_instance", ctx(1), &NULL),
    Component::new("end_of_mib_view", ctx(2), &NULL),
]);

static VARBIND: Schema = Schema::Sequence(&[
    Component::new("name", OID_TAG, &OID),
    Component::untagged("value", &VALUE),
]);

static VARBINDS: Schema = Schema::SequenceOf("varbind", &VARBIND);

static PDU: Schema = Schema::Sequence(&[
    Component::new("request_id", INT_TAG, &INTEGER),
    Component::new("error_status", INT_TAG, &INTEGER),
    Component::new("error_index", INT_TAG, &INTEGER),
    Component::new("variable_bindings", SEQ_TAG, &VARBINDS),
]);

static BULK_PDU: Schema = Schema::Sequence(&[
    Component::new("request_id", INT_TAG, &INTEGER),
    Component::new("non_repeaters", INT_TAG, &INTEGER),
    Component::new("max_repetitions", INT_TAG, &INTEGER),
    Component::new("variable_bindings", SEQ_TAG, &VARBINDS),
]);

static TRAP_V1: Schema = Schema::Sequence(&[
    Component::new("enterprise", OID_TAG, &OID),
    Component::new("agent_addr", app(0), &ADDRESS),
    Component::new("generic_trap", INT_TAG, &INTEGER),
    Component::new("specific_trap", INT_TAG, &INTEGER),
    Component::new("time_stamp", app(3), &UNSIGNED),
    Component::new("variable_bindings", SEQ_TAG, &VARBINDS),
]);

static PDUS: Schema = Schema::Choice(&[
    Component::new("get_request", ctx(0), &PDU),
    Component::new("get_next_request", ctx(1), &PDU),
    Component::new("response", ctx(2), &PDU),
    Component::new("set_request", ctx(3), &PDU),
    Component::new("trap", ctx(4), &TRAP_V1),
    Component::new("get_bulk_request", ctx(5), &BULK_PDU),
    Component::new("inform_request", ctx(6), &PDU),
    Component::new("snmpv2_trap", ctx(7), &PDU),
    Component::new("report", ctx(8), &PDU),
]);

static COMMUNITY_MESSAGE: Schema = Schema::Sequence(&[
    Component::new("version", INT_TAG, &INTEGER),
    Component::new("community", OCTETS_TAG, &UNIVERSAL),
    Component::untagged("data", &PDUS),
]);

static USM: Schema = Schema::Sequence(&[
    Component::new("authoritative_engine_id", OCTETS_TAG, &OCTETS),
    Component::new("authoritative_engine_boots", INT_TAG, &INTEGER),
    Component::new("authoritative_engine_time", INT_TAG, &INTEGER),
    Component::new("user_name", OCTETS_TAG, &TEXT),
    Component::new("authentication_parameters", OCTETS_TAG, &OCTETS),
    Component::new("privacy_parameters", OCTETS_TAG, &OCTETS),
]);

static USM_OCTETS: Schema = Schema::Encapsulated(&USM);

static GLOBAL_DATA: Schema = Schema::Sequence(&[
    Component::new("msg_id", INT_TAG, &INTEGER),
    Component::new("msg_max_size", INT_TAG, &INTEGER),
    Component::new("msg_flags", OCTETS_TAG, &OCTETS),
    Component::new("msg_security_model", INT_TAG, &INTEGER),
]);

static SCOPED_PDU: Schema = Schema::Sequence(&[
    Component::new("context_engine_id", OCTETS_TAG, &OCTETS),
    Component::new("context_name", OCTETS_TAG, &TEXT),
    Component::untagged("data", &PDUS),
]);

static SCOPED_OR_ENCRYPTED: Schema = Schema::Choice(&[
    Component::new("scoped_pdu", SEQ_TAG, &SCOPED_PDU),
    Component::new("encrypted_pdu", OCTETS_TAG, &OCTETS),
]);

static V3_MESSAGE: Schema = Schema::Sequence(&[
    Component::new("version", INT_TAG, &INTEGER),
    Component::new("global_data", SEQ_TAG, &GLOBAL_DATA),
    Component::new("security_parameters", OCTETS_TAG, &USM_OCTETS),
    Component::untagged("data", &SCOPED_OR_ENCRYPTED),
]);

impl Dissector for Snmp {
    fn protocol(&self) -> GrammarName {
        "snmp".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let len = unit.len();
        // The version, the message's first element, picks its layout: 0 is
        // SNMPv1, 1 SNMPv2c, 3 SNMPv3.
        let message = Element::parse(unit.bytes(), 0, len, false, 0)?;
        let version = Element::parse(unit.bytes(), message.contents.start, message.end, false, 1)?;
        let schema = match unit.bytes()[version.contents.clone()] {
            [3] => &V3_MESSAGE,
            [0 | 1] => &COMMUNITY_MESSAGE,
            _ => {
                return Err(NetError::Malformed(format!(
                    "SNMP version {}",
                    crate::address::hex(&unit.bytes()[version.contents.clone()])
                )));
            }
        };
        let (node, end) = BerReader::new(unit, false).read(0, len, schema, Some("message"))?;
        unit.header.push(node);
        Ok(rest(unit, end, self.protocol()))
    }
}

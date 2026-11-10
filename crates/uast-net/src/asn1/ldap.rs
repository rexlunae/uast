use super::asn1_reader::rest;
use super::ber_reader::BerReader;
use super::prelude::*;
use crate::{Dissector, Handoff, NetError, UnitWriter};
use uast_core::GrammarName;

/// LDAP versions 2 (RFC 1777) and 3 (RFC 4511): a message id, one
/// operation tagged by application number, and optional controls. Names and
/// attribute descriptions are text; attribute values are text when they are
/// printable. Messages follow each other with no framing, so the bytes
/// after one are the next.
pub struct Ldap;

static RESULT: Schema = Schema::Sequence(RESULT_COMPONENTS);

const RESULT_COMPONENTS: &[Component] = &[
    Component::new("result_code", ENUM_TAG, &INTEGER),
    Component::new("matched_dn", OCTETS_TAG, &TEXT),
    Component::new("diagnostic_message", OCTETS_TAG, &TEXT),
    Component::optional("referral", ctx(3), &URIS),
];

static URIS: Schema = Schema::SequenceOf("uri", &TEXT);

static SASL: Schema = Schema::Sequence(&[
    Component::new("mechanism", OCTETS_TAG, &TEXT),
    Component::optional("credentials", OCTETS_TAG, &OCTETS),
]);

static AUTHENTICATION: Schema = Schema::Choice(&[
    Component::new("simple", ctx(0), &OCTETS),
    Component::new("sasl", ctx(3), &SASL),
]);

static BIND_REQUEST: Schema = Schema::Sequence(&[
    Component::new("version", INT_TAG, &INTEGER),
    Component::new("name", OCTETS_TAG, &TEXT),
    Component::untagged("authentication", &AUTHENTICATION),
]);

static BIND_RESPONSE: Schema = Schema::Sequence(&[
    RESULT_COMPONENTS[0],
    RESULT_COMPONENTS[1],
    RESULT_COMPONENTS[2],
    RESULT_COMPONENTS[3],
    Component::optional("server_sasl_creds", ctx(7), &OCTETS),
]);

static ASSERTION: Schema = Schema::Sequence(&[
    Component::new("attribute_desc", OCTETS_TAG, &TEXT),
    Component::new("assertion_value", OCTETS_TAG, &UNIVERSAL),
]);

static SUBSTRING: Schema = Schema::Choice(&[
    Component::new("initial", ctx(0), &TEXT),
    Component::new("any", ctx(1), &TEXT),
    Component::new("final", ctx(2), &TEXT),
]);

static SUBSTRINGS: Schema = Schema::Sequence(&[
    Component::new("type", OCTETS_TAG, &TEXT),
    Component::new("substrings", SEQ_TAG, &SUBSTRING_LIST),
]);

static SUBSTRING_LIST: Schema = Schema::SequenceOf("substring", &SUBSTRING);

static MATCHING_RULE: Schema = Schema::Sequence(&[
    Component::optional("matching_rule", ctx(1), &TEXT),
    Component::optional("type", ctx(2), &TEXT),
    Component::new("match_value", ctx(3), &UNIVERSAL),
    Component::optional("dn_attributes", ctx(4), &BOOLEAN),
]);

static FILTERS: Schema = Schema::SequenceOf("filter", &FILTER);

static NOT: Schema = Schema::Explicit(&FILTER);

static FILTER: Schema = Schema::Choice(&[
    Component::new("and", ctx(0), &FILTERS),
    Component::new("or", ctx(1), &FILTERS),
    Component::new("not", ctx(2), &NOT),
    Component::new("equality_match", ctx(3), &ASSERTION),
    Component::new("substrings", ctx(4), &SUBSTRINGS),
    Component::new("greater_or_equal", ctx(5), &ASSERTION),
    Component::new("less_or_equal", ctx(6), &ASSERTION),
    Component::new("present", ctx(7), &TEXT),
    Component::new("approx_match", ctx(8), &ASSERTION),
    Component::new("extensible_match", ctx(9), &MATCHING_RULE),
]);

static ATTRIBUTE_NAMES: Schema = Schema::SequenceOf("attribute", &TEXT);

static SEARCH_REQUEST: Schema = Schema::Sequence(&[
    Component::new("base_object", OCTETS_TAG, &TEXT),
    Component::new("scope", ENUM_TAG, &INTEGER),
    Component::new("deref_aliases", ENUM_TAG, &INTEGER),
    Component::new("size_limit", INT_TAG, &INTEGER),
    Component::new("time_limit", INT_TAG, &INTEGER),
    Component::new("types_only", BOOL_TAG, &BOOLEAN),
    Component::untagged("filter", &FILTER),
    Component::new("attributes", SEQ_TAG, &ATTRIBUTE_NAMES),
]);

static VALUES: Schema = Schema::SequenceOf("value", &UNIVERSAL);

static ATTRIBUTE: Schema = Schema::Sequence(&[
    Component::new("type", OCTETS_TAG, &TEXT),
    Component::new("vals", SET_TAG, &VALUES),
]);

static ATTRIBUTES: Schema = Schema::SequenceOf("attribute", &ATTRIBUTE);

static SEARCH_RESULT_ENTRY: Schema = Schema::Sequence(&[
    Component::new("object_name", OCTETS_TAG, &TEXT),
    Component::new("attributes", SEQ_TAG, &ATTRIBUTES),
]);

static CHANGE: Schema = Schema::Sequence(&[
    Component::new("operation", ENUM_TAG, &INTEGER),
    Component::new("modification", SEQ_TAG, &ATTRIBUTE),
]);

static CHANGES: Schema = Schema::SequenceOf("change", &CHANGE);

static MODIFY_REQUEST: Schema = Schema::Sequence(&[
    Component::new("object", OCTETS_TAG, &TEXT),
    Component::new("changes", SEQ_TAG, &CHANGES),
]);

static ADD_REQUEST: Schema = Schema::Sequence(&[
    Component::new("entry", OCTETS_TAG, &TEXT),
    Component::new("attributes", SEQ_TAG, &ATTRIBUTES),
]);

static MODIFY_DN_REQUEST: Schema = Schema::Sequence(&[
    Component::new("entry", OCTETS_TAG, &TEXT),
    Component::new("new_rdn", OCTETS_TAG, &TEXT),
    Component::new("delete_old_rdn", BOOL_TAG, &BOOLEAN),
    Component::optional("new_superior", ctx(0), &TEXT),
]);

static COMPARE_REQUEST: Schema = Schema::Sequence(&[
    Component::new("entry", OCTETS_TAG, &TEXT),
    Component::new("ava", SEQ_TAG, &ASSERTION),
]);

static EXTENDED_REQUEST: Schema = Schema::Sequence(&[
    Component::new("request_name", ctx(0), &TEXT),
    Component::optional("request_value", ctx(1), &OCTETS),
]);

static EXTENDED_RESPONSE: Schema = Schema::Sequence(&[
    RESULT_COMPONENTS[0],
    RESULT_COMPONENTS[1],
    RESULT_COMPONENTS[2],
    RESULT_COMPONENTS[3],
    Component::optional("response_name", ctx(10), &TEXT),
    Component::optional("response_value", ctx(11), &OCTETS),
]);

static INTERMEDIATE_RESPONSE: Schema = Schema::Sequence(&[
    Component::optional("response_name", ctx(0), &TEXT),
    Component::optional("response_value", ctx(1), &OCTETS),
]);

static OPERATION: Schema = Schema::Choice(&[
    Component::new("bind_request", app(0), &BIND_REQUEST),
    Component::new("bind_response", app(1), &BIND_RESPONSE),
    Component::new("unbind_request", app(2), &NULL),
    Component::new("search_request", app(3), &SEARCH_REQUEST),
    Component::new("search_result_entry", app(4), &SEARCH_RESULT_ENTRY),
    Component::new("search_result_done", app(5), &RESULT),
    Component::new("modify_request", app(6), &MODIFY_REQUEST),
    Component::new("modify_response", app(7), &RESULT),
    Component::new("add_request", app(8), &ADD_REQUEST),
    Component::new("add_response", app(9), &RESULT),
    Component::new("del_request", app(10), &TEXT),
    Component::new("del_response", app(11), &RESULT),
    Component::new("modify_dn_request", app(12), &MODIFY_DN_REQUEST),
    Component::new("modify_dn_response", app(13), &RESULT),
    Component::new("compare_request", app(14), &COMPARE_REQUEST),
    Component::new("compare_response", app(15), &RESULT),
    Component::new("abandon_request", app(16), &INTEGER),
    Component::new("search_result_reference", app(19), &URIS),
    Component::new("extended_request", app(23), &EXTENDED_REQUEST),
    Component::new("extended_response", app(24), &EXTENDED_RESPONSE),
    Component::new("intermediate_response", app(25), &INTERMEDIATE_RESPONSE),
]);

static CONTROL: Schema = Schema::Sequence(&[
    Component::new("control_type", OCTETS_TAG, &TEXT),
    Component::optional("criticality", BOOL_TAG, &BOOLEAN),
    Component::optional("control_value", OCTETS_TAG, &OCTETS),
]);

static CONTROLS: Schema = Schema::SequenceOf("control", &CONTROL);

static MESSAGE: Schema = Schema::Sequence(&[
    Component::new("message_id", INT_TAG, &INTEGER),
    Component::untagged("protocol_op", &OPERATION),
    Component::optional("controls", ctx(0), &CONTROLS),
]);

impl Dissector for Ldap {
    fn protocol(&self) -> GrammarName {
        "ldap".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let len = unit.len();
        let (node, end) = BerReader::new(unit, false).read(0, len, &MESSAGE, Some("message"))?;
        unit.header.push(node);
        Ok(rest(unit, end, self.protocol()))
    }
}

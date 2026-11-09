use super::asn1_reader::rest;
use super::ber_reader::BerReader;
use super::prelude::*;
use crate::{Dissector, Handoff, NetError, Transport, UnitWriter};
use uast_core::GrammarName;

/// Kerberos version 5 (RFC 4120): ticket requests and replies to the KDC,
/// application requests and replies, errors, and the safe, private and
/// credential messages, each tagged by application number. Encrypted parts
/// stay bytes with the encryption type and key version that seal them.
///
/// Over TCP each message follows a four-byte length (RFC 4120 §7.2.2),
/// whose top bit is reserved and must be clear; over UDP the message
/// stands alone.
pub struct Kerberos;

static TIME: Schema = Schema::Explicit(&UNIVERSAL);
static E_INTEGER: Schema = Schema::Explicit(&INTEGER);
static E_TEXT: Schema = Schema::Explicit(&TEXT);
static E_OCTETS: Schema = Schema::Explicit(&OCTETS);
static E_BITS: Schema = Schema::Explicit(&BITS);

static NAMES: Schema = Schema::SequenceOf("name", &TEXT);
static E_NAMES: Schema = Schema::Explicit(&NAMES);

static PRINCIPAL: Schema = Schema::Sequence(&[
    Component::new("name_type", ctx(0), &E_INTEGER),
    Component::new("name_string", ctx(1), &E_NAMES),
]);
static E_PRINCIPAL: Schema = Schema::Explicit(&PRINCIPAL);

static ENCRYPTED: Schema = Schema::Sequence(&[
    Component::new("etype", ctx(0), &E_INTEGER),
    Component::optional("kvno", ctx(1), &E_INTEGER),
    Component::new("cipher", ctx(2), &E_OCTETS),
]);
static E_ENCRYPTED: Schema = Schema::Explicit(&ENCRYPTED);

static TICKET_BODY: Schema = Schema::Sequence(&[
    Component::new("tkt_vno", ctx(0), &E_INTEGER),
    Component::new("realm", ctx(1), &E_TEXT),
    Component::new("sname", ctx(2), &E_PRINCIPAL),
    Component::new("enc_part", ctx(3), &E_ENCRYPTED),
]);
/// `Ticket ::= [APPLICATION 1] SEQUENCE`, an explicit tag.
static TICKET: Schema = Schema::Explicit(&TICKET_BODY);
static E_TICKET: Schema = Schema::Explicit(&TICKET);
static TICKETS: Schema = Schema::SequenceOf("ticket", &TICKET);
static E_TICKETS: Schema = Schema::Explicit(&TICKETS);

static PA_DATA: Schema = Schema::Sequence(&[
    Component::new("padata_type", ctx(1), &E_INTEGER),
    Component::new("padata_value", ctx(2), &E_OCTETS),
]);
static PA_DATAS: Schema = Schema::SequenceOf("pa_data", &PA_DATA);
static E_PA_DATAS: Schema = Schema::Explicit(&PA_DATAS);

static HOST_ADDRESS: Schema = Schema::Sequence(&[
    Component::new("addr_type", ctx(0), &E_INTEGER),
    Component::new("address", ctx(1), &E_OCTETS),
]);
static ADDRESSES: Schema = Schema::SequenceOf("address", &HOST_ADDRESS);
static E_ADDRESSES: Schema = Schema::Explicit(&ADDRESSES);

static ETYPES: Schema = Schema::SequenceOf("etype", &INTEGER);
static E_ETYPES: Schema = Schema::Explicit(&ETYPES);

static REQUEST_BODY: Schema = Schema::Sequence(&[
    Component::new("kdc_options", ctx(0), &E_BITS),
    Component::optional("cname", ctx(1), &E_PRINCIPAL),
    Component::new("realm", ctx(2), &E_TEXT),
    Component::optional("sname", ctx(3), &E_PRINCIPAL),
    Component::optional("from", ctx(4), &TIME),
    Component::new("till", ctx(5), &TIME),
    Component::optional("rtime", ctx(6), &TIME),
    Component::new("nonce", ctx(7), &E_INTEGER),
    Component::new("etype", ctx(8), &E_ETYPES),
    Component::optional("addresses", ctx(9), &E_ADDRESSES),
    Component::optional("enc_authorization_data", ctx(10), &E_ENCRYPTED),
    Component::optional("additional_tickets", ctx(11), &E_TICKETS),
]);
static E_REQUEST_BODY: Schema = Schema::Explicit(&REQUEST_BODY);

static KDC_REQUEST: Schema = Schema::Sequence(&[
    Component::new("pvno", ctx(1), &E_INTEGER),
    Component::new("msg_type", ctx(2), &E_INTEGER),
    Component::optional("padata", ctx(3), &E_PA_DATAS),
    Component::new("req_body", ctx(4), &E_REQUEST_BODY),
]);

static KDC_REPLY: Schema = Schema::Sequence(&[
    Component::new("pvno", ctx(0), &E_INTEGER),
    Component::new("msg_type", ctx(1), &E_INTEGER),
    Component::optional("padata", ctx(2), &E_PA_DATAS),
    Component::new("crealm", ctx(3), &E_TEXT),
    Component::new("cname", ctx(4), &E_PRINCIPAL),
    Component::new("ticket", ctx(5), &E_TICKET),
    Component::new("enc_part", ctx(6), &E_ENCRYPTED),
]);

static AP_REQUEST: Schema = Schema::Sequence(&[
    Component::new("pvno", ctx(0), &E_INTEGER),
    Component::new("msg_type", ctx(1), &E_INTEGER),
    Component::new("ap_options", ctx(2), &E_BITS),
    Component::new("ticket", ctx(3), &E_TICKET),
    Component::new("authenticator", ctx(4), &E_ENCRYPTED),
]);

static AP_REPLY: Schema = Schema::Sequence(&[
    Component::new("pvno", ctx(0), &E_INTEGER),
    Component::new("msg_type", ctx(1), &E_INTEGER),
    Component::new("enc_part", ctx(2), &E_ENCRYPTED),
]);

static SAFE: Schema = Schema::Sequence(&[
    Component::new("pvno", ctx(0), &E_INTEGER),
    Component::new("msg_type", ctx(1), &E_INTEGER),
    Component::new("safe_body", ctx(2), &ANY),
    Component::new("cksum", ctx(3), &ANY),
]);

static PRIVATE: Schema = Schema::Sequence(&[
    Component::new("pvno", ctx(0), &E_INTEGER),
    Component::new("msg_type", ctx(1), &E_INTEGER),
    Component::new("enc_part", ctx(3), &E_ENCRYPTED),
]);

static CREDENTIALS: Schema = Schema::Sequence(&[
    Component::new("pvno", ctx(0), &E_INTEGER),
    Component::new("msg_type", ctx(1), &E_INTEGER),
    Component::new("tickets", ctx(2), &E_TICKETS),
    Component::new("enc_part", ctx(3), &E_ENCRYPTED),
]);

static ERROR: Schema = Schema::Sequence(&[
    Component::new("pvno", ctx(0), &E_INTEGER),
    Component::new("msg_type", ctx(1), &E_INTEGER),
    Component::optional("ctime", ctx(2), &TIME),
    Component::optional("cusec", ctx(3), &E_INTEGER),
    Component::new("stime", ctx(4), &TIME),
    Component::new("susec", ctx(5), &E_INTEGER),
    Component::new("error_code", ctx(6), &E_INTEGER),
    Component::optional("crealm", ctx(7), &E_TEXT),
    Component::optional("cname", ctx(8), &E_PRINCIPAL),
    Component::new("realm", ctx(9), &E_TEXT),
    Component::new("sname", ctx(10), &E_PRINCIPAL),
    Component::optional("e_text", ctx(11), &E_TEXT),
    Component::optional("e_data", ctx(12), &E_OCTETS),
]);

static E_KDC_REQUEST: Schema = Schema::Explicit(&KDC_REQUEST);
static E_KDC_REPLY: Schema = Schema::Explicit(&KDC_REPLY);
static E_AP_REQUEST: Schema = Schema::Explicit(&AP_REQUEST);
static E_AP_REPLY: Schema = Schema::Explicit(&AP_REPLY);
static E_SAFE: Schema = Schema::Explicit(&SAFE);
static E_PRIVATE: Schema = Schema::Explicit(&PRIVATE);
static E_CREDENTIALS: Schema = Schema::Explicit(&CREDENTIALS);
static E_ERROR: Schema = Schema::Explicit(&ERROR);

static MESSAGE: Schema = Schema::Choice(&[
    Component::new("as_req", app(10), &E_KDC_REQUEST),
    Component::new("as_rep", app(11), &E_KDC_REPLY),
    Component::new("tgs_req", app(12), &E_KDC_REQUEST),
    Component::new("tgs_rep", app(13), &E_KDC_REPLY),
    Component::new("ap_req", app(14), &E_AP_REQUEST),
    Component::new("ap_rep", app(15), &E_AP_REPLY),
    Component::new("krb_safe", app(20), &E_SAFE),
    Component::new("krb_priv", app(21), &E_PRIVATE),
    Component::new("krb_cred", app(22), &E_CREDENTIALS),
    Component::new("krb_error", app(30), &E_ERROR),
]);

impl Dissector for Kerberos {
    fn protocol(&self) -> GrammarName {
        "kerberos".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        let (start, limit) = if unit.transport() == Some(Transport::Tcp) {
            let mark = unit.u32(0)?;
            if mark & 0x8000_0000 != 0 {
                return Err(NetError::Malformed(
                    "Kerberos record mark sets its reserved bit".into(),
                ));
            }
            let length = mark as usize;
            unit.field("length", 0..4, length as u64)?;
            let limit = 4usize.saturating_add(length);
            if limit > unit.len() {
                return Err(NetError::Truncated {
                    offset: 4,
                    needed: length,
                    available: unit.len() - 4,
                });
            }
            (4, limit)
        } else {
            (0, unit.len())
        };
        let (node, end) = BerReader::new(unit, false).read(start, limit, &MESSAGE, None)?;
        unit.header.push(node);
        if end != limit {
            return Err(NetError::Malformed(format!(
                "Kerberos message ends at {end}, before its length's {limit}"
            )));
        }
        Ok(rest(unit, end, self.protocol()))
    }
}

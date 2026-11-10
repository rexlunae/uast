use super::dns_family::DnsFamily;
use super::names::Names;
use crate::address::{hex, ipv4, ipv6};
use crate::internet::bits;
use crate::{Demux, Dissector, Handoff, NetError, Transport, UnitWriter};
use uast_core::{Grammar, GrammarName, NodeId};

/// DNS (RFC 1035) and the two protocols written in its message format:
/// multicast DNS (RFC 6762), whose class's top bit asks for a unicast reply
/// or flushes a cache, and LLMNR (RFC 4795), whose flags differ.
///
/// A message is a header — an id, flags packed in a word, four counts — then
/// its question, answer, authority and additional sections, each an option
/// holding its records as options. A record's name is a field of labels; a
/// compression pointer is a field whose `target` refers to the label it
/// points at. Record data is read for A, NS, CNAME, SOA, PTR, MX, TXT, AAAA,
/// SRV and the EDNS OPT pseudo-record, and kept as hex otherwise. The
/// NetBIOS name service (RFC 1002) is this format too, with encoded names.
/// Over TCP a message is preceded by its two-byte length, and the messages
/// after it in the stream are its payload.
pub struct Dns {
    family: DnsFamily,
}

impl Dns {
    /// DNS, multicast DNS and Link-Local Multicast Name Resolution.
    pub fn all() -> [Self; 3] {
        [DnsFamily::Dns, DnsFamily::Mdns, DnsFamily::Llmnr].map(|family| Self { family })
    }

    /// The NetBIOS name service, which [`NetBios`](super::NetBios) reads with this.
    pub(crate) fn netbios_names() -> Self {
        Self {
            family: DnsFamily::NetbiosNames,
        }
    }
}

const SECTIONS: [&str; 4] = ["question", "answer", "authority", "additional"];

impl Dissector for Dns {
    fn protocol(&self) -> GrammarName {
        self.family.name()
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        // Over TCP, a two-byte length comes first, and the message is that
        // long; what follows it is the next message.
        let (base, end) = if unit.transport() == Some(Transport::Tcp) {
            let length = usize::from(unit.u16(0)?);
            unit.field("length", 0..2, length as u64)?;
            if 2 + length > unit.len() {
                return Err(NetError::Truncated {
                    offset: 2,
                    needed: length,
                    available: unit.len() - 2,
                });
            }
            (2, 2 + length)
        } else {
            (0, unit.len())
        };
        unit.field("id", base..base + 2, unit.u16(base)?)?;
        let flags = base + 2..base + 4;
        if self.family == DnsFamily::NetbiosNames {
            unit.packed(
                "flags",
                flags,
                &[
                    ("response", bits(0, 1)),
                    ("opcode", bits(1, 4)),
                    ("aa", bits(5, 1)),
                    ("tc", bits(6, 1)),
                    ("rd", bits(7, 1)),
                    ("ra", bits(8, 1)),
                    ("z", bits(9, 2)),
                    ("broadcast", bits(11, 1)),
                    ("rcode", bits(12, 4)),
                ],
            )?;
        } else if self.family == DnsFamily::Llmnr {
            unit.packed(
                "flags",
                flags,
                &[
                    ("qr", bits(0, 1)),
                    ("opcode", bits(1, 4)),
                    ("conflict", bits(5, 1)),
                    ("tc", bits(6, 1)),
                    ("tentative", bits(7, 1)),
                    ("z", bits(8, 4)),
                    ("rcode", bits(12, 4)),
                ],
            )?;
        } else {
            unit.packed(
                "flags",
                flags,
                &[
                    ("qr", bits(0, 1)),
                    ("opcode", bits(1, 4)),
                    ("aa", bits(5, 1)),
                    ("tc", bits(6, 1)),
                    ("rd", bits(7, 1)),
                    ("ra", bits(8, 1)),
                    ("z", bits(9, 1)),
                    ("ad", bits(10, 1)),
                    ("cd", bits(11, 1)),
                    ("rcode", bits(12, 4)),
                ],
            )?;
        }
        let mut counts = [0usize; 4];
        for (index, name) in ["qdcount", "ancount", "nscount", "arcount"]
            .into_iter()
            .enumerate()
        {
            let at = base + 4 + index * 2;
            counts[index] = usize::from(unit.u16(at)?);
            unit.field(name, at..at + 2, counts[index] as u64)?;
        }
        let mut names = if self.family == DnsFamily::NetbiosNames {
            Names::netbios()
        } else {
            Names::default()
        }
        .from(base);
        let mut at = base + 12;
        for (index, section) in SECTIONS.into_iter().enumerate() {
            if counts[index] == 0 {
                continue;
            }
            let start = at;
            let mut records = Vec::new();
            for _ in 0..counts[index] {
                let (record, end) = self.record(unit, &mut names, at, index == 0)?;
                records.push(record);
                at = end;
            }
            unit.option(section, start..at, &records)?;
        }
        if at > end {
            return Err(NetError::Malformed(format!(
                "records run to {at}, past the message's end at {end}"
            )));
        }
        if at < end {
            let extra = hex(unit.slice(at..end)?);
            unit.trailer("extra", at..end, extra)?;
        }
        if end < unit.len() {
            return Ok(Handoff::to(
                end..unit.len(),
                Demux::Grammar(Grammar::new(self.family.name())),
            ));
        }
        Ok(Handoff::none())
    }
}

impl Dns {
    /// One question (a name, type and class) or resource record (also a TTL
    /// and data), as an option whose kind is its type.
    fn record(
        &self,
        unit: &mut UnitWriter<'_>,
        names: &mut Names,
        at: usize,
        question: bool,
    ) -> Result<(NodeId, usize), NetError> {
        let (name, _, mut cursor) = names.read(unit, "name", at)?;
        let kind = unit.u16(cursor)?;
        let class = unit.u16(cursor + 2)?;
        let mut fields = vec![name, unit.make_field("type", cursor..cursor + 2, kind)?];
        let multicast = self.family == DnsFamily::Mdns;
        if multicast {
            let flag = if question {
                "unicast_response"
            } else {
                "cache_flush"
            };
            fields.push(unit.make_bit_field(
                flag,
                cursor + 2..cursor + 4,
                bits(0, 1),
                class >> 15,
            )?);
            fields.push(unit.make_bit_field(
                "class",
                cursor + 2..cursor + 4,
                bits(1, 15),
                class & 0x7FFF,
            )?);
        } else {
            fields.push(unit.make_field("class", cursor + 2..cursor + 4, class)?);
        }
        cursor += 4;
        if !question {
            if kind == 41 {
                // EDNS (RFC 6891): the class is the UDP payload size and the
                // TTL holds the extended rcode, version and flags.
                fields.push(unit.make_field(
                    "extended_rcode",
                    cursor..cursor + 1,
                    unit.u8(cursor)?,
                )?);
                fields.push(unit.make_field(
                    "version",
                    cursor + 1..cursor + 2,
                    unit.u8(cursor + 1)?,
                )?);
                fields.push(unit.make_field(
                    "edns_flags",
                    cursor + 2..cursor + 4,
                    unit.u16(cursor + 2)?,
                )?);
            } else {
                fields.push(unit.make_field("ttl", cursor..cursor + 4, unit.u32(cursor)?)?);
            }
            let length = usize::from(unit.u16(cursor + 4)?);
            fields.push(unit.make_field("rdlength", cursor + 4..cursor + 6, length as u64)?);
            cursor += 6;
            let data = cursor..cursor + length;
            unit.slice(data.clone())?;
            fields.extend(rdata(unit, names, kind, data.clone())?);
            cursor = data.end;
        }
        Ok((unit.make_option(kind, at..cursor, &fields)?, cursor))
    }
}

/// A record's data, by type.
fn rdata(
    unit: &mut UnitWriter<'_>,
    names: &mut Names,
    kind: u16,
    data: std::ops::Range<usize>,
) -> Result<Vec<NodeId>, NetError> {
    let at = data.start;
    let bytes = unit.slice(data.clone())?;
    let mut fields = Vec::new();
    let mut name = |unit: &mut UnitWriter<'_>,
                    fields: &mut Vec<NodeId>,
                    field: &str,
                    at: usize|
     -> Result<usize, NetError> {
        let (node, _, end) = names.read(unit, field, at)?;
        fields.push(node);
        Ok(end)
    };
    let end = match (kind, data.len()) {
        (_, 0) => at,
        (1, 4) => {
            fields.push(unit.make_field("address", data.clone(), ipv4(bytes).expect("4 bytes"))?);
            data.end
        }
        (28, 16) => {
            fields.push(unit.make_field(
                "address",
                data.clone(),
                ipv6(bytes).expect("16 bytes"),
            )?);
            data.end
        }
        (2 | 5 | 12, _) => name(unit, &mut fields, "target", at)?,
        (15, _) => {
            let preference = unit.u16(at)?;
            let end = name(unit, &mut fields, "exchange", at + 2)?;
            fields.insert(0, unit.make_field("preference", at..at + 2, preference)?);
            end
        }
        (33, _) => {
            let numbers = [unit.u16(at)?, unit.u16(at + 2)?, unit.u16(at + 4)?];
            let end = name(unit, &mut fields, "target", at + 6)?;
            for (index, label) in ["priority", "weight", "port"].into_iter().enumerate().rev() {
                let start = at + index * 2;
                fields.insert(0, unit.make_field(label, start..start + 2, numbers[index])?);
            }
            end
        }
        (6, _) => {
            let after_m = name(unit, &mut fields, "mname", at)?;
            let after_r = name(unit, &mut fields, "rname", after_m)?;
            for (index, label) in ["serial", "refresh", "retry", "expire", "minimum"]
                .into_iter()
                .enumerate()
            {
                let start = after_r + index * 4;
                fields.push(unit.make_field(label, start..start + 4, unit.u32(start)?)?);
            }
            after_r + 20
        }
        (16, _) => {
            let mut cursor = at;
            while cursor < data.end {
                let length = usize::from(unit.u8(cursor)?);
                let string = String::from_utf8_lossy(unit.slice(cursor + 1..cursor + 1 + length)?)
                    .into_owned();
                fields.push(unit.make_field("text", cursor..cursor + 1 + length, string)?);
                cursor += 1 + length;
            }
            cursor
        }
        (41, _) => {
            let mut cursor = at;
            while cursor < data.end {
                let code = unit.u16(cursor)?;
                let length = usize::from(unit.u16(cursor + 2)?);
                let value = cursor + 4..cursor + 4 + length;
                let mut parts = vec![
                    unit.make_field("code", cursor..cursor + 2, code)?,
                    unit.make_field("length", cursor + 2..cursor + 4, length as u64)?,
                ];
                if length > 0 {
                    parts.push(unit.make_field(
                        "data",
                        value.clone(),
                        hex(unit.slice(value.clone())?),
                    )?);
                }
                fields.push(unit.make_option(code, cursor..value.end, &parts)?);
                cursor = value.end;
            }
            cursor
        }
        _ => {
            fields.push(unit.make_field("data", data.clone(), hex(bytes))?);
            data.end
        }
    };
    if end != data.end {
        return Err(NetError::Malformed(format!(
            "type {kind} data at {at} is {} bytes and its fields {}",
            data.len(),
            end - at
        )));
    }
    Ok(fields)
}

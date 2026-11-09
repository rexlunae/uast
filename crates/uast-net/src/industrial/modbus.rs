use crate::wire::{bytes, each_message, number};
use crate::{Dissector, FieldValue, Handoff, NetError, PayloadReason, PortNumber, UnitWriter};
use std::ops::Range;
use uast_core::{GrammarName, NodeId, WireNode};

/// Modbus TCP (Modbus Application Protocol 1.1b3 and its TCP
/// implementation guide): each application data unit a message — the MBAP
/// header's transaction, protocol, length and unit, then the function and
/// its data. Reads of coils, inputs and registers, single and multiple
/// writes, and exceptions are read field by field; a request and its
/// response are told apart by direction when ports say it and otherwise by
/// their lengths, since a function code is the
/// same both ways. Other functions' data stays bytes.
pub struct Modbus;

impl Dissector for Modbus {
    fn protocol(&self) -> GrammarName {
        "modbus".parse().expect("listed")
    }

    fn dissect(&self, unit: &mut UnitWriter<'_>) -> Result<Handoff, NetError> {
        // A response comes from the Modbus port. Without ports, or
        // with both ends on it, the direction is unknown, and only lengths
        // tell the two apart.
        let port = PortNumber(502);
        let response = unit
            .ports()
            .filter(|[source, destination]| source != destination)
            .map(|[source, _]| source == port);
        each_message(unit, 0, |unit, at| adu(unit, at, response))
    }
}

fn adu(
    unit: &mut UnitWriter<'_>,
    at: usize,
    response: Option<bool>,
) -> Result<(NodeId, usize), NetError> {
    let protocol = unit.u16(at + 2)?;
    let length = usize::from(unit.u16(at + 4)?);
    if protocol != 0 || length < 2 {
        return Err(NetError::Malformed(format!(
            "a Modbus header for protocol {protocol} of {length} bytes"
        )));
    }
    let mut children = vec![
        number(unit, "transaction_id", at, 2)?.0,
        number(unit, "protocol_id", at + 2, 2)?.0,
        number(unit, "length", at + 4, 2)?.0,
        number(unit, "unit_id", at + 6, 1)?.0,
    ];
    let end = at + 6 + length;
    let function = unit.u8(at + 7)?;
    let name = function_name(function & 0x7F).unwrap_or("function");
    let name = if function & 0x80 != 0 {
        "exception"
    } else {
        name
    };
    if end > unit.len() {
        children.push(unit.make_payload(at + 7..unit.len(), PayloadReason::Fragment, None)?);
        let len = unit.len();
        return Ok((message(unit, name, at..len, &children)?, len));
    }
    children.push(number(unit, "function_code", at + 7, 1)?.0);
    let data = at + 8..end;
    children.extend(crate::wire::or_bytes(unit, "data", data.clone(), |unit| {
        pdu(unit, function, data, response)
    })?);
    Ok((message(unit, name, at..end, &children)?, end))
}

fn message(
    unit: &mut UnitWriter<'_>,
    name: &str,
    range: Range<usize>,
    children: &[NodeId],
) -> Result<NodeId, NetError> {
    unit.node(
        WireNode::Message,
        range,
        vec![
            ("name", FieldValue::Text(name.into())),
            ("language", FieldValue::Text("code:modbus".into())),
        ],
        children,
    )
}

fn function_name(function: u8) -> Option<&'static str> {
    Some(match function {
        1 => "read_coils",
        2 => "read_discrete_inputs",
        3 => "read_holding_registers",
        4 => "read_input_registers",
        5 => "write_single_coil",
        6 => "write_single_register",
        7 => "read_exception_status",
        8 => "diagnostics",
        11 => "get_comm_event_counter",
        12 => "get_comm_event_log",
        15 => "write_multiple_coils",
        16 => "write_multiple_registers",
        17 => "report_server_id",
        20 => "read_file_record",
        21 => "write_file_record",
        22 => "mask_write_register",
        23 => "read_write_multiple_registers",
        24 => "read_fifo_queue",
        43 => "encapsulated_interface_transport",
        _ => return None,
    })
}

/// A function's data.
fn pdu(
    unit: &mut UnitWriter<'_>,
    function: u8,
    data: Range<usize>,
    response: Option<bool>,
) -> Result<Vec<NodeId>, NetError> {
    let at = data.start;
    let len = data.len();
    let mut nodes = Vec::new();
    let mut next = at;
    match function {
        0x81..=0xFF => {
            nodes.push(number(unit, "exception_code", at, 1)?.0);
            next = at + 1;
        }
        // Four bytes are a request's address and quantity, or a response
        // to a read of coils or inputs that returns three status bytes.
        1..=4 if len == 4 && response != Some(true) => {
            nodes.push(number(unit, "starting_address", at, 2)?.0);
            nodes.push(number(unit, "quantity", at + 2, 2)?.0);
            next = at + 4;
        }
        1..=4 => {
            let (field, count) = number(unit, "byte_count", at, 1)?;
            nodes.push(field);
            next = at + 1;
            if count as usize != len - 1 {
                return Err(NetError::Malformed("a Modbus byte count".into()));
            }
            if function >= 3 {
                for start in (next..data.end).step_by(2) {
                    nodes.push(number(unit, "register_value", start, 2)?.0);
                }
            } else {
                for start in next..data.end {
                    nodes.push(number(unit, "coil_status", start, 1)?.0);
                }
            }
            next = data.end;
        }
        5 | 6 => {
            nodes.push(number(unit, "output_address", at, 2)?.0);
            nodes.push(number(unit, "output_value", at + 2, 2)?.0);
            next = at + 4;
        }
        15 | 16 if len == 4 => {
            nodes.push(number(unit, "starting_address", at, 2)?.0);
            nodes.push(number(unit, "quantity", at + 2, 2)?.0);
            next = at + 4;
        }
        15 | 16 => {
            nodes.push(number(unit, "starting_address", at, 2)?.0);
            nodes.push(number(unit, "quantity", at + 2, 2)?.0);
            let (field, count) = number(unit, "byte_count", at + 4, 1)?;
            nodes.push(field);
            next = at + 5;
            if next + count as usize != data.end {
                return Err(NetError::Malformed("a Modbus byte count".into()));
            }
            if function == 16 {
                for start in (next..data.end).step_by(2) {
                    nodes.push(number(unit, "register_value", start, 2)?.0);
                }
                next = data.end;
            }
        }
        _ => {}
    }
    if next < data.end {
        nodes.push(bytes(unit, "data", next..data.end)?);
    }
    Ok(nodes)
}

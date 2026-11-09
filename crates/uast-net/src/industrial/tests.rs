//! Messages built with scapy and by hand, checked against `tshark -V`.

use crate::test_support::{fact, field_values, int, message_names, pairs, read, stack};
use uast_core::AttributeValue;

#[test]
fn a_modbus_read_and_its_response() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000034000100004006f6bfc0000201c0000202c35201f60000
         0001000000015018200034fa00000001000000061103006b0003",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "modbus"]);
    assert_eq!(
        message_names(&tree),
        pairs(&[("read_holding_registers", "code:modbus")])
    );
    assert_eq!(field_values(&tree, "unit_id"), [int(17)]);
    assert_eq!(field_values(&tree, "starting_address"), [int(0x6b)]);
    assert_eq!(field_values(&tree, "quantity"), [int(3)]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000037000100004006f6bcc0000202c000020101f6c3520000
         00010000000150182000a05f0000000100000009110306022b00000064",
    );
    assert_eq!(field_values(&tree, "byte_count"), [int(6)]);
    assert_eq!(
        field_values(&tree, "register_value"),
        [int(555), int(0), int(100)]
    );
}

#[test]
fn modbus_exceptions_are_named() {
    let (tree, _) = read("modbus", "000200000003118302");
    assert_eq!(message_names(&tree), pairs(&[("exception", "code:modbus")]));
    assert_eq!(field_values(&tree, "exception_code"), [int(2)]);
}

#[test]
fn dnp3_frames_with_their_crcs() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000061000100004006f692c0000201c0000202c3534e200000
         00010000000150182000812c000005640bc40a000100acd1c0c1013c0106f97305641e4401000a00
         c110c0c18100001e02000003010203040506a4600708090a0b0c0d0e0f46db",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "dnp3"]);
    assert_eq!(
        message_names(&tree),
        pairs(&[("frame", "code:dnp3"), ("frame", "code:dnp3")])
    );
    assert_eq!(
        fact(&tree, "dnp3", "crc_valid"),
        Some(AttributeValue::Flag(true))
    );
    // Little-endian addresses.
    let destinations = field_values(&tree, "destination");
    assert_eq!(destinations[destinations.len() - 2..], [int(10), int(1)]);
    assert_eq!(
        field_values(&tree, "application_function"),
        [int(1), int(0x81)]
    );
    assert_eq!(field_values(&tree, "internal_indications"), [int(0)]);
    // The response's user data takes two blocks, each with its CRC.
    assert_eq!(field_values(&tree, "data_crc").len(), 3);
}

#[test]
fn a_dnp3_frame_with_a_bad_crc_says_so() {
    let (tree, _) = read("dnp3", "05640bc40a000100acd1c0c1013c0106f974");
    assert_eq!(
        fact(&tree, "dnp3", "crc_valid"),
        Some(AttributeValue::Flag(false))
    );
}

#[test]
fn a_three_byte_coil_response_is_a_response() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000034000100004006f6bfc0000201c000020201f6c3500000
         00010000000150182000426a0000000100000006010103010001",
    );
    assert_eq!(field_values(&tree, "byte_count"), [int(3)]);
    assert_eq!(field_values(&tree, "coil_status"), [int(1), int(0), int(1)]);
    assert!(field_values(&tree, "starting_address").is_empty());
}

//! Frames built with scapy and by hand from their specifications, checked
//! against `tshark -V` where it reads them.

use crate::test_support::{
    fact, field_values, int, message_names, pairs, payload_reasons, read, stack, txt, value,
};
use uast_core::AttributeValue;

#[test]
fn an_x25_call_request_and_data_packet() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080510010b4512345678900001000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "x25"]);
    assert_eq!(message_names(&tree), pairs(&[("call_request", "code:x25")]));
    assert_eq!(field_values(&tree, "logical_channel"), [int(1)]);
    assert_eq!(field_values(&tree, "called_address"), [txt("12345")]);
    assert_eq!(field_values(&tree, "calling_address"), [txt("6789")]);
    assert_eq!(field_values(&tree, "facilities_length"), [int(0)]);
    assert_eq!(field_values(&tree, "call_user_data"), [txt("01000000")]);

    let (tree, _) = read("ethernet", "00005e00530200005e005301080510014668656c6c6f");
    assert_eq!(message_names(&tree), pairs(&[("data", "code:x25")]));
    assert_eq!(field_values(&tree, "receive_sequence"), [int(2)]);
    assert_eq!(field_values(&tree, "send_sequence"), [int(3)]);
    assert_eq!(stack(&tree), ["ethernet", "x25", "?(data)"]);
}

#[test]
fn frame_relay_carries_ip_both_ways() {
    let (tree, _) = read(
        "frame-relay",
        "184103cc4500001c00010000400166de0a0000010a0000020800f7ff00000000",
    );
    assert_eq!(stack(&tree), ["frame-relay", "ipv4", "icmp"]);
    assert_eq!(field_values(&tree, "dlci"), [int(100)]);
    assert_eq!(value(&tree, "frame-relay", "nlpid"), int(0xcc));

    let (tree, _) = read(
        "frame-relay",
        "184108004500001c00010000400166de0a0000010a0000020800f7ff00000000",
    );
    assert_eq!(stack(&tree), ["frame-relay", "ipv4", "icmp"]);
    assert_eq!(value(&tree, "frame-relay", "ether_type"), int(0x0800));
}

#[test]
fn sun_atm_hands_llc_traffic_to_llc() {
    let (tree, _) = read(
        "atm",
        "02000020aaaa0300000008004500001c00010000400166de0a0000010a0000020800f7ff00000000",
    );
    assert_eq!(stack(&tree), ["atm", "llc", "snap", "ipv4", "icmp"]);
    assert_eq!(value(&tree, "atm", "vci"), int(32));
    assert_eq!(value(&tree, "atm", "traffic_type"), int(2));
}

#[test]
fn clnp_and_es_is_under_llc() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301002dfefe03812501209c002aea070a490001aaaaaaaaaaaa000a4900
         01bbbbbbbbbbbb0012340000002a0580000102",
    );
    assert_eq!(stack(&tree), ["ethernet", "llc", "clnp", "?(undecoded)"]);
    assert_eq!(value(&tree, "clnp", "length_indicator"), int(37));
    assert_eq!(value(&tree, "clnp", "type"), int(28));
    assert_eq!(value(&tree, "clnp", "segment_length"), int(42));
    assert_eq!(
        value(&tree, "clnp", "destination_address"),
        txt("490001aaaaaaaaaaaa00")
    );
    assert_eq!(value(&tree, "clnp", "total_length"), int(42));
    assert_eq!(
        fact(&tree, "clnp", "checksum_valid"),
        Some(AttributeValue::Flag(true))
    );

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e0053010018fefe038215010002001e6a21010a490001bbbbbbbbbbbb00",
    );
    assert_eq!(value(&tree, "clnp", "nlpid"), int(0x82));
    assert_eq!(value(&tree, "clnp", "holding_time"), int(30));
    assert_eq!(
        value(&tree, "clnp", "source_address"),
        txt("490001bbbbbbbbbbbb00")
    );
    assert_eq!(
        fact(&tree, "clnp", "checksum_valid"),
        Some(AttributeValue::Flag(true))
    );
}

#[test]
fn decnet_reads_its_little_endian_routing_and_nsp_headers() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e0053016003230081260000aa00040005040000aa0004000a04000000006001
         1002200380040064617461",
    );
    assert_eq!(stack(&tree), ["ethernet", "decnet", "?(data)"]);
    assert_eq!(value(&tree, "decnet", "length"), int(35));
    assert_eq!(value(&tree, "decnet", "destination"), txt("1.5"));
    assert_eq!(value(&tree, "decnet", "source"), txt("1.10"));
    assert_eq!(
        message_names(&tree),
        pairs(&[("data_segment", "code:decnet")])
    );
    assert_eq!(field_values(&tree, "destination_link"), [int(0x1001)]);
    assert_eq!(field_values(&tree, "acknowledgment_number"), [int(0x8003)]);
    assert_eq!(field_values(&tree, "segment_number"), [int(4)]);
    assert_eq!(payload_reasons(&tree), ["data"]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301600313000b020000aa000400050402da0540010f000000",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[("router_hello", "code:decnet")])
    );
    assert_eq!(field_values(&tree, "id"), [txt("1.5")]);
    assert_eq!(field_values(&tree, "block_size"), [int(1498)]);
    assert_eq!(field_values(&tree, "hello_timer"), [int(15)]);
}

#[test]
fn netbeui_names_and_session_data_carrying_smb() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301002ff0f0032c00ffef0a0000002100000046494c4553455256455220
         2020202020434c49454e5420202020202020202000",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[("name_query", "code:netbeui")])
    );
    assert_eq!(
        field_values(&tree, "destination_name"),
        [txt("FILESERVER<20>")]
    );
    assert_eq!(field_values(&tree, "source_name"), [txt("CLIENT<00>")]);
    assert_eq!(field_values(&tree, "transmit_correlator"), [int(0x21)]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e0053010034f0f0030e00ffef16000000000005000203ff534d427200000000
         0000000000000000000000000000000000000000000000000200",
    );
    assert_eq!(stack(&tree), ["ethernet", "llc", "netbeui", "smb"]);
    assert_eq!(field_values(&tree, "response_correlator"), [int(5)]);
    assert_eq!(field_values(&tree, "destination_number"), [int(2)]);
}

#[test]
fn appletalk_name_binding_and_transactions() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301002caaaa03080007809b002400000001000210200202022107000120
         fd00013d0b4c61736572577269746572012a",
    );
    assert_eq!(stack(&tree), ["ethernet", "llc", "snap", "ddp", "nbp"]);
    assert_eq!(value(&tree, "nbp", "function"), int(2));
    assert_eq!(value(&tree, "nbp", "nbp_id"), int(7));
    assert_eq!(field_values(&tree, "socket"), [int(0xfd)]);
    let values = field_values(&tree, "value");
    assert_eq!(values, [txt("="), txt("LaserWriter"), txt("*")]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e0053010020aaaa03080007809b0018000000010002102002020340ff123400
         000000617370",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "llc", "snap", "ddp", "atp", "?(data)"]
    );
    assert_eq!(value(&tree, "atp", "function"), int(1));
    assert_eq!(value(&tree, "atp", "bitmap"), int(0xff));
    assert_eq!(value(&tree, "atp", "transaction_id"), int(0x1234));
}

#[test]
fn an_x25_channel_number_includes_its_group() {
    let (tree, _) = read("x25", "13454668");
    assert_eq!(field_values(&tree, "logical_channel"), [int(0x345)]);
    assert_eq!(field_values(&tree, "logical_channel_group"), [int(3)]);
}

#[test]
fn frame_relay_signaling_stays_bytes() {
    let (tree, _) = read("frame-relay", "000103080075950101000302");
    assert_eq!(stack(&tree), ["frame-relay", "?(undecoded)"]);
    assert_eq!(field_values(&tree, "dlci"), [int(0)]);
    assert_eq!(value(&tree, "frame-relay", "control"), int(3));
}

#[test]
fn decnet_reads_nothing_past_its_length() {
    // Two bytes of DECnet, then Ethernet's padding: a short data header
    // would need five.
    let read = crate::DissectorTable::standard().dissect(
        &"decnet".parse().expect("a grammar"),
        &crate::test_support::bytes("02000200000000000000"),
    );
    assert!(matches!(read, Err(crate::NetError::Malformed(_))));
}

#[test]
fn nbp_names_are_mac_os_roman() {
    let (tree, _) = read("nbp", "21070001 02fd00 013d 018e 012a");
    assert_eq!(
        field_values(&tree, "value"),
        [txt("="), txt("\u{e9}"), txt("*")]
    );
}

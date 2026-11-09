//! Packets built with scapy and by hand, checked against `tshark -V`.

use crate::test_support::{
    fact, field_values, int, message_names, pairs, payload_reasons, read, stack, txt, value,
};
use uast_core::AttributeValue;

#[test]
fn an_rtp_packet_read_as_rtp() {
    let (tree, _) = read(
        "rtp",
        "80801234000000a0deadbeefffffffffffffffffffffffffffffffffffffffff",
    );
    assert_eq!(value(&tree, "rtp", "marker"), int(1));
    assert_eq!(value(&tree, "rtp", "payload_type"), int(0));
    assert_eq!(value(&tree, "rtp", "sequence_number"), int(0x1234));
    assert_eq!(value(&tree, "rtp", "ssrc"), int(0xdead_beef));
    assert_eq!(stack(&tree), ["rtp", "?(data)"]);
}

#[test]
fn an_rtcp_compound_sender_report_and_description() {
    let (tree, _) = read(
        "rtcp",
        "81c8000cdeadbeefe000000000000000000000a00000000a0000064012345678000000010000
         123400000005000000000000000081ca0004deadbeef01097573657240686f737400",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[
            ("sender_report", "code:rtcp"),
            ("source_description", "code:rtcp")
        ])
    );
    assert_eq!(field_values(&tree, "sender_octet_count"), [int(1600)]);
    assert_eq!(field_values(&tree, "cumulative_lost"), [int(1)]);
    assert_eq!(field_values(&tree, "item_text"), [txt("user@host")]);
}

#[test]
fn a_stun_binding_request_and_its_response() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000048000100004011f6a0c0000201c0000202c3550d960034
         4736000100182112a4420102030405060708090a0b0c80220009756173742074657374000000802
         8000412e083d2",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "stun"]);
    assert_eq!(
        message_names(&tree),
        pairs(&[("binding_request", "code:stun")])
    );
    assert_eq!(field_values(&tree, "value"), [txt("uast test")]);
    assert_eq!(
        fact(&tree, "stun", "fingerprint_valid"),
        Some(AttributeValue::Flag(true))
    );

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500003c000100004011f6acc0000202c00002010d96c3550028
         5b3f0101000c2112a4420102030405060708090a0b0c002000080001bd52e721c045",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[("binding_success_response", "code:stun")])
    );
    assert_eq!(field_values(&tree, "x_address"), [txt("198.51.100.7")]);
    assert_eq!(field_values(&tree, "x_port"), [int(40000)]);
}

#[test]
fn turn_allocate_and_channel_data() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000040000100004011f6a8c0000201c0000202c3550d96002c
         ad8e000300102112a4420102030405060708090a0b0c0019000411000000000d000400000258",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[("allocate_request", "code:turn")])
    );
    assert_eq!(field_values(&tree, "protocol").last(), Some(&int(17)));
    assert_eq!(field_values(&tree, "value"), [int(600)]);

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000025000100004011f6c3c0000201c0000202c3550d960011
         27054000000568656c6c6f",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[("channel_data", "code:turn")])
    );
    assert_eq!(field_values(&tree, "channel_number"), [int(0x4000)]);
    assert_eq!(payload_reasons(&tree), ["data"]);
}

#[test]
fn two_fingerprinted_stun_messages_over_tcp_share_one_verdict() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000060000100004006f693c0000201c0000202c3500d960000
         00010000000150182000bfc50000000100082112a442010101010101010101010101802800045bbb
         e89e000100082112a44202020202020202020202020280280004bbf9dd67",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[
            ("binding_request", "code:stun"),
            ("binding_request", "code:stun")
        ])
    );
    assert_eq!(
        fact(&tree, "stun", "fingerprint_valid"),
        Some(AttributeValue::Flag(true))
    );
}

#[test]
fn a_negative_cumulative_loss_stays_negative() {
    let (tree, _) = read(
        "rtcp",
        "81c90007deadbeef12345678 00ffffff 00000064 00000000 00000000 00000000",
    );
    assert_eq!(field_values(&tree, "cumulative_lost"), [int(-1)]);
}

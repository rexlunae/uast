//! Messages built with scapy and checked against `tshark -V`.

use crate::test_support::{
    field_values, int, message_names, pairs, payload_reasons, read, stack, txt, value,
};

#[test]
fn an_mqtt_connect_and_publish_in_one_segment() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000051000100004006f6a2c0000201c0000202c350075b0000
         0001000000015018200092400000101400044d5154540402003c000873656e736f722d3132110009
         686f6d652f74656d70000732312e35",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "mqtt", "?(data)"]);
    assert_eq!(
        message_names(&tree),
        pairs(&[("connect", "code:mqtt"), ("publish", "code:mqtt")])
    );
    assert_eq!(field_values(&tree, "protocol_level"), [int(4)]);
    assert_eq!(field_values(&tree, "clean_start"), [int(1)]);
    assert_eq!(field_values(&tree, "keep_alive"), [int(60)]);
    assert_eq!(field_values(&tree, "qos"), [int(1)]);
    assert_eq!(field_values(&tree, "packet_identifier"), [int(7)]);
    let strings = field_values(&tree, "value");
    assert_eq!(strings, [txt("MQTT"), txt("sensor-1"), txt("home/temp")]);
    assert_eq!(payload_reasons(&tree), ["data"]);
}

#[test]
fn an_mqtt_5_connect_reads_its_properties() {
    // CONNECT at level 5 with a session-expiry property, then a PUBLISH
    // whose properties name a content type.
    let (tree, _) = read(
        "mqtt",
        "101400044d5154540502003c05110000012c00026964
         300f000161070300044a534f4e7b7d0d0a",
    );
    assert_eq!(field_values(&tree, "identifier"), [int(17), int(3)]);
    assert_eq!(field_values(&tree, "value").last(), Some(&txt("JSON")));
    assert_eq!(payload_reasons(&tree), ["data"]);
}

#[test]
fn coap_request_options_and_a_response_payload() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000031000100004011f6b7c0000201c0000202c3511633001d
         932042011234abcdb773656e736f72730474656d706132",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "coap"]);
    assert_eq!(value(&tree, "coap", "code"), txt("0.01"));
    assert_eq!(value(&tree, "coap", "token"), txt("abcd"));
    assert_eq!(
        crate::test_support::option_kinds(&tree, "coap"),
        [11, 11, 17]
    );
    assert_eq!(
        field_values(&tree, "value"),
        [txt("sensors"), txt("temp"), int(0x32)]
    );

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000029000100004011f6bfc0000202c00002021633c3510015
         5b9262451234abcdc100ff32312e35",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "coap", "?(data)"]);
    assert_eq!(value(&tree, "coap", "code"), txt("2.05"));
    assert_eq!(crate::test_support::option_kinds(&tree, "coap"), [12]);
}

#[test]
fn amqp_0_9_1_header_and_frames() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000030000100004006f6c3c0000201c0000202c35416280000
         0001000000015018200096a30000414d515000000901",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[("protocol_header", "code:amqp@0-9-1")])
    );

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500005f000100004006f694c0000202c00002011628c3540000
         00010000000150182000c32900000100000000000c000a001e07ff00020000003cce020001000000
         0e003c000000000000000000050000ce0300010000000568656c6c6fce",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[
            ("connection.tune", "code:amqp@0-9-1"),
            ("content_header", "code:amqp@0-9-1"),
            ("content_body", "code:amqp@0-9-1"),
        ])
    );
    assert_eq!(field_values(&tree, "body_size"), [int(5)]);
    assert_eq!(payload_reasons(&tree), ["data"]);
}

#[test]
fn amqp_1_0_frames_name_their_performatives() {
    // The header, then an open frame whose body is the described list.
    let (tree, _) = read(
        "amqp",
        "414d515000010000 0000001102000000 005310 c00402a1016100",
    );
    assert_eq!(
        message_names(&tree),
        pairs(&[
            ("protocol_header", "code:amqp@1.0"),
            ("open", "code:amqp@1.0")
        ])
    );
    assert_eq!(field_values(&tree, "descriptor"), [int(0x10)]);
}

#[test]
fn a_coap_option_of_zero_written_as_no_bytes_is_zero() {
    // Max-Age (14) of length zero.
    let (tree, _) = read("coap", "50010001d001");
    assert_eq!(crate::test_support::option_kinds(&tree, "coap"), [14]);
    assert_eq!(field_values(&tree, "value"), [int(0)]);
}

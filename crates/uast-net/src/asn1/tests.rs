//! Messages built with scapy or by hand from the ASN.1 modules, checked
//! against `tshark -V` (and `openssl x509` for the certificate).

use crate::DissectorTable;
use crate::test_support::{bytes, int, read, stack, text, txt, value};
use uast_core::{AttributeValue, Grammar, Tree};

/// Every field named `name`, in order, with its `value`.
fn values(tree: &Tree, name: &str) -> Vec<AttributeValue> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| text(tree, id, "name") == Some(name))
        .filter_map(|id| tree.node(id).attribute("value").cloned())
        .collect()
}

/// Every field's name, in order.
fn names(tree: &Tree) -> Vec<String> {
    tree.pre_order_ids()
        .into_iter()
        .filter_map(|id| text(tree, id, "name").map(str::to_string))
        .collect()
}

fn grammar(name: &str) -> Grammar {
    name.parse().expect("a grammar")
}

#[test]
fn an_snmpv2c_get_and_its_response() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000530001000040118e5dc000
         0201c63364079c4000a1003f3f20303502010104067075626c6963a0
         2802021234020100020100301c300c06082b06010201010100050030
         0c06082b060102010103000500",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "snmp"]);
    assert_eq!(value(&tree, "snmp", "version"), int(1));
    assert_eq!(value(&tree, "snmp", "community"), txt("public"));
    assert_eq!(value(&tree, "snmp", "request_id"), int(0x1234));
    assert!(names(&tree).contains(&"get_request".to_string()));
    assert_eq!(
        values(&tree, "name"),
        [txt("1.3.6.1.2.1.1.1.0"), txt("1.3.6.1.2.1.1.3.0")]
    );

    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000710001000040118e3fc000
         0201c633640700a19c40005d9bb2305302010104067075626c6963a2
         4602021234020100020100303a301206082b06010201010100040672
         6f75746572300f06082b06010201010300430301e2403013060a2b06
         0102010202010a01410500ee6b2800",
    );
    assert!(names(&tree).contains(&"response".to_string()));
    assert_eq!(value(&tree, "snmp", "string"), txt("router"));
    assert_eq!(value(&tree, "snmp", "time_ticks"), int(123_456));
    // A Counter32 past i32::MAX is unsigned.
    assert_eq!(value(&tree, "snmp", "counter32"), int(4_000_000_000));
}

#[test]
fn an_snmpv1_trap_has_its_agent_and_enterprise() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000460001000040118e6ac000
         0201c63364079c4100a200328d16302802010004067075626c6963a4
         1b06072b06010401bf084004c0000209020106020103430201f43000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "snmp"]);
    assert_eq!(value(&tree, "snmp", "version"), int(0));
    assert_eq!(value(&tree, "snmp", "enterprise"), txt("1.3.6.1.4.1.8072"));
    assert_eq!(value(&tree, "snmp", "agent_addr"), txt("192.0.2.9"));
    assert_eq!(value(&tree, "snmp", "specific_trap"), int(3));
    assert_eq!(value(&tree, "snmp", "time_stamp"), int(500));
}

#[test]
fn snmpv3_reads_the_security_parameters_it_holds() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000750001000040118e3bc000
         0201c63364079c4000a100612a203057020103300f02021092020300
         ffe3040104020103041b3019040580001f8880020105020204b00405
         616c696365040004003024040580001f88800400a01902014d020100
         020100300e300c06082b060102010105000500",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "snmp"]);
    assert_eq!(value(&tree, "snmp", "version"), int(3));
    assert_eq!(value(&tree, "snmp", "msg_id"), int(4242));
    assert_eq!(value(&tree, "snmp", "user_name"), txt("alice"));
    assert_eq!(value(&tree, "snmp", "authoritative_engine_boots"), int(5));
    assert_eq!(value(&tree, "snmp", "request_id"), int(77));
    assert_eq!(values(&tree, "name"), [txt("1.3.6.1.2.1.1.5.0")]);
    let named = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| text(&tree, id, "name") == Some("name"))
        .expect("a binding");
    assert_eq!(text(&tree, named, "oid_name"), Some("sysName.0"));
}

#[test]
fn ldap_messages_follow_one_another_in_a_segment() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000b00001000040068e0bc000
         0201c63364079c4001850000000100000001501820005bfa0000302c
         0201016027020103041a636e3d61646d696e2c64633d6578616d706c
         652c64633d636f6d800673656372657430580201026353041164633d
         6578616d706c652c64633d636f6d0a01020a01000201000201000101
         00a023a315040b6f626a656374436c6173730406706572736f6ea40a
         0402636e30048002416c300a0402636e04046d61696c",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "ldap", "ldap"]);
    assert_eq!(values(&tree, "message_id"), [int(1), int(2)]);
    assert_eq!(
        value(&tree, "ldap", "name"),
        txt("cn=admin,dc=example,dc=com")
    );
    assert_eq!(values(&tree, "base_object"), [txt("dc=example,dc=com")]);
    assert_eq!(values(&tree, "scope"), [int(2)]);
    let all = names(&tree);
    for expected in [
        "bind_request",
        "simple",
        "search_request",
        "and",
        "equality_match",
        "substrings",
        "initial",
    ] {
        assert!(all.contains(&expected.to_string()), "{expected} in {all:?}");
    }
    assert_eq!(values(&tree, "attribute"), [txt("cn"), txt("mail")]);
    assert_eq!(values(&tree, "initial"), [txt("Al")]);
}

#[test]
fn an_ldap_search_entry_and_its_done() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000870001000040068e34c000
         0201c633640701859c40000000010000000150182000baa00000304f
         020102644a041a636e3d416c6963652c64633d6578616d706c652c64
         633d636f6d302c300d0402636e31070405416c696365301b04046d61
         696c31130411616c696365406578616d706c652e636f6d300c020102
         65070a010004000400",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "ldap", "ldap"]);
    assert_eq!(
        values(&tree, "object_name"),
        [txt("cn=Alice,dc=example,dc=com")]
    );
    assert_eq!(values(&tree, "type"), [txt("cn"), txt("mail")]);
    assert_eq!(
        values(&tree, "value"),
        [txt("Alice"), txt("alice@example.com")]
    );
    assert_eq!(values(&tree, "result_code"), [int(0)]);
}

#[test]
fn a_kerberos_as_req_over_udp_and_over_tcp() {
    for (hex, transport) in [
        (
            "001b213a4f5d001b213a4f5c0800450000ba0001000040118df6c000
        0201c63364079c40005800a672856a819b308198a103020105a20302
        010aa31530133011a10402020080a20904073005a0030101ffa47530
        73a00703050040000000a1123010a003020101a10930071b05616c69
        6365a20d1b0b4558414d504c452e434f4da320301ea003020102a117
        30151b066b72627467741b0b4558414d504c452e434f4da511180f32
        303337303931333032343830355aa706020400bc614ea80830060201
        12020111",
            "udp",
        ),
        (
            "001b213a4f5d001b213a4f5c0800450000ca0001000040068df1c000
        0201c63364079c400058000000010000000150182000026e00000000
        009e6a819b308198a103020105a20302010aa31530133011a1040202
        0080a20904073005a0030101ffa4753073a00703050040000000a112
        3010a003020101a10930071b05616c696365a20d1b0b4558414d504c
        452e434f4da320301ea003020102a11730151b066b72627467741b0b
        4558414d504c452e434f4da511180f32303337303931333032343830
        355aa706020400bc614ea8083006020112020111",
            "tcp",
        ),
    ] {
        let (tree, _) = read("ethernet", hex);
        assert_eq!(stack(&tree), ["ethernet", "ipv4", transport, "kerberos"]);
        assert!(names(&tree).contains(&"as_req".to_string()));
        assert_eq!(value(&tree, "kerberos", "pvno"), int(5));
        assert_eq!(value(&tree, "kerberos", "msg_type"), int(10));
        assert_eq!(value(&tree, "kerberos", "padata_type"), int(128));
        assert_eq!(value(&tree, "kerberos", "realm"), txt("EXAMPLE.COM"));
        assert_eq!(
            values(&tree, "name"),
            [txt("alice"), txt("krbtgt"), txt("EXAMPLE.COM")]
        );
        assert_eq!(value(&tree, "kerberos", "till"), txt("20370913024805Z"));
        assert_eq!(value(&tree, "kerberos", "nonce"), int(12_345_678));
        assert_eq!(values(&tree, "etype"), [int(18), int(17)]);
    }
}

#[test]
fn a_kerberos_error_names_its_code() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c0800450000780001000040118e38c000
         0201c633640700589c400064d90b7e5a3058a003020105a10302011e
         a411180f32303236313130393132303030305aa503020100a6030201
         19a90d1b0b4558414d504c452e434f4daa20301ea003020102a11730
         151b066b72627467741b0b4558414d504c452e434f4d",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "kerberos"]);
    assert!(names(&tree).contains(&"krb_error".to_string()));
    assert_eq!(value(&tree, "kerberos", "error_code"), int(25));
    assert_eq!(value(&tree, "kerberos", "stime"), txt("20261109120000Z"));
}

#[test]
fn an_x509_certificate_in_der() {
    let der = include_bytes!("../../tests/data/example-cert.der");
    let tree = DissectorTable::standard()
        .dissect(&grammar("x.509"), der)
        .expect("reads");
    tree.check().expect("well-formed");
    assert_eq!(value(&tree, "x.509", "version"), int(2));
    assert_eq!(value(&tree, "x.509", "serial_number"), int(0x1234));
    // The issuer's and then the subject's attributes, each type named.
    let types: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("type"))
        .filter_map(|id| text(&tree, id, "oid_name"))
        .collect();
    assert_eq!(types, ["C", "O", "CN", "C", "O", "CN"]);
    assert_eq!(
        values(&tree, "value"),
        [
            txt("US"),
            txt("Example"),
            txt("example.com"),
            txt("US"),
            txt("Example"),
            txt("example.com")
        ]
    );
    let algorithms: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("algorithm"))
        .filter_map(|id| text(&tree, id, "oid_name"))
        .collect();
    assert_eq!(
        algorithms,
        ["ecdsa-with-SHA256", "ecPublicKey", "ecdsa-with-SHA256"]
    );
    let extensions: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("extn_id"))
        .filter_map(|id| text(&tree, id, "oid_name"))
        .collect();
    assert_eq!(
        extensions,
        [
            "subjectKeyIdentifier",
            "authorityKeyIdentifier",
            "basicConstraints",
            "subjectAltName"
        ]
    );
    assert_eq!(
        value(&tree, "x.509", "critical"),
        AttributeValue::Flag(true)
    );
    // The alternative names are read inside the extension's octets.
    let dns_names: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| text(&tree, id, "class") == Some("context"))
        .filter(|&id| tree.node(id).attribute("tag") == Some(&int(2)))
        .filter_map(|id| text(&tree, id, "bytes"))
        .collect();
    assert_eq!(
        dns_names,
        ["6578616d706c652e636f6d", "7777772e6578616d706c652e636f6d"]
    );
}

#[test]
fn der_refuses_what_ber_allows() {
    // An indefinite-length SEQUENCE holding an INTEGER: fine as BER,
    // never DER.
    let indefinite = bytes("3080020105 0000");
    let tree = DissectorTable::standard()
        .dissect(&grammar("asn.1"), &indefinite)
        .expect("BER reads");
    assert_eq!(value(&tree, "asn.1", "integer"), int(5));
    assert!(
        DissectorTable::standard()
            .dissect(&grammar("x.509"), &indefinite)
            .is_err()
    );
}

#[test]
fn ber_without_a_schema_reads_universal_types_and_keeps_the_rest() {
    // A SEQUENCE of a negative INTEGER, an OID, a UTF8String, a BOOLEAN, a
    // NULL, and [PRIVATE 300] holding two bytes; then two more elements.
    let ber = bytes(
        "301b 0202ff7f 0603550403 0c05c3a974c3a9 0101ff 0500 df822c02abcd
         300a 0c02 6869 0c02 6869 3000
         0201 07",
    );
    let tree = DissectorTable::standard()
        .dissect(&grammar("asn.1"), &ber)
        .expect("reads");
    assert_eq!(stack(&tree), ["asn.1", "asn.1", "asn.1"]);
    assert_eq!(values(&tree, "integer"), [int(-129), int(7)]);
    assert_eq!(values(&tree, "object_identifier"), [txt("2.5.4.3")]);
    assert_eq!(
        values(&tree, "utf8_string"),
        [txt("été"), txt("hi"), txt("hi")]
    );
    assert_eq!(values(&tree, "boolean"), [AttributeValue::Flag(true)]);
    let private = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| text(&tree, id, "class") == Some("private"))
        .expect("the private element");
    assert_eq!(tree.node(private).attribute("tag"), Some(&int(300)));
    assert_eq!(text(&tree, private, "bytes"), Some("abcd"));
}

#[test]
fn nesting_past_the_limit_is_refused() {
    let mut deep = Vec::new();
    for _ in 0..100 {
        deep.splice(0..0, [0x30, 0x80]);
        deep.extend([0, 0]);
    }
    assert!(
        DissectorTable::standard()
            .dissect(&grammar("asn.1"), &deep)
            .is_err()
    );
}

#[test]
fn snmp_takes_a_version_with_a_redundant_leading_octet() {
    // SNMPv2c get with its version written 02 02 00 01, which BER allows.
    let message =
        bytes("30270202000104067075626c6963a019020107020100020100300e300c06082b060102010105000500");
    let tree = DissectorTable::standard()
        .dissect(&grammar("snmp"), &message)
        .expect("reads");
    assert_eq!(value(&tree, "snmp", "version"), int(1));
    assert_eq!(value(&tree, "snmp", "request_id"), int(7));
}

#[test]
fn der_refuses_non_canonical_tags_and_values() {
    let der = include_bytes!("../../tests/data/example-cert.der");
    let reads = |bytes: &[u8]| {
        DissectorTable::standard()
            .dissect(&grammar("x.509"), bytes)
            .is_ok()
    };
    assert!(reads(der));
    // The outer SEQUENCE in the high tag number form: 3f 10 for 30.
    let mut high = vec![0x3f, 0x10];
    high.extend_from_slice(&der[1..]);
    assert!(!reads(&high));
    // The serial number 0x1234 written with a redundant leading zero.
    let serial = der
        .windows(4)
        .position(|window| window == [0x02, 0x02, 0x12, 0x34])
        .expect("the serial number");
    let mut padded = der.to_vec();
    padded.splice(serial..serial + 4, [0x02, 0x03, 0x00, 0x12, 0x34]);
    // Lengths that enclose it grow by one; BER still reads it, DER refuses.
    padded[3] += 1;
    padded[7] += 1;
    assert!(!reads(&padded));
    assert!(
        DissectorTable::standard()
            .dissect(&grammar("asn.1"), &padded)
            .is_ok()
    );
}

#[test]
fn a_teletex_name_that_is_not_utf8_reads_as_latin_1() {
    // A TeletexString holding "é" as the single Latin-1 octet e9.
    let tree = DissectorTable::standard()
        .dissect(&grammar("asn.1"), &bytes("1401e9"))
        .expect("reads");
    assert_eq!(value(&tree, "asn.1", "teletex_string"), txt("é"));
}

#[test]
fn a_kerberos_record_mark_with_its_reserved_bit_is_refused() {
    let (tree, _) = read(
        "ethernet",
        "001b213a4f5d001b213a4f5c08004500002f0001000040068e8cc000
         0201c63364079c40005800000001000000015018200084ea00008000
         0003020100",
    );
    assert_eq!(
        stack(&tree),
        ["ethernet", "ipv4", "tcp", "kerberos(malformed)"]
    );
}

//! Messages built with scapy and by hand from their specifications, checked
//! against `tshark -V`.

use crate::test_support::{fact, int, read, stack, text, txt, value};
use uast_core::{AttributeValue, ByteOrder, Tree, WireNode};

/// Every field named `name`, in order.
fn values(tree: &Tree, name: &str) -> Vec<AttributeValue> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| {
            WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Field)
                && text(tree, id, "name") == Some(name)
        })
        .filter_map(|id| tree.node(id).attribute("value").cloned())
        .collect()
}

/// The names and languages of the messages, in order.
fn messages(tree: &Tree) -> Vec<(String, String)> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(WireNode::Message))
        .map(|id| {
            (
                text(tree, id, "name").unwrap_or_default().to_string(),
                text(tree, id, "language").unwrap_or_default().to_string(),
            )
        })
        .collect()
}

fn named(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(name, language)| (name.to_string(), language.to_string()))
        .collect()
}

#[test]
fn an_nfs_lookup_call_and_its_reply() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500008c000100004011f65cc0000201c000020203200801
         007837cf0a0b0c0d0000000000000002000186a3000000030000000300000001000000180000
         123400000004686f737400000000000000000000000000000000000000000000001c01020304
         05060708090a0b0c0d0e0f101112131415161718191a1b1c0000000a726561646d652e747874
         0000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "udp", "nfs"]);
    assert_eq!(
        messages(&tree),
        named(&[("call", "code:onc-rpc"), ("lookup", "code:nfs@3")])
    );
    assert_eq!(values(&tree, "xid"), [int(0x0a0b_0c0d)]);
    assert_eq!(values(&tree, "prog"), [int(100_003)]);
    assert_eq!(values(&tree, "flavor"), [int(1), int(0)]);
    assert_eq!(values(&tree, "stamp"), [int(0x1234)]);
    let strings = values(&tree, "value");
    assert!(strings.contains(&txt("host")));
    assert!(strings.contains(&txt("readme.txt")));

    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500005c000100004011f68cc0000202c00002010801032000
         48710d0a0b0c0d0000000100000000000000000000000000000000000000000000001c28292a2b
         2c2d2e2f303132333435363738393a3b3c3d3e3f4041424300000000",
    );
    assert_eq!(
        messages(&tree),
        named(&[("reply", "code:onc-rpc"), ("reply", "code:nfs")])
    );
    assert_eq!(values(&tree, "accept_stat"), [int(0)]);
    assert_eq!(values(&tree, "status"), [int(0)]);
}

#[test]
fn a_portmap_call_over_tcp_follows_its_record_mark() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000064000100004006f68fc0000201c00002020384006f00
         00000100000001501820007a02000080000038000000070000000000000002000186a000000002
         0000000300000000000000000000000000000000000186a3000000030000000600000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "onc-rpc"]);
    assert_eq!(messages(&tree), named(&[("call", "code:onc-rpc")]));
    assert_eq!(values(&tree, "last_fragment"), [AttributeValue::Flag(true)]);
    assert_eq!(values(&tree, "fragment_length"), [int(56)]);
    assert_eq!(values(&tree, "proc"), [int(3)]);
    assert_eq!(
        values(&tree, "arguments"),
        [txt("000186a3000000030000000600000000")]
    );
}

#[test]
fn a_little_endian_dce_rpc_bind() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000070000100004006f683c0000201c0000202c224008700
         000001000000015018200004b8000005000b03100000004800000002000000b810b81000000000
         01000000000001000883afe11f5dc91191a408002b14a0fa03000000045d888aeb1cc9119fe808
         002b10486002000000",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "dce-rpc"]);
    assert_eq!(fact(&tree, "dce-rpc", "byte_order"), Some(txt("little")));
    assert_eq!(messages(&tree), named(&[("bind", "code:dce-rpc")]));
    assert_eq!(values(&tree, "frag_length"), [int(72)]);
    assert_eq!(values(&tree, "max_xmit_frag"), [int(4280)]);
    assert_eq!(
        values(&tree, "uuid"),
        [
            txt("e1af8308-5d1f-11c9-91a4-08002b14a0fa"),
            txt("8a885d04-1ceb-11c9-9fe8-08002b104860")
        ]
    );
    // IPv4's version, then the two syntaxes'.
    assert_eq!(values(&tree, "version"), [int(4), int(3), int(2)]);
}

#[test]
fn a_big_endian_dce_rpc_request_reads_its_numbers_big_endian() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000044000100004006f6afc0000201c0000202c224008700
         000001000000015018200043d500000500000300000000001c000000000003000000040000000300
         000001",
    );
    assert_eq!(fact(&tree, "dce-rpc", "byte_order"), Some(txt("big")));
    assert_eq!(messages(&tree), named(&[("request", "code:dce-rpc")]));
    assert_eq!(values(&tree, "frag_length"), [int(28)]);
    assert_eq!(values(&tree, "call_id"), [int(3)]);
    assert_eq!(values(&tree, "opnum"), [int(3)]);
    assert_eq!(value(&tree, "dce-rpc", "first_frag"), int(1));
}

#[test]
fn an_smb2_negotiate_in_a_direct_tcp_frame() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e00530108004500009a000100004006f659c0000201c0000202c22501bd00
         0000010000000150182000433600000000006efe534d4240000000000000000000000000000000
         000000000000000000000000000000000000000000000000000000000000000000000000000000
         000000000024000500000000000000000078563412341234121234123456789abc000000000000
         000002021002000302031103",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "smb"]);
    assert_eq!(
        messages(&tree),
        named(&[("direct_tcp", "code:smb"), ("negotiate", "code:smb@2")])
    );
    assert_eq!(values(&tree, "stream_protocol_length"), [int(110)]);
    assert_eq!(
        values(&tree, "dialect"),
        [
            int(0x0202),
            int(0x0210),
            int(0x0300),
            int(0x0302),
            int(0x0311)
        ]
    );
    assert_eq!(
        values(&tree, "client_guid"),
        [txt("12345678-1234-1234-1234-123456789abc")]
    );
}

#[test]
fn an_smb1_negotiate_under_netbios() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000066000100004006f68dc0000201c0000202c226008b00
         000001000000015018200042e600000000003aff534d42720000000018000000000000000000000
         00000000000000000000000001700024e54204c4d20302e31320002534d4220322e30303200",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "netbios", "smb"]);
    assert_eq!(messages(&tree), named(&[("negotiate", "code:smb@1")]));
    assert_eq!(
        values(&tree, "dialect_string"),
        [txt("NT LM 0.12"), txt("SMB 2.002")]
    );
    assert_eq!(values(&tree, "byte_count"), [int(23)]);
}

#[test]
fn an_ncp_request_over_ip() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000041000100004006f6b2c0000201c00002020401020c00
         00000100000001501820000f9c0000446d6454000000190000000100000400222205030100210400",
    );
    assert_eq!(stack(&tree), ["ethernet", "ipv4", "tcp", "ncp"]);
    assert_eq!(messages(&tree), named(&[("request", "code:ncp")]));
    assert_eq!(values(&tree, "signature"), [txt("DmdT")]);
    assert_eq!(values(&tree, "reply_buffer_size"), [int(1024)]);
    assert_eq!(values(&tree, "function"), [int(0x21)]);
    assert_eq!(values(&tree, "request_data"), [txt("0400")]);
}

#[test]
fn a_big_endian_dce_rpc_pdu_after_a_little_endian_one_says_its_order() {
    let (tree, _) = read(
        "dce-rpc",
        "05000003100000001c00000003000000040000000000030001000000
         0500000300000000001c000000000003000000040000000300000001",
    );
    assert_eq!(fact(&tree, "dce-rpc", "byte_order"), Some(txt("little")));
    assert_eq!(values(&tree, "call_id"), [int(3), int(3)]);
    assert_eq!(values(&tree, "opnum"), [int(3), int(3)]);
    let calls: Vec<_> = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| text(&tree, id, "name") == Some("call_id"))
        .collect();
    assert_eq!(tree.byte_order_of(calls[0]), Ok(Some(ByteOrder::Little)));
    assert_eq!(tree.byte_order_of(calls[1]), Ok(Some(ByteOrder::Big)));
}

#[test]
fn an_onc_rpc_record_in_two_fragments_stays_fragments() {
    let (tree, _) = read(
        "ethernet",
        "00005e00530200005e005301080045000068000100004006f68bc0000201c00002020384006f00
         00000100000001501820007a0200000000000c000000070000000000000002800000
         2c000186a000000002
         0000000300000000000000000000000000000000000186a3000000030000000600000000",
    );
    assert_eq!(
        messages(&tree),
        named(&[("record", "code:onc-rpc"), ("record", "code:onc-rpc")])
    );
    assert_eq!(
        values(&tree, "last_fragment"),
        [AttributeValue::Flag(false), AttributeValue::Flag(true)]
    );
    assert_eq!(values(&tree, "fragment_length"), [int(12), int(44)]);
    assert!(values(&tree, "proc").is_empty());
}

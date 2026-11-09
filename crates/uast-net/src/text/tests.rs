//! Text protocols read from bytes written as their RFCs show them.

use crate::test_support::{read, text, uncovered_text};
use uast_core::{AttributeValue, NodeId, Tree, WireNode};

/// Reads `message` as `protocol`; every byte must be in a token, a field or
/// a payload, and nothing must be in two.
fn read_text(protocol: &str, message: &[u8]) -> Tree {
    let hex: String = message.iter().map(|byte| format!("{byte:02x}")).collect();
    let (tree, _) = read(protocol, &hex);
    assert_eq!(uncovered_text(&tree, message.len() as u64), vec![]);
    tree
}

fn nodes(tree: &Tree, kind: WireNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| WireNode::from_type(tree.node(id).node_type) == Some(kind))
        .collect()
}

fn fact<'t>(tree: &'t Tree, id: NodeId, key: &str) -> Option<&'t AttributeValue> {
    tree.node(id).attribute(key)
}

fn txt(value: &str) -> Option<AttributeValue> {
    Some(AttributeValue::Text(value.to_string()))
}

fn int(value: i64) -> Option<AttributeValue> {
    Some(AttributeValue::Integer(value))
}

fn flag(value: bool) -> Option<AttributeValue> {
    Some(AttributeValue::Flag(value))
}

#[test]
fn pipelined_http_requests_and_a_chunked_response() {
    let tree = read_text(
        "http",
        b"GET /a HTTP/1.1\r\nHost: example.com\r\n\r\n\
          POST /b HTTP/1.1\r\nHost: example.com\r\nContent-Type: text/plain\r\n\
          Content-Length: 5\r\n\r\nhello",
    );
    let messages = nodes(&tree, WireNode::Message);
    assert_eq!(messages.len(), 2);
    assert_eq!(
        fact(&tree, messages[0], "language").cloned(),
        txt("code:http@1.1")
    );
    let lines = nodes(&tree, WireNode::StartLine);
    assert_eq!(fact(&tree, lines[1], "method").cloned(), txt("POST"));
    assert_eq!(fact(&tree, lines[1], "target").cloned(), txt("/b"));
    let fields = nodes(&tree, WireNode::HeaderField);
    assert_eq!(fact(&tree, fields[0], "name").cloned(), txt("Host"));
    assert_eq!(fact(&tree, fields[0], "value").cloned(), txt("example.com"));
    let body = nodes(&tree, WireNode::Body)[0];
    assert_eq!(fact(&tree, body, "framing").cloned(), txt("length"));
    assert_eq!(fact(&tree, body, "media_type").cloned(), txt("text/plain"));

    let tree = read_text(
        "http",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\
          X-Folded: one\r\n two\r\n\r\n\
          5\r\nhello\r\n7;ext=1\r\n, world\r\n0\r\nExpires: never\r\n\r\n",
    );
    let line = nodes(&tree, WireNode::StartLine)[0];
    assert_eq!(fact(&tree, line, "status").cloned(), int(200));
    assert_eq!(fact(&tree, line, "reason").cloned(), txt("OK"));
    let fields = nodes(&tree, WireNode::HeaderField);
    assert_eq!(fact(&tree, fields[1], "value").cloned(), txt("one two"));
    // The trailer field after the last chunk.
    assert_eq!(fact(&tree, fields[2], "name").cloned(), txt("Expires"));
    let body = nodes(&tree, WireNode::Body)[0];
    assert_eq!(fact(&tree, body, "framing").cloned(), txt("chunked"));
    assert_eq!(nodes(&tree, WireNode::Payload).len(), 2);
}

#[test]
fn http_0_9_and_responses_without_bodies_or_lengths() {
    let tree = read_text("http", b"GET /old\r\n");
    let message = nodes(&tree, WireNode::Message)[0];
    assert_eq!(
        fact(&tree, message, "language").cloned(),
        txt("code:http@0.9")
    );

    let tree = read_text(
        "http",
        b"HTTP/1.1 304 Not Modified\r\nETag: \"x\"\r\n\r\nHTTP/1.0 200 OK\r\n\r\n<html>",
    );
    let bodies = nodes(&tree, WireNode::Body);
    assert_eq!(bodies.len(), 1);
    assert_eq!(fact(&tree, bodies[0], "framing").cloned(), txt("close"));
}

#[test]
fn bytes_that_are_not_http_are_refused() {
    let table = crate::DissectorTable::standard();
    let http = "http".parse().unwrap();
    // A TLS record on port 80.
    assert!(
        table
            .dissect(&http, &[0x16, 0x03, 0x01, 0x00, 0x05])
            .is_err()
    );
    assert!(table.dissect(&http, b"GET / HTTP/x\r\n\r\n").is_err());
}

#[test]
fn rtsp_and_sip_share_http_s_shape() {
    let tree = read_text(
        "rtsp",
        b"DESCRIBE rtsp://example.com/media RTSP/1.0\r\nCSeq: 2\r\n\r\n",
    );
    let message = nodes(&tree, WireNode::Message)[0];
    assert_eq!(
        fact(&tree, message, "language").cloned(),
        txt("code:rtsp@1.0")
    );

    let tree = read_text(
        "sip",
        b"SIP/2.0 180 Ringing\r\nVia: SIP/2.0/UDP pc33.example.com\r\nl: 4\r\n\r\nabcd",
    );
    let line = nodes(&tree, WireNode::StartLine)[0];
    assert_eq!(fact(&tree, line, "status").cloned(), int(180));
    // The compact form of Content-Length frames the body.
    assert_eq!(nodes(&tree, WireNode::Body).len(), 1);
}

#[test]
fn an_smtp_client_s_lines_and_the_message_after_data() {
    let tree = read_text(
        "smtp",
        b"MAIL FROM:<a@example.com>\r\nRCPT TO:<b@example.com>\r\nDATA\r\n\
          From: a@example.com\r\nSubject: hi\r\n\r\nHello.\r\n..dot-stuffed\r\n.\r\nQUIT\r\n",
    );
    let lines = nodes(&tree, WireNode::StartLine);
    assert_eq!(fact(&tree, lines[0], "command").cloned(), txt("MAIL"));
    assert_eq!(
        fact(&tree, lines[0], "arguments").cloned(),
        txt("FROM:<a@example.com>")
    );
    assert_eq!(fact(&tree, lines[3], "command").cloned(), txt("QUIT"));
    let bodies = nodes(&tree, WireNode::Body);
    assert_eq!(fact(&tree, bodies[0], "framing").cloned(), txt("dot"));
    let messages = nodes(&tree, WireNode::Message);
    let imf: Vec<_> = messages
        .iter()
        .filter(|&&id| fact(&tree, id, "language") == txt("code:imf").as_ref())
        .collect();
    assert_eq!(imf.len(), 1);
    let fields = nodes(&tree, WireNode::HeaderField);
    assert_eq!(fact(&tree, fields[1], "value").cloned(), txt("hi"));
}

#[test]
fn coded_replies_say_whether_they_continue() {
    let tree = read_text(
        "smtp",
        b"250-mail.example.com\r\n250-PIPELINING\r\n250 SIZE 10240000\r\n",
    );
    let lines = nodes(&tree, WireNode::StartLine);
    assert_eq!(fact(&tree, lines[0], "code").cloned(), int(250));
    assert_eq!(fact(&tree, lines[0], "continues").cloned(), flag(true));
    assert_eq!(fact(&tree, lines[2], "continues").cloned(), flag(false));
    assert_eq!(fact(&tree, lines[2], "text").cloned(), txt("SIZE 10240000"));

    let tree = read_text("ftp", b"230 User logged in\r\nPASV\r\n");
    let lines = nodes(&tree, WireNode::StartLine);
    assert_eq!(fact(&tree, lines[0], "code").cloned(), int(230));
    assert_eq!(fact(&tree, lines[1], "command").cloned(), txt("PASV"));
}

#[test]
fn a_pop3_listing_and_an_nntp_article() {
    let tree = read_text("pop3", b"+OK 2 messages\r\n1 120\r\n2 200\r\n.\r\n");
    let line = nodes(&tree, WireNode::StartLine)[0];
    assert_eq!(fact(&tree, line, "status").cloned(), txt("+OK"));
    assert_eq!(nodes(&tree, WireNode::Body).len(), 1);

    let tree = read_text(
        "nntp",
        b"220 3000234 <45223423@example.com>\r\nPath: pathost\r\nFrom: \"Demo\" <d@example.net>\r\n\r\nBody.\r\n.\r\n",
    );
    let messages = nodes(&tree, WireNode::Message);
    assert!(
        messages
            .iter()
            .any(|&id| fact(&tree, id, "language") == txt("code:imf").as_ref())
    );
}

#[test]
fn imap_tags_and_literals() {
    let tree = read_text(
        "imap",
        b"a001 LOGIN {11}\r\nFRED FOOBAR {7}\r\nfat man\r\na002 SELECT INBOX\r\n",
    );
    let lines = nodes(&tree, WireNode::StartLine);
    assert_eq!(fact(&tree, lines[0], "tag").cloned(), txt("a001"));
    assert_eq!(fact(&tree, lines[0], "command").cloned(), txt("LOGIN"));
    assert_eq!(fact(&tree, lines[1], "tag").cloned(), txt("a002"));
    let bodies = nodes(&tree, WireNode::Body);
    assert_eq!(bodies.len(), 2);
    assert_eq!(fact(&tree, bodies[0], "framing").cloned(), txt("literal"));
}

#[test]
fn irc_prefixes_and_syslog_priorities() {
    let tree = read_text(
        "irc",
        b":nick!user@host PRIVMSG #chan :hello there\r\nPING :server\r\n",
    );
    let lines = nodes(&tree, WireNode::StartLine);
    assert_eq!(
        fact(&tree, lines[0], "prefix").cloned(),
        txt("nick!user@host")
    );
    assert_eq!(fact(&tree, lines[0], "command").cloned(), txt("PRIVMSG"));
    assert_eq!(fact(&tree, lines[1], "command").cloned(), txt("PING"));

    // A datagram's one line has no end.
    let tree = read_text(
        "syslog",
        b"<34>Oct 11 22:14:15 mymachine su: 'su root' failed",
    );
    let line = nodes(&tree, WireNode::StartLine)[0];
    assert_eq!(fact(&tree, line, "facility").cloned(), int(4));
    assert_eq!(fact(&tree, line, "severity").cloned(), int(2));
    assert_eq!(fact(&tree, line, "unterminated").cloned(), flag(true));
}

#[test]
fn telnet_negotiation_among_text() {
    let tree = read_text(
        "telnet",
        b"\xff\xfd\x18\xff\xfb\x01login: \xff\xfa\x18\x00VT100\xff\xf0\xff\xff",
    );
    let fields = nodes(&tree, WireNode::Field);
    let named = |name: &str| {
        fields
            .iter()
            .filter(|&&id| text(&tree, id, "name") == Some(name))
            .count()
    };
    // DO and WILL, a subnegotiation, and an escaped 255.
    assert_eq!(named("negotiation"), 2);
    assert_eq!(named("subnegotiation"), 1);
    assert_eq!(named("escaped_iac"), 1);
    assert_eq!(named("option"), 3);
    assert_eq!(named("command"), 4);
}

#[test]
fn the_simple_services() {
    let tree = read_text("daytime", b"Tuesday, February 22, 1982 17:37:43-PST\r\n");
    assert_eq!(nodes(&tree, WireNode::Message).len(), 1);
    let (tree, _) = read("time", "e0e0a3b0");
    let field = nodes(&tree, WireNode::Field)[0];
    assert_eq!(fact(&tree, field, "value").cloned(), int(0xe0e0_a3b0));
    let (tree, _) = read("chargen", "21222324");
    assert_eq!(nodes(&tree, WireNode::Payload).len(), 1);
}

#[test]
fn an_http_0_9_response_is_all_body() {
    for response in [&b"Hello, world!"[..], b"<html>\r\n<p>Hi\r\n</html>\r\n"] {
        let tree = read_text("http", response);
        let messages = nodes(&tree, WireNode::Message);
        assert_eq!(messages.len(), 1);
        assert_eq!(
            fact(&tree, messages[0], "language").cloned(),
            txt("code:http@0.9")
        );
        let body = nodes(&tree, WireNode::Body)[0];
        assert_eq!(fact(&tree, body, "framing").cloned(), txt("close"));
    }
}

#[test]
fn lengths_too_large_to_add_are_cut_not_overflowed() {
    for (protocol, message) in [
        (
            "http",
            &b"HTTP/1.1 200 OK\r\nContent-Length: 18446744073709551615\r\n\r\nabc"[..],
        ),
        (
            "http",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\nabc",
        ),
        ("imap", b"a1 APPEND box {18446744073709551615}\r\nabc"),
    ] {
        let tree = read_text(protocol, message);
        assert_eq!(nodes(&tree, WireNode::Message).len(), 1);
    }
}

#[test]
fn a_reply_that_may_be_one_line_does_not_swallow_the_next() {
    let tree = read_text("pop3", b"+OK ready\r\n+OK 2 messages\r\n1 120\r\n.\r\n");
    let messages = nodes(&tree, WireNode::Message);
    assert_eq!(messages.len(), 2);
    assert_eq!(nodes(&tree, WireNode::Body).len(), 1);

    let tree = read_text(
        "nntp",
        b"211 2 1 2 misc.test\r\n211 2 1 2 misc.test list follows\r\n1\r\n2\r\n.\r\n",
    );
    assert_eq!(nodes(&tree, WireNode::Message).len(), 2);
    assert_eq!(nodes(&tree, WireNode::Body).len(), 1);
}

#[test]
fn a_lone_dot_at_once_is_an_empty_body() {
    let tree = read_text("smtp", b"DATA\r\n.\r\nQUIT\r\n");
    assert_eq!(nodes(&tree, WireNode::Message).len(), 2);
    let body = nodes(&tree, WireNode::Body)[0];
    assert_eq!(fact(&tree, body, "framing").cloned(), txt("dot"));
}

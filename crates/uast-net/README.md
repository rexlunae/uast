# uast-net

Network protocols as UAST trees: captures, packets and protocol data units in
the `wire` dialect (dialect id 28, node kinds `uast_core::WireNode`), read by a
table of dissectors that nests each protocol's unit inside the one that carries
it.

A message is read by a `DissectorTable`. The first protocol's `Dissector`
writes its header fields through a `UnitWriter` and hands back a `Handoff` that
names its payload's protocol by a registry value — an `EtherType`, an
`IpProtocolNumber`, a pair of `PortNumber`s, a `LinkType`, or a grammar named
outright (an ALPN identifier, an HTTP upgrade). The table reads that payload
with whatever reader it has for the protocol, and so on to the end of the
message. Every unit is a `Unit` node whose `language` names its protocol and
version (`code:tcp`, `code:http@1.1`, `code:tls@1.2`), and whose span is the
bytes it was read from.

Fidelity follows the encoding. A binary unit is lossless by span: every byte
of the message is in a field, an option, a payload or a trailer (`uncovered`
finds any that is not), and a field narrower than a byte carries `bit_offset`
and `bits`. A text protocol is lossless by token: every byte of an HTTP
request or an SMTP session is in exactly one token, so the message reads back
byte for byte. Checksums are verified and kept beside the claim
(`checksum_valid`, `crc_valid`, `fingerprint_valid`), never used to refuse a
packet.

Byte order is part of each protocol's grammar (`uast_core::ByteOrderRule`):
most protocols fix theirs and the tree does not repeat it, while a unit whose
bytes declare their own order (a pcap file's magic, a pcapng section, a
DCE/RPC PDU's data representation) states it as a `byte_order` attribute that
nested units inherit.

Bytes that no reader decodes stay a `Payload` with a `reason`: `unknown`,
`undecoded`, `encrypted`, `malformed`, `truncated`, `data` or `fragment`. A
reader that refuses its bytes does not fail the message: they stay a payload
with `reason: malformed` and the refusal as its `message`, and the units around
them stand; only a refusal by the outermost unit is an error. A port is a
hint, not a proof, so a reader reached by port may refuse.

## Coverage

The capture readers are at the crate root; each group after them is a public
module of the crate, and `DissectorTable::standard()` registers every reader
in all of them.

### Captures

- pcap in either byte order, with microsecond or nanosecond timestamps, snap
  lengths and a file cut off mid-record.
- pcapng: sections each in their own byte order, interface descriptions,
  enhanced, simple and obsolete packet blocks, name resolution, interface
  statistics, decryption secrets and custom blocks, with their options.
- Sun snoop (RFC 1761), big-endian, with its own datalink codes.
- `read_capture` tells the three apart by their signature.

### Link layer (`link`)

- Ethernet II, IEEE 802.3 with 802.2 LLC, and Novell's raw 802.3; SNAP;
  802.1Q VLAN tags and 802.1ad (Q-in-Q).
- ARP and RARP; PPP and PPPoE (discovery tags and session frames); SLIP as
  captures record it; Linux cooked capture (SLL and SLL2); BSD loopback.
- LLDP, STP (with RSTP and MSTP's extra byte), LACP, MPLS label stacks.
- IEEE 802.11 MAC headers, little-endian.
- Token Ring (802.5, with source routes) and FDDI.

### Internet layer (`internet`)

- IPv4 with options and IPv6 with its extension-header chain; fragments are
  marked, not reassembled.
- ICMP (with the obsolete RFC 950 messages, and errors quoting the packet
  read as IPv4), ICMPv6 with neighbor and multicast listener discovery, and
  IGMP versions 1 to 3.
- GRE versions 0 and 1 (the enhanced GRE PPTP uses), IP in IP, AH, and ESP
  up to its encrypted payload.
- IPX and AppleTalk DDP.

### Transport layer (`transport`)

- TCP with options (MSS, window scale, SACK, timestamps, and obsolete ones),
  UDP and UDP-Lite, SCTP chunks with the CRC-32c checked, DCCP, and SPX.
- Pseudo-header checksums are checked when the IP packet that carries the
  segment is in the tree.

### Text protocols (`text`)

- HTTP/0.9, 1.0 and 1.1 (RFC 9112) with bodies framed by `Content-Length`,
  by chunks or by close, pipelined messages, and upgrades handed on to
  HTTP/2 or WebSocket; RTSP and SIP in the same shape.
- Line protocols: SMTP, LMTP, POP3, IMAP (with `{n}` literals), FTP, NNTP,
  IRC, syslog (facility and severity), Whois, Gopher, Finger, Ident, Daytime
  and Quote of the Day. A body after `DATA`, an article or a listing is read
  as the Internet Message Format where it is one.
- The Internet Message Format (RFC 5322); Telnet with IAC negotiation and
  subnegotiation; the Time protocol (RFC 868); Echo, Discard and Character
  Generator as data.

### Binary application protocols (`application`)

- DNS (RFC 1035), multicast DNS and LLMNR: sections and records, with a
  compression pointer a field whose `target` refers to the label it reaches,
  record data read for A, NS, CNAME, SOA, PTR, MX, TXT, AAAA, SRV and EDNS
  OPT, and the two-byte length DNS has over TCP.
- DHCP and BOOTP, DHCPv6 with nested relay messages, NTP versions 1 to 4 and
  SNTP, TFTP with options, RIP versions 1 and 2 and RIPng, RADIUS, and
  NetBIOS's name, datagram and session services.

### ASN.1 (`asn1`)

- BER and DER (X.690), every element a field over its bytes with its tag's
  class and number. A `Schema` names the components a module defines; what it
  does not describe is still read by its universal type.
- Written in it: SNMP v1, v2c and v3 (with the user-based security model),
  LDAP v2 and v3, Kerberos 5 (with its TCP length prefix), and X.509 v3
  certificates (names, validity, public key, extensions).

### Secured protocols, up to the point of encryption (`secure`)

- SSL 2.0 and 3.0, and TLS 1.0 to 1.3: records, the hellos and their
  extensions (SNI, ALPN, supported versions, groups, signature schemes, key
  shares), certificate chains read as X.509, and everything after a change of
  cipher spec sealed.
- DTLS 1.0, 1.2 and 1.3, including 1.3's unified header.
- SSH 1 and 2: identification lines, binary packets, KEXINIT's algorithm
  lists, the Diffie-Hellman, ECDH and group exchanges, up to NEWKEYS; SSH 1's
  CRC-32 is checked.
- IKEv1 and IKEv2 with their payloads, on port 500 and behind NAT on port
  4500 (non-ESP marker, keepalives, ESP handed on).
- Sealed bytes stay a `Payload` with `reason: encrypted`; nothing is
  decrypted.

### Multiplexed protocols (`multiplexed`)

- HTTP/2 frames with HPACK decoding every header (Huffman strings and the
  dynamic table per direction), reached when a unit is handed on as
  `http@2`, by the client preface (prior knowledge), or by an h2c upgrade.
- HTTP/3 frames with QPACK field sections (dynamic-table references keep
  their index), and QUIC versions 1 and 2: long and short headers, coalesced
  packets, Retry and Version Negotiation, with protected parts kept as such.
- WebSocket frames after an upgrade, unmasked; gRPC length-prefixed messages
  on gRPC streams, carried across DATA frames.

### Routing (`routing`)

- BGP-4 with capabilities, two- and four-byte AS paths, communities,
  multiprotocol routes and route refresh.
- OSPFv2 with router, network, summary and external advertisements, and
  OSPFv3.
- IS-IS Hellos, link-state PDUs and sequence-number PDUs under LLC, with
  their TLVs.
- VRRP versions 2 and 3, and PIM-SM's Hellos, Registers (the packet they
  carry read as IP), Register-Stops, Join/Prunes, Bootstraps and Asserts.

### Remote calls and file sharing (`remote`)

- ONC RPC with AUTH_UNIX credentials and TCP record marking, and NFS 2, 3
  and 4 procedures (version 4's COMPOUND operations) as messages in NFS's
  language.
- DCE/RPC, connection-oriented and connectionless, read in the byte order
  each PDU declares, with binds' interfaces and transfer syntaxes.
- SMB 1 and SMB 2/3: headers, compound chains, NEGOTIATE, TREE_CONNECT paths
  and CREATE names, SMB 3's encrypted and compressed messages, and the
  direct-TCP frame on port 445.
- NetWare's NCP on IPX and over IP.

### Messaging (`messaging`)

- MQTT 3.1, 3.1.1 and 5.0 with properties; CoAP with its options; AMQP 0-9-1
  frames and methods and AMQP 1.0 performatives.

### Industrial (`industrial`)

- Modbus TCP function codes and exceptions; DNP3 link frames read
  little-endian, with every block's CRC checked, and the transport and
  application headers.

### Real-time media (`media`)

- RTP, and RTCP compound packets.
- STUN (RFC 8489 and the classic RFC 3489 form) and TURN, with XOR-mapped
  addresses unmasked, fingerprints checked, and ChannelData messages.

### Tunnels and proxies (`tunnel`)

- VXLAN carrying Ethernet; L2TP versions 2 and 3 (over UDP and over IP)
  control messages with their AVPs, and PPP in L2TPv2 data messages; PPTP's
  control connection.
- WireGuard's handshake and transport messages, little-endian; OpenVPN's
  control and data channels over UDP and TCP.
- SOCKS 4, 4a and 5, with username and password authentication.

### Obsolete networks (`legacy`)

- X.25 packets with BCD addresses and sequence numbers; Frame Relay with
  RFC 2427 and Cisco encapsulation; ATM AAL5 frames as SunATM and snoop
  record them.
- DECnet Phase IV routing and NSP headers, little-endian; CLNP and ES-IS
  with ISO's Fletcher checksum checked; NetBEUI's NetBIOS frames,
  little-endian, handing SMB on.
- AppleTalk's NBP and ATP (names in Mac OS Roman).

### Protocol specifications (`abnf`)

- `AbnfReader` reads an ABNF rule list (RFC 5234, with RFC 7405's
  case-sensitive strings) into a tree in the core vocabulary: rules as
  `Assignment`s, alternations and concatenations as `Group`s, repetitions as
  `Loop`s with their bounds, and rule references as `Name`s that point at the
  rule they mean. A reference to RFC 5234's core rules says `core`; an
  undefined rule, a rule defined twice and an `=/` before any `=` are
  `AbnfIssue`s.

### Conversations (`flow`)

- `TcpFlow::from_capture` reassembles each direction of each TCP
  conversation in a capture: retransmissions (the first copy kept, changed
  copies counted), reordering, lost segments (which split the stream into
  runs) and wrapped sequence numbers, with a new conversation for a reused
  port pair. `to_tree` reads the stream as the protocol its ports name into a
  `Flow` tree whose spans are offsets into the stream, and every message says
  which packets its bytes came from.

## Usage

```toml
[dependencies]
uast-net = "0.1"
uast-core = "0.1"
```

A UDP datagram holding a DNS query, read with every reader:

```rust
use uast_core::{AttributeValue, Grammar, WireNode};
use uast_net::{DissectorTable, uncovered};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
// Ports 49152 to 53, a length and no checksum; then a DNS query for `a.example`.
let parts: [&[u8]; 3] = [
    &[0xC0, 0x00, 0x00, 0x35, 0x00, 0x23, 0x00, 0x00],
    &[0x01, 0x01, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0],
    b"\x01a\x07example\x00\x00\x01\x00\x01",
];
let datagram = parts.concat();

let udp: Grammar = "udp".parse()?;
let tree = DissectorTable::standard().dissect(&udp, &datagram)?;
assert!(uncovered(&tree, datagram.len() as u64).is_empty());

let kind = |id| WireNode::from_type(tree.node(id).node_type);
let text = |id, key| tree.node(id).attribute(key).and_then(AttributeValue::as_text);

let units: Vec<_> = tree
    .pre_order_ids()
    .into_iter()
    .filter(|&id| kind(id) == Some(WireNode::Unit))
    .map(|id| text(id, "language"))
    .collect();
assert_eq!(units, [Some("code:udp"), Some("code:dns")]);

let question = tree
    .pre_order_ids()
    .into_iter()
    .find(|&id| kind(id) == Some(WireNode::Field) && text(id, "name") == Some("name"))
    .expect("the question's name");
assert_eq!(text(question, "value"), Some("a.example"));
# Ok(())
# }
```

A capture file, and the TCP conversations in it:

```rust
use uast_core::WireNode;
use uast_net::{DissectorTable, TcpFlow, read_capture};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/http-flow.pcap");
let bytes = std::fs::read(path)?; // pcap, pcapng or snoop
let table = DissectorTable::standard();
let capture = read_capture(&bytes, &table)?;

let flows = TcpFlow::from_capture(&capture, &bytes);
let request = &flows[0];
assert_eq!(request.stream, b"GET /index.html HTTP/1.1\r\nHost: a\r\n\r\n");

let tree = request.to_tree(&table)?;
let flow = tree.body().expect("a flow");
let kind = WireNode::from_type(tree.node(flow).node_type);
assert_eq!(kind, Some(WireNode::Flow));
# Ok(())
# }
```

A protocol's specification:

```rust
use uast_net::abnf::{AbnfIssue, AbnfReader};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let rules = "greeting = \"HELO\" SP domain CRLF\r\n";
let document = AbnfReader::read(rules)?;
// SP and CRLF are core rules; `domain` is defined nowhere.
assert!(matches!(
    document.issues.as_slice(),
    [AbnfIssue::Undefined { name, .. }] if name == "domain"
));
# Ok(())
# }
```

A protocol this crate does not read can be added with a `Dissector` of its
own, registered with `DissectorTable::register` or `with`.

## Limits

- Nothing is decrypted: TLS, DTLS, SSH, IPsec ESP, QUIC, WireGuard and
  OpenVPN data stay `encrypted` payloads.
- IP fragments are not reassembled; only TCP is reassembled into flows.
- Units nest at most `DissectorTable::MAX_DEPTH` (32) deep; deeper is
  `NetError::TooDeep`.
- Depth varies by protocol, as each section above says, and some bodies
  stay bytes: NFS replies' results, SMB commands other than those listed,
  AMQP 0-9-1 method arguments, DNP3 objects, and OSPF advertisement bodies
  other than version 2's router, network, summary and external ones.

## Through `uast-grammar`

The `net` feature of [uast-grammar](https://crates.io/crates/uast-grammar) is
on by default and re-exports this crate as the module `uast_grammar::net`
(`uast_grammar::net::DissectorTable`, `uast_grammar::net::read_capture`, and
so on). `WireNode` is not re-exported by the facade; it is in
[uast-core](https://crates.io/crates/uast-core).

## License

MIT. See [LICENSE](LICENSE).

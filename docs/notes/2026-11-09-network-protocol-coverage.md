# Network protocols: gaps and a plan to cover them

*2026-11-09. Erica asked for the UAST to represent all common network
protocols, obsolete as well as current. This note audits what the UAST can say
about a protocol today, decides the shape protocol trees take, and orders the
work into pull requests in the way the language-coverage plan
([2026-11-06](2026-11-06-language-coverage-gaps.md)) did.*

"Every protocol" is not a closed set any more than "every language" is, so the
note asks a question that can be answered: **for a representative protocol of
each layer and era, can the UAST name it, hold a captured or written message
of it without loss, locate every field, and say what protocol its payload
carries?** The catalog at the end is the sample, and each row says how deep
the support goes.

## What the UAST could say about a protocol before this plan

Nothing, at every layer. The table is the baseline on `main` before N1; each
step's status is recorded in the plan below as it lands.

| Question | Today | Why |
|---|---|---|
| Name a protocol | **No.** `code:tcp`, `code:http@1.1`, `code:dns` are all rejected | `GrammarName::LISTED` has no protocol; the only near miss is `abnf`, the grammar notation text protocols are specified in |
| Read a capture file | **No.** pcap and pcapng are not `FileFormat`s | the archive layer stops at documents, media, checkpoints and disks |
| Hold a binary message | Only as an empty-span, attribute-only tree in the disk style | no dialect has fields smaller than a byte, and none locates a field |
| Hold a text message (an HTTP request, an SMTP session) | As a flat `Document` | no parser knows request lines, header fields, or body framing |
| Say what a payload carries | **No** | the demultiplexing keys (EtherType, IP protocol number, port, ALPN) have no types |
| Follow one conversation | **No** | nothing reassembles a TCP stream or pairs a request with its response |
| Check a checksum | Only CRC-32 and CRC-32C, for disks | the Internet checksum and the pseudo-header are missing |

The core is ready for most of this. D1 gave every artificial language a
`code:<name>[@<version>]` identity, and a protocol is an artificial language
with a grammar — usually an ABNF one for text protocols and a field diagram
for binary ones. D6 lets any node name its own language, which is exactly what
encapsulation is: an Ethernet frame whose payload is IPv4, whose payload is
TCP, whose payload is HTTP. And the disk family established the
claim-and-verdict pattern every checksummed header needs.

## Gaps

### W1. Protocols cannot be named (blocker)

No protocol is a registered grammar. Versions matter more here than for most
languages: HTTP/1.1, HTTP/2 and HTTP/3 share semantics and have nothing in
common on the wire; SSL 2.0 and TLS 1.3 likewise; SNMP v1, v2c and v3 differ in
their message headers. The `@<version>` form D1 added covers this without new
machinery: `code:http@2`, `code:tls@1.3`, `code:ssh@1`.

A protocol also has facts a programming language does not: the layer it sits
at, whether it is binary or text on the wire, whether it is current, legacy or
obsolete, and the document that defines it. These are closed sets, so they are
types (`ProtocolLayer`, `WireEncoding`, `ByteOrderRule`, `ProtocolStatus`), carried by a catalog
keyed by `GrammarName` rather than by attributes on every node.

### W2. Binary trees cannot locate a field

The disk dialects give every node an empty span and every fact as an
attribute, because a disk image has no text and its structures are large.
That is the wrong choice for packets: a packet is small, and the first thing
anyone reading a dissection wants is *where* a field is — the byte pane of a
protocol analyzer. Spec 0001 only requires that spans nest (INV-4) and never
says they count characters, so protocol trees use **byte spans into the
message**, and a node's span is the bytes it was read from. Fields narrower
than a byte (IPv4's 4-bit version, its 13-bit fragment offset, TCP's flag bits)
carry `bit_offset` and `bits` attributes beside a span over the bytes that
contain them.

### W3. No shared vocabulary for a protocol data unit

Binary protocols differ in their fields and agree in their shape: a header of
fixed fields, an optional list of options (usually type–length–value), and a
payload that is the next protocol's unit. Text protocols agree in a different
shape: a start line, header fields, and a framed body. Giving each of a
hundred-plus protocols its own dialect id would spend ids on a distinction the
node kinds do not make. One **`wire` dialect** carries the shared shape, and
each unit names its protocol with the D6 `language` attribute:

| Kind | Children | What it is |
|---|---|---|
| `Capture` | `Packet`* | A capture file: its link type, snap length, time resolution |
| `Packet` | `Unit` | One captured frame: timestamp, captured and original length, interface |
| `Unit` | `Header`, `Options`?, `Unit` \| `Payload` \| `Message`* | One protocol's data unit; `language` = `code:<protocol>` |
| `Header` | `Field`* | A protocol's fixed header |
| `Field` | `Field`* (subfields, as in a flags byte) | One field: `name`, `value`, `bit_offset`/`bits` when not byte-aligned |
| `Options` | `Option`* | A TLV list (IPv4 and TCP options, DHCP options, TLS extensions) |
| `Option` | `Field`* | One option, with its `kind` and `length` |
| `Payload` | — | Bytes no reader decoded: unknown protocol, encrypted, or truncated, with `reason` |
| `Message` | `StartLine`?, `HeaderField`*, `Body`? and tokens | One message of a text protocol, with real text tokens |
| `StartLine` | tokens | A request or status line, or an SMTP command or reply line |
| `HeaderField` | tokens | One `name: value` field, folding included |
| `Body` | ⟨any⟩ | A framed body; may open an embedded language (`code:json`, `code:html`) |
| `Flow` | `Message`* \| `Unit`* | One direction or both of a reassembled conversation |

Text protocols keep spec 0001's losslessness: every byte of an HTTP request is
in exactly one token, so the request can be written back out byte for byte.
Binary units are lossless by span instead: the packet bytes are kept beside the
tree, and every byte is covered by a field, an option or a payload. A gap in
that coverage is a reader bug, and the tests check for it.

### W4. Payloads cannot say what they carry

Demultiplexing keys are registered numbering spaces, so they are types:
`EtherType`, `IpProtocolNumber`, `LinkType` (the tcpdump.org registry) and
`PortNumber` with a well-known-port table. A `Dissector` trait reads one
protocol's unit and names the next protocol, and a table of dissectors keyed by
those types decides who reads the payload. A port is a hint, not a proof
(anything can run on 443), so a dissector reached by port may refuse, and the
bytes then stay a `Payload` with `reason: undecoded`.

### W5. No captures

pcap (every link type in the registry), pcapng (sections, interfaces, enhanced
and simple packet blocks, comments) and the obsolete Sun snoop format are the
files packets arrive in. They become `FileFormat`s with signatures, in the
same way the disk work added image formats.

### W6. No conversations

A TCP segment is rarely a whole HTTP message. A flow is reassembled per
direction (sequence numbers, retransmissions, gaps), and the application
protocol is read over the reassembled bytes. That stream is not the capture's
bytes, so a flow is **its own tree** whose source is the reassembled stream,
and each message records which packets its bytes came from. Requests and
responses pair by position (HTTP/1.1, SMTP), by stream id (HTTP/2, QUIC) or by
transaction id (DNS, DHCP).

### W7. Encryption ends dissection

TLS application data, SSH after key exchange, IPsec ESP and QUIC's protected
payloads are opaque without keys. Readers decode everything that is in the
clear — the TLS handshake through ServerHello, SSH's version exchange and
KEXINIT, QUIC's invariant and long headers — and mark the rest as a `Payload`
with `reason: encrypted`. Decrypting with a key log is a possible later step and
is out of scope here.

### W9. Byte order is not part of the grammar

Erica asked for endianness to be tracked in the grammar and swapped where it
matters, and only where it changes meaning. Most protocols fix their order — IP,
TCP and DNS are big-endian ("network byte order") in every message, SMB and
DNP3 are little-endian — and for them the order is a fact of the grammar, not
of any message, so it is stated once in the protocol catalog
(`ByteOrderRule::Fixed`) and no node repeats it. A few formats let each
message choose: a pcap file's magic number says which order its headers were
written in, a pcapng section says so per section, a DCE/RPC PDU carries a data
representation label, an X11 connection opens with `B` or `l`. For those
(`ByteOrderRule::Declared`) the same bytes mean different numbers depending on
the declaration, so the tree records it: the `byte_order` attribute
(`little` | `big`) on the node the declaration governs, inherited by its
descendants like `language`, and on a field only where that field's order
differs from what it inherits (Modbus RTU's little-endian CRC under a
big-endian PDU). Text protocols are `Unordered`: no byte order can change what
they say.

The type is `uast_core::ByteOrder`, shared with the instruction-set work, which
uses the same attribute for bi-endian ISAs (an ELF file's `EI_DATA`, an ARM
section in big-endian mode). Readers decode through it, so swapping is one
place, not a `from_be_bytes` per field.

### W8. Protocol specifications are not trees

Text protocols are specified in ABNF (RFC 5234), and many binary ones in ASN.1.
`abnf` is already a listed grammar with no reader. A reader that turns an ABNF
rule list into a tree makes a protocol's specification as representable as its
messages. ASN.1's BER and DER encodings are also how SNMP, LDAP, Kerberos and
X.509 certificates are written, so the encoding rules are shared infrastructure,
not one protocol's detail.

## Depth of support

"All common protocols" is reachable only if each protocol is cheap once the
infrastructure exists, and honest only if the note says how deep each one goes.
Every protocol in the catalog gets one of three depths:

- **Full** — every header field, option and sub-structure, with checksums
  verified and the payload handed on.
- **Header** — the fixed header and the demultiplexing key; the rest is a
  `Payload`.
- **Named** — the protocol has an identity, catalog facts and a demux entry, so
  its payload is labelled `language: code:<name>`; its bytes stay a `Payload`.

Nothing is left unnamed. Obsolete protocols are mostly *Header* or *Full*,
because their formats are small and fixed: IPX, AppleTalk DDP, Gopher, Finger
and the RFC 86x simple services fit in a page of code each.

## Shared infrastructure with the instruction-set work

A parallel thread is adding CPU and GPU instruction sets. Agreed between the
two threads:

- That work adds `uast_core::ByteOrder` (little, big) with its read, write and
  swap helpers; protocol readers reuse it rather than adding a second one, and
  both use the `byte_order` attribute the same way (W9).
- Dialect ids are taken when a PR merges, not when it is written: whoever
  merges second takes the next free ids, and no note hard-codes an id before
  then. This note therefore says "the `wire` dialect", not a number.
- A bit-field location (`bit_offset`, `bits`) is introduced here; if the
  instruction work needs the same type, it moves to `uast-core`.

## Plan

Each step is one pull request, in this order. Steps N4 onwards are batches of
protocols over the same infrastructure, so their order can bend to what turns
out to be shared.

| Step | Scope | Closes |
|---|---|---|
| N0 | This note | — |
| N1 | Every catalog protocol is a `code:` grammar name, versions where they differ on the wire; a `Protocol` catalog with `ProtocolLayer`, `WireEncoding`, `ByteOrderRule`, `ProtocolStatus` and the defining standard | W1, W9 |
| N2 | `uast-net` crate and the `wire` dialect: node kinds, byte spans, bit fields, the `Dissector` trait and demux tables (`EtherType`, `IpProtocolNumber`, `PortNumber`, `LinkType`), the Internet checksum, coverage checking | W2–W4 |
| N3 | Captures: pcap, pcapng, snoop as `FileFormat`s and as `Capture` trees | W5 |
| N4 | Link layer: Ethernet II, 802.3/LLC/SNAP, 802.1Q and Q-in-Q, ARP, RARP, PPP, PPPoE, SLIP, Linux cooked capture, BSD loopback, LLDP, STP, MPLS; obsolete Token Ring and FDDI | — |
| N5 | Internet layer: IPv4 with options, IPv6 with extension headers, ICMP, ICMPv6 with neighbor discovery, IGMP, GRE, AH, ESP; obsolete IPX and AppleTalk DDP | — |
| N6 | Transport: TCP with options, UDP, UDP-Lite, SCTP chunks, DCCP; obsolete SPX; IP hands its addresses down so transport checksums are checked | — |
| N6b | Flows: per-direction TCP reassembly into `Flow` trees | W6 |
| N7 | Text protocols over one line-protocol reader: HTTP/0.9, 1.0 and 1.1 (chunked bodies), SMTP, POP3, IMAP (literals), FTP, NNTP, SIP, RTSP, IRC, Telnet (IAC negotiation), Whois, syslog, the Internet Message Format; obsolete Gopher, Finger, Ident, rlogin, and the RFC 86x simple services | — |
| N8 | Binary application protocols in the clear: DNS (with compression pointers as node references), mDNS, LLMNR, DHCP and BOOTP, DHCPv6, NTP and SNTP, TFTP, RIP and RIPng, NetBIOS name, datagram and session services, RADIUS | — |
| N9 | ASN.1 BER and DER, and what is written in them: SNMP v1, v2c and v3, LDAP, Kerberos, X.509 certificates | W8 |
| N10 | Secured protocols up to the point of encryption: SSL 2.0 and 3.0, TLS 1.0–1.3 records and handshake (SNI, ALPN, certificates), DTLS, SSH 1 and 2, IKE | W7 |
| N11 | Multiplexed protocols: HTTP/2 frames with HPACK, QUIC long and short headers with variable-length integers, HTTP/3 frames with QPACK, WebSocket, gRPC framing | — |
| N12 | The remaining catalog at the depth it lists: SMB 1–3, ONC RPC and NFS, DCE/RPC, BGP, OSPF, IS-IS, VRRP, MQTT, CoAP, AMQP, Modbus, DNP3, RTP and RTCP, STUN and TURN, VXLAN, L2TP, PPTP, WireGuard, OpenVPN; obsolete NCP, X.25, Frame Relay, ATM AAL5, DECnet, NetBEUI | — |
| N13 | An ABNF reader: a protocol's specification as a tree | W8 |

## Catalog

The sample, by layer. *Status* is current, legacy (still deployed, superseded)
or obsolete (historic; in captures and archives rather than on networks).
*Depth* is the target after the plan; the step is where it lands.

### Captures

| Protocol | Encoding | Status | Depth | Step |
|---|---|---|---|---|
| pcap | binary | current | Full | N3 |
| pcapng | binary | current | Full | N3 |
| snoop | binary | obsolete | Full | N3 |

### Link

| Protocol | Encoding | Status | Depth | Step |
|---|---|---|---|---|
| Ethernet II, IEEE 802.3, LLC, SNAP | binary | current | Full | N4 |
| IEEE 802.1Q, 802.1ad | binary | current | Full | N4 |
| ARP | binary | current | Full | N4 |
| RARP | binary | obsolete | Full | N4 |
| PPP, PPPoE | binary | legacy | Full | N4 |
| SLIP | binary | obsolete | Full | N4 |
| Linux cooked capture (SLL, SLL2), BSD loopback | binary | current | Full | N4 |
| LLDP, STP, LACP | binary | current | Full | N4 |
| MPLS | binary | current | Full | N4 |
| IEEE 802.11 | binary | current | Header | N4 |
| Token Ring (802.5), FDDI | binary | obsolete | Header | N4 |
| X.25, Frame Relay, ATM AAL5 | binary | obsolete | Header | N12 |
| ARCNET, LocalTalk | binary | obsolete | Named | N1 |

### Internet

| Protocol | Encoding | Status | Depth | Step |
|---|---|---|---|---|
| IPv4, IPv6 | binary | current | Full | N5 |
| ICMP, ICMPv6, IGMP | binary | current | Full | N5 |
| GRE, IP-in-IP | binary | current | Full | N5 |
| AH | binary | current | Full | N5 |
| ESP | binary | current | Header (encrypted) | N5 |
| OSPF, IS-IS, VRRP, PIM | binary | current | Full | N12 |
| IPX | binary | obsolete | Full | N5 |
| AppleTalk DDP | binary | obsolete | Full | N5 |
| DECnet, CLNP, NetBEUI | binary | obsolete | Header | N12 |

### Transport

| Protocol | Encoding | Status | Depth | Step |
|---|---|---|---|---|
| TCP, UDP | binary | current | Full | N6 |
| UDP-Lite, SCTP, DCCP | binary | current | Full | N6 |
| QUIC | binary | current | Header (protected payload) | N11 |
| SPX | binary | obsolete | Full | N6 |
| AppleTalk ATP, NBP | binary | obsolete | Header | N12 |

### Session and security

| Protocol | Encoding | Status | Depth | Step |
|---|---|---|---|---|
| TLS 1.0–1.3, DTLS | binary | current (1.0, 1.1 legacy) | Full to encryption | N10 |
| SSL 2.0, 3.0 | binary | obsolete | Full to encryption | N10 |
| SSH 2 | mixed | current | Full to encryption | N10 |
| SSH 1 | mixed | obsolete | Header | N10 |
| IKE (ISAKMP) | binary | current | Full to encryption | N10 |
| NetBIOS (NS, DGM, SSN) | binary | legacy | Full | N8 |
| ONC RPC, DCE/RPC | binary | legacy | Full | N12 |
| SOCKS 4, 5 | binary | legacy | Full | N12 |
| L2TP, PPTP | binary | legacy / obsolete | Header | N12 |
| WireGuard, OpenVPN | binary | current | Header | N12 |
| Kerberos | ASN.1 | current | Full | N9 |
| RADIUS | binary | current | Full | N8 |
| TACACS+, Diameter | binary | current | Named | N1 |

### Application, text

| Protocol | Status | Depth | Step |
|---|---|---|---|
| HTTP/1.1, HTTP/1.0 | current / legacy | Full | N7 |
| HTTP/0.9 | obsolete | Full | N7 |
| SMTP, ESMTP, LMTP | current | Full | N7 |
| POP3, IMAP4 | current | Full | N7 |
| FTP | legacy | Full | N7 |
| SIP, RTSP | current | Full | N7 |
| NNTP | legacy | Full | N7 |
| IRC | legacy | Full | N7 |
| Telnet | obsolete | Full | N7 |
| syslog, Whois | current | Full | N7 |
| Internet Message Format (RFC 5322), MIME | current | Full | N7 |
| Gopher, Finger, Ident | obsolete | Full | N7 |
| rlogin, rsh, rexec | obsolete | Full | N7 |
| Echo, Discard, Daytime, Time, QOTD, Chargen | obsolete | Full | N7 |
| XMPP | current | Header (body is `code:xml`) | N7 |
| Redis RESP, Memcached, STOMP | current | Named | N1 |
| UUCP, WAIS | obsolete | Named | N1 |

### Application, binary

| Protocol | Status | Depth | Step |
|---|---|---|---|
| DNS, mDNS, LLMNR | current | Full | N8 |
| DHCP, DHCPv6 | current | Full | N8 |
| BOOTP | obsolete | Full | N8 |
| NTP, SNTP | current | Full | N8 |
| TFTP | legacy | Full | N8 |
| RIP v1, v2, RIPng | legacy | Full | N8 |
| SNMP v1, v2c, v3 | current (v1 obsolete) | Full | N9 |
| LDAP | current | Full | N9 |
| X.509 | current | Full | N9 |
| HTTP/2, HPACK | current | Full | N11 |
| HTTP/3, QPACK | current | Full | N11 |
| WebSocket, gRPC | current | Full | N11 |
| SMB 2, 3 | current | Header | N12 |
| SMB 1 (CIFS) | obsolete | Header | N12 |
| NFS | current | Header | N12 |
| BGP | current | Full | N12 |
| MQTT, CoAP, AMQP | current | Full | N12 |
| Modbus, DNP3 | current | Full | N12 |
| RTP, RTCP | current | Full | N12 |
| STUN, TURN | current | Full | N12 |
| VXLAN | current | Full | N12 |
| NetWare Core Protocol | obsolete | Header | N12 |
| AFP, X11 | obsolete / legacy | Named | N1 |
| RDP, VNC (RFB), BitTorrent | current | Named | N1 |
| XMODEM, YMODEM, ZMODEM, Kermit | obsolete | Named | N1 |

### Specifications

| Grammar | Status | Depth | Step |
|---|---|---|---|
| ABNF (RFC 5234) | current | Full reader | N13 |
| ASN.1 BER and DER | current | Full codec | N9 |

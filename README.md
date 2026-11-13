# uast

An abstract syntax tree workspace that can grow language-by-language.

## Workspace crates

- `uast-core`: shared UAST document, fragment, archive, encoding, language, stream, and speaker types
- `uast-text`: plain-text tokenization into the shared UAST model
- `uast-rust`: Rust parsing built on `syn`
- `uast-javascript`: JavaScript parsing built on `swc_ecma_parser`
- `uast-typescript`: TypeScript parsing built on `swc_ecma_parser`
- `uast-natural-language`: natural-language analysis over the shared language model, and `DiscourseParser`, which reads text in any human language into a lossless `Discourse › Paragraph › Sentence › Token` tree
- `uast-chumsky`: UAST notation parsing built on the `chumsky` combinators
- `uast-treesitter`: a bridge from tree-sitter CSTs to the spine, with reference Rust and TypeScript dialects
- `uast-geo`: geospatial formats read into the shared Simple Features geometry model (`uast_core::Geometry`) and the `geo` dialect — GeoJSON, WKT and EWKT (read losslessly and written back), WKB, EWKB and GeoPackage geometry blobs (read over byte spans and written back), and shapefiles (`.shp`, `.shx` checked against it, the `.dbf` attribute table in its `.cpg` encoding, and the `.prj`), coordinate reference systems in WKT 1, ESRI WKT and WKT 2 (checked against the register's kind and axis order), KML, GPX and GML (over the shared XML reader, the geometry elements re-typed in place and GML found wherever it is embedded), and GeoTIFF's georeferencing over TIFF and BigTIFF directories, with world files; FlatGeobuf, PMTiles and MBTiles headers, GeoParquet footers (the `geo` metadata over a Thrift walk) and TopoJSON topologies (arcs decoded, references checked); and cell references (geohash, plus codes, MGRS over UTM, H3 and S2 ids) in `uast-core`, with each ring's closure and winding and each bounding box checked and kept beside the claim
- `uast-gguf`: GGUF checkpoints, read into a tree of a header, a metadata table and tensor descriptors
- `uast-safetensors`: safetensors checkpoints, read into a tree of an optional metadata map and tensor descriptors
- `uast-json`: JSON (a checkpoint's `config.json`, tokenizer and index files) as the core data node types
- `uast-rustgen`: a compiler from a UAST to Rust — a code `Module` in the core vocabulary is lowered into the checked `uast-semantic` IR and emitted as a Cargo package, and anything it cannot translate exactly is an error (see [what it accepts](crates/uast-rustgen/README.md)); a program of the dynamic layer is rendered as Rust over the `uast-eval` runtime instead
- `uast-build`: what a build builds, apart from the build system that describes it — targets with their sources, defines, include directories, compiler flags and dependencies, and the actions that generate files. Each build or packaging language (GN now; Make, CMake, autoconf, package manifests to come) evaluates into this one graph
- `uast-gn`: GN, Chromium's build language, as a language (`code:gn`) — each file read into a lossless tree, comments included, and a build evaluated from its files alone the way `gn gen` does it: `.gn`, `args.gn`, `BUILDCONFIG.gn` once per toolchain, imports, `declare_args`, templates, `set_defaults`, configs and their propagation, into a `uast-build` graph. Nothing is run; files and `exec_script` results come through a host
- `uast-eval`: a generic evaluator for `uast-semantic` programs of any source language, including the dynamic layer (maps, tuples, closures, classes, exceptions); a host supplies the language's built-ins and the outside world (see [the host](crates/uast-eval/README.md))
- `uast-python`: Python as a language (`code:python`): read into a lossless tree, lowered into the dynamic layer of `uast-semantic`, and run by `uast-eval` with Python's built-ins and the standard library build scripts use, written natively (some through rython's `stdpython`) or in Python, over an environment that tests can make virtual (see [the crate](crates/uast-python/README.md))
- `uast-preprocessor`: the C and C++ preprocessor as a language of its own — each file read into a `code:c-preprocessor` tree of text lines, directives and conditionals, and a translation unit's trees turned into its tree of tokens: includes found in the configured directories, macros expanded with the standard's rescanning rules (`#`, `##`, `__VA_ARGS__`, `__VA_OPT__`), one branch of each conditional taken; every token keeps the file and byte it was written at and the macro that made it. Target macros and compiler queries come from its configuration, and anything it cannot carry out faithfully (such as `#pragma pack`) is an error
- `uast-cxx`: C++ read with its meaning, as a compiler's front end reads it: a preprocessed translation unit's declarations (namespaces, classes and their members, templates and specializations, enums, aliases, functions and variables), parsed with name lookup so that a type is told from a value and a template's `<` from less-than. Bodies, initializers and other expressions are kept as the tokens they span. It reads V8 metagen's whole header closure (libc++, abseil, V8's object headers; 1.8M tokens) with no errors in under a second
- `uast-deps`: an opt-in, non-executing depot_tools DEPS frontend with lossless syntax and declarative evaluation (see [supported semantics](crates/uast-deps/README.md))
- `uast-tokenizer`: a checkpoint's `tokenizer.json` as a grammar — the algorithm, a vocabulary whose ids are addresses, a ranked merge table, added tokens with their flags, and the normalize/split/post-process/decode pipeline, and a check that it says the same thing as the `tokenizer.ggml.*` keys in a GGUF
- `uast-xml`: XML 1.0 with namespaces as a lossless tree in the `xml` dialect — every byte in one token, every construct a node with its span, references decoded beside their spans — and `XmlDocument` for reading names, attributes and text back out
- `uast-mesh`: polygon meshes in the `mesh` dialect — STL (ASCII and binary), Wavefront OBJ, PLY (ASCII and binary in both byte orders), OFF, 3MF packages (unzipped to their 3D model, with units, objects, components and build items, and vertex indices and object references checked), COLLADA documents (geometry sources and primitives with counts, indices and `#id` references checked, and visual scenes), X3D scenes (the scene graph and geometry, with `DEF`/`USE` and `ROUTE` names and index fields checked), and glTF 2.0 as `.gltf` or GLB with accessor-bounds verdicts — lossless by token or by byte span, with the vertices and faces they hold
- `uast-model`: equation-based models in the `model` dialect — FMI 2.0 and 3.0 model descriptions with typed variables, causality, variability, units checked against their base-unit dimensions, and model-structure references checked; SBML Levels 2 and 3 with reactions, rules and events; and CellML 1.0, 1.1 and 2.0 with components, connections and resets; and Modelica 3.x source read to its class structure (classes, components with their prefixes and units, `connect` equations, and equation and algorithm sections, with equations kept as tokens). SBML and CellML equations keep their MathML, report its span and read its meaning, and references, units and constants are checked. Rigid-body models too: URDF, SDFormat and MJCF (with its default classes) as bodies, joints, inertia, geometry and frames, with references, limits and inertia checked and the joints required to form a tree
- `uast-cad`: exact CAD and BIM exchange in the `cad` dialect — STEP (ISO 10303-21) files of AP203, AP214, AP242 and IFC as numbered instances whose `#n` references resolve to the instances they name, with the header and schema read and duplicate and dangling instances checked; and IGES at the depth of its fixed-format sections, with the global parameters, unit and version read and the directory, sequence numbers and terminate counts checked
- `uast-disk`: disks rather than files — the GUID partition table and the master boot record that declare a layout, the ISO 9660, squashfs, ext2/3/4 and FAT filesystems an image can carry, and the qcow2, VHD, VHDX, VDI and VMDK images that map a virtual disk onto a file
- `uast-net`: network protocols — the `wire` dialect's dissector table, which nests each protocol's unit inside the one that carries it, the EtherType, IP protocol, port and link-type registries that say what a payload is, byte-order handling per protocol grammar, the Internet checksum, and readers for pcap, pcapng and snoop captures, the link layer (Ethernet to Token Ring) and the internet layer (IPv4, IPv6, ICMP, IGMP, GRE, IPsec, IPX, AppleTalk DDP), the transport layer (TCP, UDP, UDP-Lite, SCTP, DCCP, SPX) and text protocols (HTTP/0.9–1.1, RTSP, SIP, SMTP, POP3, IMAP, FTP, NNTP, IRC, Telnet, syslog, the Internet Message Format and the RFC 86x services) as messages whose every byte is a token, and binary application protocols (DNS with compression pointers as references to the labels they reach, mDNS, LLMNR, DHCP, BOOTP, DHCPv6, NTP, SNTP, TFTP, RIP, RIPng, the NetBIOS services and RADIUS), ASN.1 in BER and DER with the protocols written in it (SNMP v1, v2c and v3, LDAP, Kerberos 5 and X.509 certificates), every element a field named from its module, secured protocols read up to the point of encryption (SSL 2.0 and 3.0, TLS 1.0–1.3 with SNI, ALPN and certificate chains, DTLS 1.0–1.3, SSH 1 and 2 through the key exchange, IKEv1 and IKEv2 with NAT traversal) with what is sealed kept as encrypted payloads, multiplexed protocols (HTTP/2 frames with HPACK decoding every header, after prior knowledge or an h2c upgrade; HTTP/3 frames with QPACK; QUIC v1 and v2 long and short headers; WebSocket frames, unmasked, after an upgrade; gRPC length-prefixed messages on gRPC streams, carried across DATA frames), routing protocols (BGP-4 with capabilities, two- and four-byte AS paths, communities and multiprotocol routes; OSPFv2 with router, network, summary and external advertisements and OSPFv3; IS-IS Hellos, LSPs and sequence-number PDUs under LLC; VRRP 2 and 3; PIM-SM Hellos, Join/Prunes, Asserts and Registers with the packet they carry), remote calls and file sharing (ONC RPC with AUTH_UNIX credentials and record marking, NFS 2, 3 and 4 procedures as messages in NFS's language; DCE/RPC read in the byte order each PDU declares, with binds' interfaces and transfer syntaxes; SMB 1 and SMB 2/3 headers, compound chains, NEGOTIATE, TREE_CONNECT paths and CREATE names, SMB 3's encrypted and compressed messages; NetWare's NCP on IPX and over IP), messaging protocols (MQTT 3.1.1 and 5 with properties, CoAP with its options, AMQP 0-9-1 frames and methods and AMQP 1.0 performatives), industrial protocols (Modbus/TCP function codes and exceptions; DNP3 frames read little-endian, each block's CRC checked), real-time media (RTP and RTCP compound packets; STUN and TURN with XOR-mapped addresses unmasked, fingerprints checked and ChannelData), tunnels and proxies (VXLAN carrying Ethernet; L2TP 2 and 3 control messages with their AVPs, and PPP in its data messages; PPTP's control connection; WireGuard's handshake and transport messages, read little-endian; OpenVPN's control and data channels over UDP and TCP; SOCKS 4, 4a and 5 with username and password), obsolete networks (X.25 packets with their BCD addresses and sequence numbers; Frame Relay with RFC 2427 and Cisco encapsulation; ATM's AAL5 frames as SunATM and snoop record them; DECnet Phase IV routing and NSP headers, read little-endian; CLNP and ES-IS with ISO's Fletcher checksum checked; NetBEUI's NetBIOS frames, read little-endian, handing SMB on; AppleTalk's NBP and ATP), protocol specifications written in ABNF (RFC 5234 and RFC 7405) as trees whose rule references point at the rules they name, and TCP conversations reassembled per direction — retransmissions, reordering, lost segments and wrapped sequence numbers — into `Flow` trees whose messages name the packets they came from

The root `uast` crate re-exports `uast-core` and, by feature, the language crates.

## Physical quantities

`uast-core` holds numbers with units as types (`uast_core::quantity`). A
`Unit` is what was written — prefixed catalog atoms to integer powers — and
its `Dimension` (the seven SI base dimensions plus plane angle) and exact
`Factor` (a `Rational` × 10ᵏ × πʲ) are derived from it. Units read from UCUM
(`kg.m/s2`, the grammar `code:ucum`) and from the SI Brochure's print notation
(`kg·m/s²`), which refuses the ambiguous `J/kg·K`. A `Quantity` is a `Decimal`
value as stated (so `1.50` keeps its precision), a unit, and an optional
uncertainty: `"1.67262192(5)e-27 kg".parse::<Quantity>()`. Conversion is exact
where the factors are rational, affine for °C and °F, and refused between
different dimensions. The plan this begins is
[`docs/notes/2026-11-09-physical-model-coverage.md`](docs/notes/2026-11-09-physical-model-coverage.md).

## Encodings

A `Uast` holds already-decoded text; encodings are an outer layer. Raw bytes
convert with `From<&[u8]>` / `From<Vec<u8>>`, which decode as UTF-8 and
replace invalid sequences with U+FFFD. For strict, byte-order-mark-aware
handling, declare or detect an encoding with `Encoded` and call
`Encoded::decode` / `Encoded::parse`.

## Migrating

`Uast::from(String)` was removed in favor of byte-first input. Calls holding
already-decoded text move to `Uast::from_text(source)`; calls holding raw
bytes use `Uast::from(bytes)` directly, or `Encoded` when the encoding is
known and decoding must be strict.

## Serialization

Shared and parser types implement `serde::Serialize` and `serde::Deserialize`.
The one exception is `RustAst`: `syn` does not provide serde support for its
syntax tree.

## Specifications

The tree ABI is specified RFC-style in [`docs/specs/`](docs/specs/). Spec 0001
(universal AST: node vocabulary, production rules, dialect inheritance,
Stream effects) is the design-freeze document; implementations and property
tests are held to its invariants.
## Semantic analysis

The optional `semantic` feature re-exports `uast-semantic` as `uast::semantic`:
a target-independent scalar IR with lexical name resolution, local type
inference, function/operator checks, and return-path diagnostics. See
[`uast-semantic`](crates/uast-semantic/README.md) for its deliberately bounded
semantics and frontend obligations. The optional `rustgen` feature re-exports
[`uast-rustgen`](crates/uast-rustgen/README.md), which emits Rust from that IR,
as `uast::rustgen`.

Tree-sitter spine nodes also preserve `syntax_kind`, `syntax_named`, and (when
present) `syntax_field` attributes. These bridge-owned grammar facts are
independent of a mapper's semantic `role`; generated trivia has no grammar
attributes. Consumers can lower syntax without reconstructing tree-sitter field
edges from child positions. The bridge overwrites these three reserved attributes
if a custom mapper supplied them.

## C/C++ syntax inference and parser limits

With the `treesitter` feature, `infer_c_family(source, Some("api.h"))`
tests both C and C++ grammars and returns independent `SyntaxSupport` evidence.
`CFamilyInference::preferred()` uses the filename only to break a tie: C++
syntax can override `.c`, and C-only syntax can override `.hpp`. The shared
`.h` suffix supplies no vote, so syntax accepted by both grammars remains
ambiguous. Headers containing `__cplusplus` conditional directives also remain
ambiguous pending preprocessing. This is syntax evidence, not compiler/type
checking or a substitute for a configured compilation database.

`parse_with_limits`, `spine_from_cst_with_limits`, and
`infer_c_family_with_limits` accept optional `ParseLimits`; the defaults set no
node or depth limit. An iterative preflight checks any limits the caller sets
and UTF-8 boundaries before spine construction, which grows the stack as needed
for deeply nested source. Limits bound conversion, not tree-sitter's initial
parse memory or execution time. Syntax diagnostics include positions.

use super::{ByteOrderRule, Protocol, ProtocolLayer, ProtocolStatus, WireEncoding};
use crate::ByteOrder;
use crate::language::{Grammar, GrammarName, GrammarVersion, SourceLanguage};
use std::collections::HashSet;

fn protocol(name: &str) -> &'static Protocol {
    let name: GrammarName = name.parse().expect("a listed name");
    name.protocol().expect("a catalogued protocol")
}

fn version(text: &str) -> GrammarVersion {
    text.parse().expect("a version")
}

#[test]
fn every_protocol_is_a_listed_grammar_once() {
    let mut seen = HashSet::new();
    for entry in Protocol::CATALOG {
        assert!(seen.insert(entry.name), "{} twice", entry.name);
        assert!(
            GrammarName::LISTED
                .binary_search(&entry.name.as_str())
                .is_ok(),
            "{} is not in GrammarName::LISTED",
            entry.name
        );
        assert_eq!(
            entry.name.dialect(),
            None,
            "{} spends a dialect id",
            entry.name
        );
        assert!(!entry.title.is_empty() && !entry.standard.is_empty());
    }
}

#[test]
fn every_protocol_and_version_is_a_code_language() {
    for entry in Protocol::CATALOG {
        let bare: SourceLanguage = format!("code:{}", entry.name).parse().expect("parses");
        assert_eq!(bare, SourceLanguage::Grammar(Grammar::new(entry.name)));
        let mut versions = HashSet::new();
        for revision in entry.revisions {
            let version = revision.version();
            assert!(
                versions.insert(version.clone()),
                "{}@{version} twice",
                entry.name
            );
            let written = format!("code:{}@{version}", entry.name);
            let parsed: SourceLanguage = written.parse().expect("parses");
            let SourceLanguage::Grammar(grammar) = parsed else {
                panic!("{written} is not a grammar");
            };
            let found = Protocol::of_grammar(&grammar).expect("catalogued");
            let listed = found
                .revision(grammar.version.as_ref().expect("versioned"))
                .expect("listed version");
            assert_eq!(listed, revision);
            assert_eq!(parsed_back(&grammar), written);
        }
    }
}

fn parsed_back(grammar: &Grammar) -> String {
    SourceLanguage::Grammar(grammar.clone()).to_string()
}

#[test]
fn byte_order_is_stated_only_where_it_can_change_meaning() {
    let rules = Protocol::CATALOG.iter().flat_map(|entry| {
        std::iter::once((
            entry.name.as_str(),
            String::new(),
            entry.encoding,
            entry.byte_order,
        ))
        .chain(entry.revisions.iter().map(move |revision| {
            (
                entry.name.as_str(),
                revision.version().to_string(),
                revision.encoding(),
                revision.byte_order(),
            )
        }))
    });
    for (name, version, encoding, rule) in rules {
        if encoding == WireEncoding::Text {
            assert_eq!(rule, ByteOrderRule::Unordered, "{name}@{version} is text");
        }
        if rule.is_declared() {
            assert_eq!(
                encoding,
                WireEncoding::Binary,
                "{name}@{version} declares an order"
            );
        }
    }
}

#[test]
fn the_catalog_answers_for_current_and_obsolete_protocols() {
    let tcp = protocol("tcp");
    assert_eq!(tcp.layer, ProtocolLayer::Transport);
    assert_eq!(tcp.byte_order.fixed(), Some(ByteOrder::Big));
    assert_eq!(
        protocol("smb").byte_order,
        ByteOrderRule::Fixed(ByteOrder::Little)
    );
    assert!(protocol("pcap").byte_order.is_declared());
    assert!(protocol("dce-rpc").byte_order.is_declared());

    for obsolete in [
        "ipx",
        "ddp",
        "gopher",
        "finger",
        "slip",
        "token-ring",
        "bootp",
    ] {
        assert_eq!(
            protocol(obsolete).status,
            ProtocolStatus::Obsolete,
            "{obsolete}"
        );
    }

    let http = protocol("http");
    assert_eq!(
        http.status_of(Some(&version("0.9"))),
        ProtocolStatus::Obsolete
    );
    assert_eq!(http.encoding_of(Some(&version("1.1"))), WireEncoding::Text);
    assert_eq!(http.encoding_of(Some(&version("2"))), WireEncoding::Binary);
    assert_eq!(
        http.byte_order_of(Some(&version("3"))),
        ByteOrderRule::Fixed(ByteOrder::Big)
    );
    assert_eq!(http.byte_order_of(None), ByteOrderRule::Unordered);
    assert_eq!(
        http.status_of(Some(&version("4"))),
        ProtocolStatus::Current,
        "an unlisted version falls back to the protocol"
    );
    assert_eq!(
        protocol("ssl").status_of(Some(&version("3.0"))),
        ProtocolStatus::Obsolete
    );

    // memcached's two wire protocols are two grammars: a session is one or the other.
    assert_eq!(protocol("memcached").encoding, WireEncoding::Text);
    assert_eq!(
        protocol("memcached-binary").byte_order,
        ByteOrderRule::Fixed(ByteOrder::Big)
    );
    // RESP frames values in text and writes bulk strings as raw bytes.
    assert_eq!(protocol("resp").encoding, WireEncoding::Mixed);

    let lua: GrammarName = "lua".parse().expect("listed");
    assert_eq!(
        lua.protocol(),
        None,
        "a programming language is not a protocol"
    );
}

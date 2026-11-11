//! The names of artificial languages.

use super::LanguageError;
use crate::DialectId;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// The name of an artificial language: a programming, markup, data,
/// configuration, query or notation language.
///
/// The set is closed and registered, so this is a type rather than a string,
/// but it is large and grows by data rather than by enum variant. A name is
/// either a grammar the dialect registry assigned an id to (`rust`, `gguf`),
/// whose name the registry owns, or a row of [`GrammarName::LISTED`], which
/// names a language that has no typed node vocabulary of its own and reaches
/// the spine through the generic `Group`-role path.
///
/// Names are lower case and may use `+`, `#`, `-` and `.` (`c++`, `c#`,
/// `objective-c`); `:` and `@` are never part of a name because the wire form
/// uses them to mark a grammar and its version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GrammarName(&'static str);

impl GrammarName {
    /// The artificial languages this repository can name without a dialect id,
    /// in sorted order. A language with a registry id is named by the registry
    /// instead and must not appear here, so one name never has two sources.
    pub const LISTED: &'static [&'static str] = &[
        "3d-tiles",
        "3mf",
        "abap",
        "abc",
        "abnf",
        "actionscript",
        "afp",
        "agda",
        "ah",
        "amqp",
        "antlr",
        "apl",
        "applescript",
        "ar",
        "arcnet",
        "arp",
        "asciidoc",
        "asciimath",
        "asn.1",
        "assembly",
        "astro",
        "atm",
        "atp",
        "awk",
        "bash",
        "basic",
        "batchfile",
        "befunge",
        "bgp",
        "bibtex",
        "bicep",
        "bittorrent",
        "blender",
        "bootp",
        "brace-format",
        "brainfuck",
        "bsd-loopback",
        "c",
        "c#",
        "c++",
        "c-preprocessor",
        "cellml",
        "chargen",
        "cif",
        "citygml",
        "cityjson",
        "clnp",
        "clojure",
        "cmake",
        "coap",
        "cobol",
        "coff",
        "coffeescript",
        "collada",
        "common-lisp",
        "coq",
        "crystal",
        "css",
        "csv",
        "cuda",
        "cue",
        "cython",
        "czml",
        "d",
        "dart",
        "daytime",
        "dbase",
        "dccp",
        "dce-rpc",
        "ddp",
        "decnet",
        "dhall",
        "dhcp",
        "dhcpv6",
        "diameter",
        "diff",
        "discard",
        "dnp3",
        "dns",
        "dockerfile",
        "dot",
        "dtls",
        "ebnf",
        "echo",
        "eiffel",
        "elf",
        "elixir",
        "elm",
        "emacs-lisp",
        "erlang",
        "esp",
        "ethernet",
        "ewkb",
        "ewkt",
        "f#",
        "fatbin",
        "fbx",
        "fddi",
        "finger",
        "fish",
        "flatgeobuf",
        "fmi",
        "forth",
        "fortran",
        "frame-relay",
        "ftp",
        "gdscript",
        "geojson",
        "geopackage",
        "geoparquet",
        "geotiff",
        "gherkin",
        "gleam",
        "glsl",
        "gltf",
        "gml",
        "gn",
        "gnuplot",
        "go",
        "gopher",
        "gpx",
        "graphql",
        "gre",
        "groovy",
        "grpc",
        "haml",
        "handlebars",
        "haskell",
        "haxe",
        "hcl",
        "hlsl",
        "hpack",
        "html",
        "http",
        "icmp",
        "icmpv6",
        "ident",
        "idris",
        "iges",
        "igmp",
        "ike",
        "imap",
        "imf",
        "ini",
        "ipip",
        "ipv4",
        "ipv6",
        "ipx",
        "irc",
        "isis",
        "j",
        "jinja",
        "jq",
        "json5",
        "jsonnet",
        "jsx",
        "julia",
        "kerberos",
        "kermit",
        "kml",
        "kotlin",
        "l2tp",
        "l2tp-ip",
        "lacp",
        "latex",
        "ldap",
        "lean",
        "less",
        "lex",
        "lilypond",
        "llc",
        "lldp",
        "llmnr",
        "llvm-ir",
        "lmtp",
        "localtalk",
        "logo",
        "lpd",
        "lua",
        "m4",
        "mach-o",
        "makefile",
        "markdown",
        "mathematica",
        "mathml",
        "matlab",
        "mbtiles",
        "mdns",
        "memcached",
        "memcached-binary",
        "mercury",
        "mermaid",
        "meson",
        "mime",
        "mjcf",
        "modbus",
        "modelica",
        "mojo",
        "mpls",
        "mqtt",
        "mvt",
        "mysql",
        "nbp",
        "ncp",
        "netbeui",
        "netbios",
        "nfs",
        "nim",
        "nix",
        "nntp",
        "ntp",
        "obj",
        "objective-c",
        "objective-c++",
        "ocaml",
        "odin",
        "off",
        "onc-rpc",
        "opencl",
        "openmath",
        "openscad",
        "openvpn",
        "osm",
        "osm-pbf",
        "ospf",
        "pascal",
        "pcap",
        "pcapng",
        "pdb",
        "pe",
        "perl",
        "php",
        "pim",
        "plantuml",
        "plpgsql",
        "plsql",
        "ply",
        "pmtiles",
        "pop3",
        "postgresql",
        "postscript",
        "powershell",
        "ppp",
        "pppoe",
        "pptp",
        "printf",
        "proj",
        "prolog",
        "protobuf",
        "pug",
        "puppet",
        "purescript",
        "qml",
        "qotd",
        "qpack",
        "quic",
        "r",
        "racket",
        "radius",
        "raku",
        "rarp",
        "rdp",
        "reason",
        "regex",
        "rego",
        "resp",
        "restructuredtext",
        "rexec",
        "rexx",
        "rfb",
        "rip",
        "ripng",
        "rlogin",
        "rsh",
        "rtcp",
        "rtp",
        "rtsp",
        "ruby",
        "sas",
        "sass",
        "sbml",
        "scala",
        "scheme",
        "scss",
        "sctp",
        "sdformat",
        "sed",
        "shapefile",
        "sip",
        "slip",
        "sll",
        "smalltalk",
        "smb",
        "smiles",
        "smtp",
        "snap",
        "snmp",
        "snoop",
        "sntp",
        "socks",
        "solidity",
        "sparql",
        "spx",
        "sql",
        "sqlite",
        "ssh",
        "ssl",
        "ssp",
        "standard-ml",
        "stata",
        "step",
        "stl",
        "stomp",
        "stp",
        "stun",
        "svelte",
        "svg",
        "swift",
        "syslog",
        "systemverilog",
        "tacacs+",
        "tcl",
        "tcp",
        "telnet",
        "tex",
        "tftp",
        "thrift",
        "tiff",
        "time",
        "tls",
        "token-ring",
        "toml",
        "topojson",
        "tsql",
        "turn",
        "turtle",
        "typst",
        "ucum",
        "udp",
        "udp-lite",
        "unicodemath",
        "urdf",
        "usd",
        "uucp",
        "vala",
        "vbnet",
        "verilog",
        "vhdl",
        "vim-script",
        "vlan",
        "vrml",
        "vrrp",
        "vue",
        "vxlan",
        "wais",
        "wat",
        "webassembly",
        "websocket",
        "wgsl",
        "whois",
        "wireguard",
        "wkb",
        "wkt",
        "wkt-crs",
        "wlan",
        "world-file",
        "x.509",
        "x11",
        "x25",
        "x3d",
        "xcoff",
        "xmodem",
        "xmpp",
        "xquery",
        "xslt",
        "yacc",
        "ymodem",
        "zig",
        "zmodem",
        "zsh",
    ];

    /// A name known at compile time to be registered. Only for the constants
    /// in this crate; every one of them is checked by a test.
    pub(crate) const fn registered(name: &'static str) -> Self {
        Self(name)
    }

    /// The name as written.
    pub const fn as_str(self) -> &'static str {
        self.0
    }

    /// The registry dialect that gives this language a typed node vocabulary,
    /// if it has one. Most languages do not: their trees use core types and
    /// `Group` roles, which need no id.
    pub fn dialect(self) -> Option<DialectId> {
        DialectId::registered().find(|id| id.is_grammar() && id.name() == Some(self.0))
    }

    /// Every name this repository can parse: the registry's grammars, then
    /// the listed languages.
    pub fn all() -> impl Iterator<Item = Self> {
        DialectId::registered()
            .filter(|id| id.is_grammar())
            .filter_map(|id| id.name())
            .chain(Self::LISTED.iter().copied())
            .map(Self)
    }
}

impl FromStr for GrammarName {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Some(name) = DialectId::registered()
            .filter(|id| id.is_grammar())
            .find_map(|id| id.name().filter(|name| *name == value))
        {
            return Ok(Self(name));
        }
        Self::LISTED
            .binary_search(&value)
            .map(|index| Self(Self::LISTED[index]))
            .map_err(|_| LanguageError(format!("{value:?} is not a registered grammar name")))
    }
}

impl TryFrom<String> for GrammarName {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<GrammarName> for String {
    fn from(value: GrammarName) -> Self {
        value.0.to_string()
    }
}

impl fmt::Display for GrammarName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::GrammarName;
    use crate::DialectId;

    #[test]
    fn the_list_is_sorted_unique_and_well_spelled() {
        for pair in GrammarName::LISTED.windows(2) {
            assert!(pair[0] < pair[1], "{} before {}", pair[0], pair[1]);
        }
        for name in GrammarName::LISTED {
            assert!(
                name.chars().all(|c| c.is_ascii_lowercase()
                    || c.is_ascii_digit()
                    || matches!(c, '+' | '#' | '-' | '.')),
                "{name}"
            );
        }
    }

    #[test]
    fn a_name_has_one_source() {
        for id in DialectId::registered() {
            if let Some(name) = id.name() {
                assert!(
                    GrammarName::LISTED.binary_search(&name).is_err(),
                    "{name} is a registry dialect and must not be listed too"
                );
            }
        }
    }

    #[test]
    fn registry_grammars_carry_their_dialect_and_listed_ones_do_not() {
        let rust: GrammarName = "rust".parse().unwrap();
        assert_eq!(rust.dialect(), Some(DialectId::RUST));
        let tokenizer: GrammarName = "tokenizer".parse().unwrap();
        assert_eq!(tokenizer.dialect(), Some(DialectId::TOKENIZER));
        let lua: GrammarName = "lua".parse().unwrap();
        assert_eq!(lua.dialect(), None);
        assert!(
            "core".parse::<GrammarName>().is_err(),
            "core is not a grammar"
        );
        assert!("Lua".parse::<GrammarName>().is_err(), "names are canonical");
        assert!("klingon".parse::<GrammarName>().is_err());
    }

    #[test]
    fn the_geospatial_formats_are_named() {
        // The vector, raster and CRS formats of the geospatial plan, each a grammar of its
        // own, and versions where the format changed on the wire (`geojson@2008`).
        for name in [
            "geojson",
            "topojson",
            "wkt",
            "ewkt",
            "wkb",
            "ewkb",
            "kml",
            "gpx",
            "gml",
            "shapefile",
            "dbase",
            "geopackage",
            "flatgeobuf",
            "geoparquet",
            "mvt",
            "pmtiles",
            "mbtiles",
            "geotiff",
            "world-file",
            "wkt-crs",
            "proj",
            "cityjson",
            "citygml",
            "3d-tiles",
            "czml",
            "osm",
            "osm-pbf",
        ] {
            let parsed: GrammarName = name.parse().expect(name);
            assert_eq!(parsed.as_str(), name);
            assert_eq!(
                parsed.dialect(),
                None,
                "{name} reaches the spine through core types"
            );
        }
        let versioned: crate::SourceLanguage = "code:geojson@2008".parse().unwrap();
        assert_eq!(versioned.to_string(), "code:geojson@2008");
        let crs: crate::SourceLanguage = "code:wkt-crs@2019".parse().unwrap();
        assert_eq!(crs.to_string(), "code:wkt-crs@2019");
    }

    #[test]
    fn the_physical_model_formats_are_named() {
        for name in [
            "3mf", "blender", "cellml", "cif", "collada", "fbx", "fmi", "gltf", "iges", "mjcf",
            "modelica", "obj", "off", "openscad", "pdb", "ply", "sbml", "sdformat", "ssp", "step",
            "stl", "urdf", "usd", "vrml", "x3d",
        ] {
            let parsed: GrammarName = name.parse().expect(name);
            assert_eq!(parsed.as_str(), name);
        }
        let versioned: crate::SourceLanguage = "code:fmi@3.0".parse().unwrap();
        assert_eq!(versioned.to_string(), "code:fmi@3.0");
    }

    #[test]
    fn every_name_parses_back_to_itself() {
        for name in GrammarName::all() {
            assert_eq!(name.as_str().parse::<GrammarName>().unwrap(), name);
        }
    }
}

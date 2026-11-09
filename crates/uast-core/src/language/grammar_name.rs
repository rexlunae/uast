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
        "abap",
        "abc",
        "abnf",
        "actionscript",
        "agda",
        "antlr",
        "apl",
        "applescript",
        "asciidoc",
        "asciimath",
        "assembly",
        "astro",
        "awk",
        "bash",
        "basic",
        "batchfile",
        "befunge",
        "bibtex",
        "bicep",
        "brainfuck",
        "c",
        "c#",
        "c++",
        "citygml",
        "cityjson",
        "clojure",
        "cmake",
        "cobol",
        "coffeescript",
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
        "dbase",
        "dhall",
        "diff",
        "dockerfile",
        "dot",
        "ebnf",
        "eiffel",
        "elixir",
        "elm",
        "emacs-lisp",
        "erlang",
        "ewkb",
        "ewkt",
        "f#",
        "fish",
        "flatgeobuf",
        "forth",
        "fortran",
        "gdscript",
        "geojson",
        "geopackage",
        "geoparquet",
        "geotiff",
        "gherkin",
        "gleam",
        "glsl",
        "gml",
        "gnuplot",
        "go",
        "gpx",
        "graphql",
        "groovy",
        "haml",
        "handlebars",
        "haskell",
        "haxe",
        "hcl",
        "hlsl",
        "html",
        "idris",
        "ini",
        "j",
        "jinja",
        "jq",
        "json5",
        "jsonnet",
        "jsx",
        "julia",
        "kml",
        "kotlin",
        "latex",
        "lean",
        "less",
        "lex",
        "lilypond",
        "llvm-ir",
        "logo",
        "lua",
        "m4",
        "makefile",
        "markdown",
        "mathematica",
        "mathml",
        "matlab",
        "mbtiles",
        "mercury",
        "mermaid",
        "meson",
        "mojo",
        "mvt",
        "mysql",
        "nim",
        "nix",
        "objective-c",
        "objective-c++",
        "ocaml",
        "odin",
        "opencl",
        "openmath",
        "osm",
        "osm-pbf",
        "pascal",
        "perl",
        "php",
        "plantuml",
        "plpgsql",
        "plsql",
        "pmtiles",
        "postgresql",
        "postscript",
        "powershell",
        "proj",
        "prolog",
        "protobuf",
        "pug",
        "puppet",
        "purescript",
        "qml",
        "r",
        "racket",
        "raku",
        "reason",
        "regex",
        "rego",
        "restructuredtext",
        "rexx",
        "ruby",
        "sas",
        "sass",
        "scala",
        "scheme",
        "scss",
        "sed",
        "shapefile",
        "smalltalk",
        "smiles",
        "solidity",
        "sparql",
        "sql",
        "sqlite",
        "standard-ml",
        "stata",
        "svelte",
        "svg",
        "swift",
        "systemverilog",
        "tcl",
        "tex",
        "thrift",
        "toml",
        "topojson",
        "tsql",
        "turtle",
        "typst",
        "ucum",
        "unicodemath",
        "vala",
        "vbnet",
        "verilog",
        "vhdl",
        "vim-script",
        "vue",
        "wat",
        "webassembly",
        "wgsl",
        "wkb",
        "wkt",
        "wkt-crs",
        "world-file",
        "xml",
        "xquery",
        "xslt",
        "yacc",
        "zig",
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
    fn every_name_parses_back_to_itself() {
        for name in GrammarName::all() {
            assert_eq!(name.as_str().parse::<GrammarName>().unwrap(), name);
        }
    }
}

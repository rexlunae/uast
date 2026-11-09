//! Reading AsciiMath into the math dialect.

use serde::{Deserialize, Serialize};
use uast_core::{LimitPosition, MathNode, MathVariant, OperatorClass, Tree, TreeError};

use crate::unicode_math_reader::{function, operator};
use crate::{Lexeme, LexemeKind, LinearNotation, OperatorDictionary, linear_parser};

/// Reads a formula written in AsciiMath (asciimath.org: `sum_(i=1)^n i^3 =
/// ((n(n+1))/2)^2`, `[[a,b],[c,d]]`, `sqrt(x) in RR`) into a `math` layout tree
/// rooted at `code:asciimath`.
///
/// Symbols are matched longest first against AsciiMath's symbol table, so `<=`
/// is `≤` and `sinx` is `sin x`. Brackets around an operand of `/`, `^`, `_` or
/// a prefix construct only group; a bracket of bracketed rows with the same
/// number of commas in each is a matrix; `abs(x)`, `norm(x)`, `floor(x)` and
/// `ceil(x)` are fences. Reading is total.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AsciiMathReader;

impl AsciiMathReader {
    /// The wire form of the language an AsciiMath formula's root names.
    pub const LANGUAGE: &'static str = "code:asciimath";

    /// Reads `source` into a layout tree.
    pub fn parse(source: &str) -> Result<Tree, TreeError> {
        linear_parser::parse(
            source,
            &lex(source),
            Self::LANGUAGE,
            LinearNotation::AsciiMath,
        )
    }
}

fn lex(source: &str) -> Vec<Lexeme> {
    let mut lexemes = Vec::new();
    let mut position = 0;
    while let Some(character) = source[position..].chars().next() {
        let start = position;
        let rest = &source[start..];
        let (length, kind) = if character.is_whitespace() {
            let length = rest.len() - rest.trim_start().len();
            (length, LexemeKind::Space)
        } else if character.is_ascii_digit()
            || (character == '.' && rest[1..].starts_with(|c: char| c.is_ascii_digit()))
        {
            let whole = rest.bytes().take_while(u8::is_ascii_digit).count();
            let fraction = rest[whole..]
                .strip_prefix('.')
                .map(|tail| tail.bytes().take_while(u8::is_ascii_digit).count())
                .filter(|&digits| digits > 0)
                .map_or(0, |digits| digits + 1);
            let length = whole + fraction;
            (length, leaf(MathNode::Number, &rest[..length], None))
        } else if character == '"' {
            let length = rest[1..].find('"').map_or(rest.len(), |close| close + 2);
            let inner = rest[1..length].trim_end_matches('"');
            (length, leaf(MathNode::Text, inner, None))
        } else if let Some((name, kind)) = longest_symbol(rest) {
            if matches!(name, "text" | "mbox") && rest[name.len()..].starts_with('(') {
                let tail = &rest[name.len()..];
                let close = tail.find(')').map_or(tail.len(), |close| close + 1);
                let inner = tail[1..close].trim_end_matches(')');
                (name.len() + close, leaf(MathNode::Text, inner, None))
            } else {
                (name.len(), kind)
            }
        } else if character.is_ascii_alphabetic() {
            (1, leaf(MathNode::Identifier, &rest[..1], None))
        } else if let Some((base, variant)) = MathVariant::fold(character) {
            let kind = if base.is_ascii_digit() {
                MathNode::Number
            } else {
                MathNode::Identifier
            };
            (
                character.len_utf8(),
                leaf(kind, &base.to_string(), Some(variant)),
            )
        } else {
            let kind = match character {
                '^' => LexemeKind::Sup,
                '_' => LexemeKind::Sub,
                '/' => LexemeKind::Over,
                '\'' => LexemeKind::Prime {
                    value: "′".into()
                },
                _ => operator(character),
            };
            (character.len_utf8(), kind)
        };
        position += length.max(1);
        lexemes.push(Lexeme::new(start, position, kind));
    }
    lexemes
}

fn leaf(kind: MathNode, value: &str, variant: Option<MathVariant>) -> LexemeKind {
    LexemeKind::Leaf {
        kind,
        value: value.to_string(),
        variant,
    }
}

/// The longest AsciiMath symbol `rest` starts with, and its lexeme.
fn longest_symbol(rest: &str) -> Option<(&'static str, LexemeKind)> {
    NAMES
        .iter()
        .filter(|name| rest.starts_with(**name))
        .max_by_key(|name| name.len())
        .and_then(|name| symbol(name).map(|kind| (*name, kind)))
}

/// Every multi-character or renamed symbol AsciiMath defines.
const NAMES: &[&str] = &[
    "+",
    "-",
    "*",
    "**",
    "***",
    "//",
    "\\\\",
    "setminus",
    "xx",
    "|><",
    "><|",
    "|><|",
    "-:",
    "divide",
    "@",
    "o+",
    "ox",
    "o.",
    "sum",
    "prod",
    "^^",
    "^^^",
    "vv",
    "vvv",
    "nn",
    "nnn",
    "uu",
    "uuu",
    "int",
    "oint",
    "del",
    "grad",
    "+-",
    "-+",
    "O/",
    "oo",
    "aleph",
    ":.",
    ":'",
    "/_",
    "/_\\",
    "cdots",
    "vdots",
    "ddots",
    "ldots",
    "...",
    "diamond",
    "square",
    "|__",
    "__|",
    "|~",
    "~|",
    "CC",
    "NN",
    "QQ",
    "RR",
    "ZZ",
    "=",
    "!=",
    "<",
    ">",
    "<=",
    "lt",
    ">=",
    "gt",
    "mlt",
    "mgt",
    "-<",
    "-<=",
    ">-",
    ">-=",
    "in",
    "!in",
    "sub",
    "sup",
    "sube",
    "supe",
    "-=",
    "~=",
    "~~",
    "~",
    "prop",
    "and",
    "or",
    "not",
    "=>",
    "implies",
    "if",
    "iff",
    "<=>",
    "AA",
    "EE",
    "_|_",
    "TT",
    "|--",
    "|==",
    "uarr",
    "darr",
    "rarr",
    "->",
    ">->",
    "->>",
    ">->>",
    "|->",
    "larr",
    "harr",
    "rArr",
    "lArr",
    "hArr",
    "(:",
    ":)",
    "<<",
    ">>",
    "{:",
    ":}",
    "|",
    "||",
    "alpha",
    "beta",
    "chi",
    "delta",
    "Delta",
    "epsilon",
    "epsi",
    "varepsilon",
    "eta",
    "gamma",
    "Gamma",
    "iota",
    "kappa",
    "lambda",
    "Lambda",
    "lamda",
    "Lamda",
    "mu",
    "nu",
    "omega",
    "Omega",
    "phi",
    "varphi",
    "Phi",
    "pi",
    "Pi",
    "psi",
    "Psi",
    "rho",
    "sigma",
    "Sigma",
    "tau",
    "theta",
    "vartheta",
    "Theta",
    "upsilon",
    "xi",
    "Xi",
    "zeta",
    "sin",
    "cos",
    "tan",
    "sec",
    "csc",
    "cot",
    "arcsin",
    "arccos",
    "arctan",
    "sinh",
    "cosh",
    "tanh",
    "sech",
    "csch",
    "coth",
    "exp",
    "log",
    "ln",
    "det",
    "dim",
    "mod",
    "gcd",
    "lcm",
    "lub",
    "glb",
    "min",
    "max",
    "lim",
    "Lim",
    "abs",
    "norm",
    "floor",
    "ceil",
    "sqrt",
    "root",
    "frac",
    "stackrel",
    "overset",
    "underset",
    "hat",
    "bar",
    "ul",
    "underline",
    "vec",
    "dot",
    "ddot",
    "tilde",
    "overline",
    "overarc",
    "overparen",
    "obrace",
    "overbrace",
    "ubrace",
    "underbrace",
    "bb",
    "mathbf",
    "bbb",
    "mathbb",
    "cc",
    "mathcal",
    "tt",
    "mathtt",
    "fr",
    "mathfrak",
    "sf",
    "mathsf",
    "rm",
    "mathrm",
    "text",
    "mbox",
    "quad",
    "qquad",
    "\\ ",
];

/// The lexeme an AsciiMath symbol name is.
fn symbol(name: &str) -> Option<LexemeKind> {
    let op = |value: &str| {
        let class = value
            .chars()
            .next()
            .and_then(OperatorDictionary::class_of)
            .unwrap_or(OperatorClass::Ordinary);
        LexemeKind::Operator {
            value: value.into(),
            class,
        }
    };
    let identifier = |value: &str| leaf(MathNode::Identifier, value, None);
    let open = |value: &str, visible| LexemeKind::Open {
        value: value.into(),
        visible,
    };
    let close = |value: &str, visible| LexemeKind::Close {
        value: value.into(),
        visible,
    };
    let accent = |value: &str, position, limits| LexemeKind::Accent {
        value: value.into(),
        position,
        limits,
    };
    let style = |variant| LexemeKind::Style { variant };
    let fences = |open: &str, close: &str| LexemeKind::FenceFunction {
        open: open.into(),
        close: close.into(),
    };
    Some(match name {
        "+" => op("+"),
        "-" => op("−"),
        "*" => op("⋅"),
        "**" => op("∗"),
        "***" => op("⋆"),
        "//" => op("/"),
        "\\\\" | "setminus" => op("∖"),
        "xx" => op("×"),
        "|><" => op("⋉"),
        "><|" => op("⋊"),
        "|><|" => op("⋈"),
        "-:" | "divide" => op("÷"),
        "@" => op("∘"),
        "o+" => op("⊕"),
        "ox" => op("⊗"),
        "o." => op("⊙"),
        "sum" => op("∑"),
        "prod" => op("∏"),
        "^^" => op("∧"),
        "^^^" => op("⋀"),
        "vv" => op("∨"),
        "vvv" => op("⋁"),
        "nn" => op("∩"),
        "nnn" => op("⋂"),
        "uu" => op("∪"),
        "uuu" => op("⋃"),
        "int" => op("∫"),
        "oint" => op("∮"),
        "del" => identifier("∂"),
        "grad" => op("∇"),
        "+-" => op("±"),
        "-+" => op("∓"),
        "O/" => identifier("∅"),
        "oo" => identifier("∞"),
        "aleph" => identifier("ℵ"),
        ":." => op("∴"),
        ":'" => op("∵"),
        "/_" => op("∠"),
        "/_\\" => op("△"),
        "cdots" => op("⋯"),
        "vdots" => op("⋮"),
        "ddots" => op("⋱"),
        "ldots" | "..." => op("…"),
        "diamond" => op("⋄"),
        "square" => op("□"),
        "|__" => open("⌊", true),
        "__|" => close("⌋", true),
        "|~" => open("⌈", true),
        "~|" => close("⌉", true),
        "CC" | "NN" | "QQ" | "RR" | "ZZ" => leaf(
            MathNode::Identifier,
            &name[..1],
            Some(MathVariant::DoubleStruck),
        ),
        "=" => op("="),
        "!=" => op("≠"),
        "<" | "lt" => op("<"),
        ">" | "gt" => op(">"),
        "<=" => op("≤"),
        ">=" => op("≥"),
        "mlt" => op("≪"),
        "mgt" => op("≫"),
        "-<" => op("≺"),
        "-<=" => op("⪯"),
        ">-" => op("≻"),
        ">-=" => op("⪰"),
        "in" => op("∈"),
        "!in" => op("∉"),
        "sub" => op("⊂"),
        "sup" => op("⊃"),
        "sube" => op("⊆"),
        "supe" => op("⊇"),
        "-=" => op("≡"),
        "~=" => op("≅"),
        "~~" => op("≈"),
        "~" => op("∼"),
        "prop" => op("∝"),
        "and" => op("∧"),
        "or" => op("∨"),
        "not" => op("¬"),
        "=>" | "implies" => op("⇒"),
        "if" => leaf(MathNode::Text, "if", None),
        "iff" | "<=>" => op("⇔"),
        "AA" => op("∀"),
        "EE" => op("∃"),
        "_|_" => op("⊥"),
        "TT" => op("⊤"),
        "|--" => op("⊢"),
        "|==" => op("⊨"),
        "uarr" => op("↑"),
        "darr" => op("↓"),
        "rarr" | "->" => op("→"),
        ">->" => op("↣"),
        "->>" => op("↠"),
        ">->>" => op("⤖"),
        "|->" => op("↦"),
        "larr" => op("←"),
        "harr" => op("↔"),
        "rArr" => op("⇒"),
        "lArr" => op("⇐"),
        "hArr" => op("⇔"),
        "(:" | "<<" => open("⟨", true),
        ":)" | ">>" => close("⟩", true),
        "{:" => open("", false),
        ":}" => close("", false),
        "|" => LexemeKind::Fence { value: "|".into() },
        "||" => LexemeKind::Fence {
            value: "‖".into()
        },
        "alpha" => identifier("α"),
        "beta" => identifier("β"),
        "chi" => identifier("χ"),
        "delta" => identifier("δ"),
        "Delta" => identifier("Δ"),
        "epsilon" | "epsi" => identifier("ε"),
        "varepsilon" => identifier("ɛ"),
        "eta" => identifier("η"),
        "gamma" => identifier("γ"),
        "Gamma" => identifier("Γ"),
        "iota" => identifier("ι"),
        "kappa" => identifier("κ"),
        "lambda" | "lamda" => identifier("λ"),
        "Lambda" | "Lamda" => identifier("Λ"),
        "mu" => identifier("μ"),
        "nu" => identifier("ν"),
        "omega" => identifier("ω"),
        "Omega" => identifier("Ω"),
        "phi" => identifier("ϕ"),
        "varphi" => identifier("φ"),
        "Phi" => identifier("Φ"),
        "pi" => identifier("π"),
        "Pi" => identifier("Π"),
        "psi" => identifier("ψ"),
        "Psi" => identifier("Ψ"),
        "rho" => identifier("ρ"),
        "sigma" => identifier("σ"),
        "Sigma" => identifier("Σ"),
        "tau" => identifier("τ"),
        "theta" => identifier("θ"),
        "vartheta" => identifier("ϑ"),
        "Theta" => identifier("Θ"),
        "upsilon" => identifier("υ"),
        "xi" => identifier("ξ"),
        "Xi" => identifier("Ξ"),
        "zeta" => identifier("ζ"),
        "Lim" => LexemeKind::Function {
            name: "lim".into(),
            limits: true,
        },
        "lub" | "glb" => LexemeKind::Function {
            name: name.into(),
            limits: false,
        },
        "mod" => LexemeKind::Operator {
            value: "mod".into(),
            class: OperatorClass::Binary,
        },
        "abs" => fences("|", "|"),
        "norm" => fences("‖", "‖"),
        "floor" => fences("⌊", "⌋"),
        "ceil" => fences("⌈", "⌉"),
        "sqrt" => LexemeKind::Root { index: None },
        "root" => LexemeKind::IndexedRoot,
        "frac" => LexemeKind::Fraction,
        "stackrel" | "overset" => LexemeKind::Stack {
            position: LimitPosition::Over,
        },
        "underset" => LexemeKind::Stack {
            position: LimitPosition::Under,
        },
        "hat" => accent("^", LimitPosition::Over, false),
        "bar" | "overline" => accent("¯", LimitPosition::Over, false),
        "ul" | "underline" => accent("_", LimitPosition::Under, false),
        "vec" => accent("→", LimitPosition::Over, false),
        "dot" => accent("˙", LimitPosition::Over, false),
        "ddot" => accent("¨", LimitPosition::Over, false),
        "tilde" => accent("˜", LimitPosition::Over, false),
        "overarc" | "overparen" => accent("⏜", LimitPosition::Over, false),
        "obrace" | "overbrace" => accent("⏞", LimitPosition::Over, true),
        "ubrace" | "underbrace" => accent("⏟", LimitPosition::Under, true),
        "bb" | "mathbf" => style(MathVariant::Bold),
        "bbb" | "mathbb" => style(MathVariant::DoubleStruck),
        "cc" | "mathcal" => style(MathVariant::Script),
        "tt" | "mathtt" => style(MathVariant::Monospace),
        "fr" | "mathfrak" => style(MathVariant::Fraktur),
        "sf" | "mathsf" => style(MathVariant::SansSerif),
        "rm" | "mathrm" => style(MathVariant::Normal),
        "text" | "mbox" => leaf(MathNode::Text, "", None),
        "quad" => LexemeKind::Spacing { width: 18 },
        "qquad" => LexemeKind::Spacing { width: 36 },
        "\\ " => LexemeKind::Spacing { width: 6 },
        _ => return function(name),
    })
}

#[cfg(test)]
mod tests {
    use super::{NAMES, symbol};

    #[test]
    fn every_name_is_a_symbol() {
        for name in NAMES {
            assert!(symbol(name).is_some(), "{name}");
        }
    }
}

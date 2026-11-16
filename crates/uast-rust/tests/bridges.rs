//! The bridges a Rust file declares, read into the semantic layer's
//! model. `bridges/shapes.rs` is a bridge of this test's own with every
//! kind of thing a `#[cxx::bridge]` module declares; what is expected of
//! it follows cxx's rules for names, namespaces, receivers and types.

use uast_rust::bridges;
use uast_semantic::bridge::{
    Bridge, BridgeFunction, BridgeInclude, BridgeItem, BridgeSide, BridgeType,
};

const SHAPES: &str = include_str!("bridges/shapes.rs");

/// A type as one short word per layer.
fn spelled(value: &BridgeType) -> String {
    let mutability = |mutable: &bool| if *mutable { "mut " } else { "" };
    match value {
        BridgeType::Boolean => "bool".into(),
        BridgeType::Integer { bits, signed } => {
            format!("{}{bits}", if *signed { "i" } else { "u" })
        }
        BridgeType::Size { signed } => if *signed { "isize" } else { "usize" }.into(),
        BridgeType::Float { bits } => format!("f{bits}"),
        BridgeType::CChar => "char".into(),
        BridgeType::Text { owned: true } => "text".into(),
        BridgeType::Text { owned: false } => "&text".into(),
        BridgeType::ForeignText => "foreign-text".into(),
        BridgeType::Named(name) => name.clone(),
        BridgeType::Reference {
            to,
            mutable,
            pinned,
        } => format!(
            "{}&{}{}",
            if *pinned { "pin " } else { "" },
            mutability(mutable),
            spelled(to)
        ),
        BridgeType::Pointer { to, mutable } => format!("*{}{}", mutability(mutable), spelled(to)),
        BridgeType::Slice { of, mutable } => format!("&{}[{}]", mutability(mutable), spelled(of)),
        BridgeType::Owned(of) => format!("owned<{}>", spelled(of)),
        BridgeType::ForeignOwned(of) => format!("foreign-owned<{}>", spelled(of)),
        BridgeType::Shared(of) => format!("shared<{}>", spelled(of)),
        BridgeType::Weak(of) => format!("weak<{}>", spelled(of)),
        BridgeType::List(of) => format!("list<{}>", spelled(of)),
        BridgeType::ForeignList(of) => format!("foreign-list<{}>", spelled(of)),
        BridgeType::Array { of, length } => format!("[{}; {length}]", spelled(of)),
        BridgeType::Function {
            parameters,
            returns,
            ..
        } => format!(
            "fn({}){}",
            parameters
                .iter()
                .map(spelled)
                .collect::<Vec<_>>()
                .join(", "),
            returns
                .as_ref()
                .map(|returned| format!(" -> {}", spelled(returned)))
                .unwrap_or_default()
        ),
    }
}

/// A function on one line: who defines it, its names, what it takes and
/// gives.
fn signature(function: &BridgeFunction) -> String {
    let mut line = format!(
        "{:?} {} = {}(",
        function.defined_by,
        function.name.declaring,
        function.name.foreign_path()
    );
    let mut taken = Vec::new();
    if let Some(receiver) = &function.receiver {
        taken.push(format!(
            "self: {}&{}{}",
            if receiver.pinned { "pin " } else { "" },
            if receiver.mutable { "mut " } else { "" },
            receiver.type_name
        ));
    }
    for parameter in &function.parameters {
        taken.push(format!(
            "{}: {}",
            parameter.name,
            spelled(&parameter.value_type)
        ));
    }
    line.push_str(&taken.join(", "));
    line.push(')');
    if let Some(returned) = &function.returns {
        line.push_str(&format!(" -> {}", spelled(returned)));
    }
    for (said, word) in [
        (function.fallible, "fallible"),
        (function.is_unsafe, "unsafe"),
    ] {
        if said {
            line.push_str(&format!(" {word}"));
        }
    }
    if let Some(of_type) = &function.of_type {
        line.push_str(&format!(" of {of_type}"));
    }
    if let Some(condition) = &function.condition {
        line.push_str(&format!(" if {condition}"));
    }
    line
}

fn signatures(bridge: &Bridge, side: BridgeSide) -> Vec<String> {
    bridge.functions_of(side).map(signature).collect()
}

fn shapes() -> Vec<Bridge> {
    bridges(SHAPES).expect("the bridges read")
}

#[test]
fn a_file_s_bridges_are_its_bridge_modules_and_no_others() {
    let found = shapes();
    let named: Vec<(&str, String, String)> = found
        .iter()
        .map(|bridge| {
            (
                bridge.name.as_str(),
                bridge.scope.join("::"),
                bridge.namespace.join("::"),
            )
        })
        .collect();
    assert_eq!(
        named,
        [
            ("ffi", String::new(), "shapes::glue".to_string()),
            ("plain", String::new(), String::new()),
            (
                "ffi",
                "inner::deeper".to_string(),
                "nested::glue".to_string()
            ),
        ]
    );
    assert_eq!(found[0].condition, None);
    assert_eq!(found[2].condition.as_deref(), Some("unix"));
    let text = &SHAPES[found[1].span.start as usize..found[1].span.end as usize];
    assert!(
        text.starts_with("mod plain {") && text.ends_with('}'),
        "{text}"
    );
}

#[test]
fn what_the_declaring_side_defines() {
    assert_eq!(
        signatures(&shapes()[0], BridgeSide::Declaring),
        [
            "Declaring new_parser = shapes::glue::new_parser(depth: usize) -> owned<Parser>",
            "Declaring parse = shapes::glue::parse(self: &mut Parser, text: &text, \
             out: pin &mut Canvas) -> bool fallible",
            "Declaring depth = shapes::glue::depth(self: &Parser) -> usize",
            "Declaring parse_all = shapes::ParseAll(inputs: &[u8], names: list<text>, \
             kind: Kind) -> list<Point>",
            "Declaring raw = shapes::glue::raw(bytes: *u8, len: usize, on_done: fn(bool)) \
             -> i32 unsafe if feature = \"extras\"",
        ]
    );
    assert_eq!(
        signatures(&shapes()[1], BridgeSide::Declaring),
        ["Declaring hello = hello() -> text"]
    );
}

#[test]
fn what_the_foreign_side_defines() {
    assert_eq!(
        signatures(&shapes()[0], BridgeSide::Foreign),
        [
            "Foreign make_canvas = shapes::draw::make_canvas(width: u32, height: u32) \
             -> foreign-owned<Canvas>",
            "Foreign draw_point = shapes::draw::DrawPoint(self: pin &mut Canvas, \
             point: &Point, color: &Color)",
            "Foreign name = shapes::draw::name(self: &Canvas) -> &foreign-text",
            "Foreign points = shapes::draw::points(self: &Canvas) -> &foreign-list<Point>",
            "Foreign share = shapes::draw::share(canvas: shared<Canvas>, weak: weak<Canvas>, \
             grid: [u16; 4]) -> *mut Canvas",
            "Foreign sizes = shapes::draw::sizes(c: char, a: i8, b: i16, d: i64, e: u64, \
             f: isize, g: f32, h: &mut [i32])",
            "Foreign blank = shapes::draw::blank(arg0: u32, arg1: bool) fallible of Canvas",
        ]
    );
    // The block's condition is every item's, under the bridge's own.
    assert_eq!(
        signatures(&shapes()[2], BridgeSide::Foreign),
        [
            "Foreign poke = nested::glue::poke(self: &Probe, at: *char) unsafe \
          if all(unix, feature = \"poke\")"
        ]
    );
}

#[test]
fn the_files_a_bridge_names() {
    let include = |file: &str, system| BridgeInclude {
        file: file.to_string(),
        system,
        condition: None,
    };
    assert_eq!(
        shapes()[0].includes,
        [include("shapes/canvas.h", false), include("memory", true)]
    );
    assert!(shapes()[1].includes.is_empty());
}

#[test]
fn the_types_both_sides_know() {
    let found = shapes();
    let mut lines = Vec::new();
    for item in &found[0].items {
        match item {
            BridgeItem::Record(record) => lines.push(format!(
                "record {} = {} {{{}}} {:?}",
                record.name.declaring,
                record.name.foreign_path(),
                record
                    .fields
                    .iter()
                    .map(|field| format!(
                        "{} = {}: {}",
                        field.name,
                        field.foreign,
                        spelled(&field.value_type)
                    ))
                    .collect::<Vec<_>>()
                    .join(", "),
                record.derives
            )),
            BridgeItem::Enumeration(enumeration) => lines.push(format!(
                "enumeration {} = {}: {} {{{}}}",
                enumeration.name.declaring,
                enumeration.name.foreign_path(),
                spelled(&enumeration.repr),
                enumeration
                    .variants
                    .iter()
                    .map(|variant| format!(
                        "{} = {} = {}",
                        variant.name, variant.foreign, variant.value
                    ))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
            BridgeItem::Opaque(opaque) => lines.push(format!(
                "opaque {:?} {} = {}{}",
                opaque.defined_by,
                opaque.name.declaring,
                opaque.name.foreign_path(),
                opaque
                    .alias_of
                    .as_ref()
                    .map(|path| format!(" alias of {}", path.join("::")))
                    .unwrap_or_default()
            )),
            BridgeItem::Function(_) => {}
        }
    }
    assert_eq!(
        lines,
        [
            "record Point = shapes::glue::Point {x = x: f64, y = y: f64, \
             label = labelText: text} [Clone, Debug, PartialEq]",
            "enumeration Kind = shapes::Kind: u8 {Round = Round = 0, Square = Square = 4, \
             Triangle = ThreeSided = 5}",
            "opaque Declaring Parser = shapes::glue::Parser",
            "opaque Foreign Canvas = shapes::draw::Canvas",
            "opaque Foreign Color = shapes::draw::SkColor alias of crate::colors::SkColor",
        ]
    );
    // An enumeration that names no integer is held as the narrowest
    // that holds its variants, or as the one a value is written with.
    let held: Vec<(String, Vec<i128>)> = found[2]
        .items
        .iter()
        .filter_map(|item| match item {
            BridgeItem::Enumeration(enumeration) => Some((
                spelled(&enumeration.repr),
                enumeration.variants.iter().map(|v| v.value).collect(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        held,
        [
            ("i16".to_string(), vec![-1, 0, 0x7fff]),
            ("u64".to_string(), vec![70_000]),
        ]
    );
}

/// The error reading `bridge` (the inside of a bridge module) gives.
fn refused(inside: &str) -> String {
    let source = format!("#[cxx::bridge]\nmod ffi {{\n{inside}\n}}\n");
    bridges(&source)
        .expect_err("the bridge is refused")
        .to_string()
}

#[test]
fn what_a_bridge_cannot_say_is_an_error_at_its_place() {
    assert_eq!(
        refused("    extern \"Rust\" {\n        fn f(x: Option<u8>);\n    }"),
        "4:17: `Option<u8>` is not a type that crosses a bridge"
    );
    assert_eq!(
        refused("    extern \"Rust\" {\n        fn f(x: std::string::String);\n    }"),
        "4:17: `std::string::String` is not a type that crosses a bridge"
    );
    assert_eq!(
        refused(
            "    extern \"Rust\" {\n        type A;\n        type B;\n        fn f(&self);\n    }"
        ),
        "6:14: `self` without a type needs a block that declares exactly one type"
    );
    assert_eq!(
        refused("    extern \"C\" {\n        fn abs(x: i32) -> i32;\n    }"),
        "3:5: a bridge's block is `extern \"Rust\"` or `extern \"C++\"`"
    );
    assert_eq!(
        refused("    const LIMIT: usize = 4;"),
        "3:5: a bridge does not declare a const_item"
    );
    assert_eq!(
        refused("    #[repr(f32)]\n    enum E {\n        A,\n    }"),
        "4:5: an enumeration is held as an integer, not as `f32`"
    );
    assert_eq!(
        bridges("#[cxx::bridge(crate = other)]\nmod ffi {}\n")
            .expect_err("the bridge is refused")
            .to_string(),
        "1:1: a bridge takes `namespace = …` only"
    );
}

#[test]
fn bridge_configuration_and_rust_identifiers_are_preserved() {
    use uast_semantic::bridge::{BridgeDerive, BridgeItem};

    let source = r##"
#[cfg(unix)]
mod r#gen {
    #[cxx::bridge(namespace = r#"one::two"#,)]
    mod ffi {
        #[derive(Clone, Debug, PartialEq, Eq)]
        #[repr(C, align(16))]
        struct r#Record {
            #[cfg(feature = "extra")]
            r#type: u64,
        }
        enum Choice {
            #[cfg(feature = "a")]
            A = 0,
            #[cfg(feature = "b")]
            B = 1,
            C = 2,
        }
        extern "Rust" {
            type Canvas;
            fn pinned(self: Pin<&mut Self>);
            fn callback(f: unsafe fn(*mut u8));
            #[cfg(windows)]
            include!(r#"headers\\draw.h"#);
        }
    }
}
"##;
    let bridges = bridges(source).unwrap();
    let bridge = &bridges[0];
    assert_eq!(bridge.scope, ["gen"]);
    assert_eq!(bridge.namespace, ["one", "two"]);
    assert_eq!(bridge.condition.as_deref(), Some("unix"));

    let record = bridge
        .items
        .iter()
        .find_map(|item| match item {
            BridgeItem::Record(record) => Some(record),
            _ => None,
        })
        .unwrap();
    assert_eq!(record.name.declaring, "Record");
    assert_eq!(record.name.foreign_path(), "one::two::Record");
    assert_eq!(record.alignment, Some(16));
    assert_eq!(
        record.derives,
        [
            BridgeDerive::Clone,
            BridgeDerive::Debug,
            BridgeDerive::PartialEq,
            BridgeDerive::Eq
        ]
    );
    assert_eq!(record.fields[0].name, "type");
    assert_eq!(
        record.fields[0].condition.as_deref(),
        Some("all(unix, feature = \"extra\")")
    );

    let enumeration = bridge
        .items
        .iter()
        .find_map(|item| match item {
            BridgeItem::Enumeration(enumeration) => Some(enumeration),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        enumeration.variants[0].condition.as_deref(),
        Some("all(unix, feature = \"a\")")
    );
    assert_eq!(enumeration.variants[2].value, 2);

    let functions: Vec<_> = bridge.functions_of(BridgeSide::Declaring).collect();
    assert_eq!(functions[0].receiver.as_ref().unwrap().type_name, "Canvas");
    let BridgeType::Function { is_unsafe, .. } = &functions[1].parameters[0].value_type else {
        panic!("callback type")
    };
    assert!(*is_unsafe);
    assert_eq!(bridge.includes[0].file, "headers\\\\draw.h");
    assert_eq!(
        bridge.includes[0].condition.as_deref(),
        Some("all(unix, windows)")
    );
}

#[test]
fn implicit_enum_values_after_cfg_variants_are_rejected() {
    assert!(
        refused("enum E {\n        A,\n        #[cfg(unix)]\n        B,\n        C,\n    }")
            .contains("a variant after a cfg-gated variant must write its value explicitly")
    );
}

#[test]
fn unsupported_bridge_derives_are_rejected() {
    assert!(
        refused("#[derive(Serialize)]\n    struct S { value: u8 }")
            .contains("CXX supports Clone, Debug, PartialEq, and Eq derives")
    );
}

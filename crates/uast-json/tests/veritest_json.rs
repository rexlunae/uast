use uast_core::{Tree, Uast};
use uast_json::JsonParser;
use veritest::{Arbitrary, property};

#[derive(Clone, Debug, Arbitrary)]
enum JsonVal {
    Null,
    Bool(bool),
    Int(i32),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

fn push_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn render_json(val: &JsonVal, out: &mut String) {
    match val {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonVal::Int(n) => out.push_str(&n.to_string()),
        JsonVal::Str(s) => push_escaped_str(out, s),
        JsonVal::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                render_json(item, out);
            }
            out.push(']');
        }
        JsonVal::Obj(entries) => {
            out.push('{');
            for (i, (key, value)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                push_escaped_str(out, key);
                out.push(':');
                render_json(value, out);
            }
            out.push('}');
        }
    }
}

fn assert_valid_spans(source: &str, tree: &Tree) {
    let len = source.len() as u64;
    for id in tree.pre_order_ids() {
        let span = tree.node(id).span;
        assert!(span.start <= span.end);
        assert!(span.end <= len);
        assert!(source.is_char_boundary(span.start as usize));
        assert!(source.is_char_boundary(span.end as usize));
    }
}

#[property(cases = 256, seed = 0x0a57_0001)]
fn generated_json_parses_with_valid_spans(val: JsonVal) {
    let mut src = String::new();
    render_json(&val, &mut src);

    let parsed = JsonParser::parse(&src).expect("rendered JSON must parse");
    let Uast::Tree(tree) = parsed else {
        panic!("expected a spine tree");
    };
    let root_span = tree.node(tree.root()).span;
    assert_eq!(root_span.start, 0);
    assert_eq!(root_span.end, src.len() as u64);
    assert_valid_spans(&src, &tree);
}

#[property(cases = 256, seed = 0x0a57_0002)]
fn arbitrary_input_never_panics_json_parser(input: String) {
    if let Ok(Uast::Tree(tree)) = JsonParser::parse(&input) {
        assert_valid_spans(&input, &tree);
    }
}

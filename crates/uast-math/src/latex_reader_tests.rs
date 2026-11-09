//! Tests of the LaTeX reader.

use uast_core::{AttributeValue, LanguageBearing, NodeType, SourceLanguage, Tree};

use crate::LatexReader;
use crate::layout_outline::{leaves, outline};

fn read(source: &str) -> Tree {
    let tree = LatexReader::parse(source).expect("a well-formed tree");
    // Lossless: the leaves, in order, are the source.
    let mut rebuilt = String::new();
    for id in leaves(&tree) {
        let span = tree.node(id).span;
        rebuilt.push_str(&source[span.start as usize..span.end as usize]);
    }
    assert_eq!(rebuilt, source, "leaves of {source:?}");
    tree
}

/// The outline of the formula's content: its one structural child, or a
/// `Row` of several.
fn shape(source: &str) -> String {
    let tree = read(source);
    let formula = tree.body().expect("formula");
    let children: Vec<_> = tree
        .node(formula)
        .children
        .iter()
        .copied()
        .filter(|&id| tree.node(id).node_type != NodeType::TOKEN)
        .collect();
    match children.as_slice() {
        [one] => outline(&tree, *one),
        many => {
            let inner: Vec<_> = many.iter().map(|&id| outline(&tree, id)).collect();
            format!("[{}]", inner.join(" "))
        }
    }
}

#[test]
fn the_root_names_latex_and_the_body_is_a_formula() {
    let tree = read("x");
    let root = tree.node(tree.root());
    assert_eq!(
        root.attribute("language"),
        Some(&AttributeValue::Text("code:latex".into()))
    );
    assert!(matches!(
        tree.source_language().expect("language"),
        Some(SourceLanguage::Grammar(_))
    ));
    let formula = tree.node(tree.body().expect("body"));
    assert_eq!(
        formula.attribute("display"),
        Some(&AttributeValue::Text("inline".into()))
    );
}

#[test]
fn delimiters_decide_display() {
    for (source, display) in [
        ("$x$", "inline"),
        ("\\(x\\)", "inline"),
        ("$$x$$", "block"),
        ("\\[ x \\]", "block"),
        ("  $x+1$ ", "inline"),
    ] {
        let tree = read(source);
        let formula = tree.node(tree.body().expect("body"));
        assert_eq!(
            formula.attribute("display"),
            Some(&AttributeValue::Text(display.into())),
            "{source}"
        );
    }
    assert_eq!(shape("$$x$$"), "(Identifier x)");
}

#[test]
fn rows_of_identifiers_numbers_and_operators() {
    assert_eq!(
        shape("x^2 + 3.5y - 1 = 0"),
        "[(Script:sup (Identifier x) (Number 2)) (Operator +) (Number 3.5) (Identifier y) \
         (Operator -) (Number 1) (Operator =) (Number 0)]"
    );
    assert_eq!(
        shape("-x"),
        "[(Operator -:prefix) (Identifier x)]",
        "a minus with no operand before it is a prefix"
    );
    assert_eq!(
        shape("a = -b"),
        "[(Identifier a) (Operator =) (Operator -:prefix) (Identifier b)]"
    );
}

#[test]
fn scripts_in_either_order_and_primes() {
    assert_eq!(
        shape("x_i^2"),
        "(Script:subsup (Identifier x) (Identifier i) (Number 2))"
    );
    assert_eq!(
        shape("x^2_i"),
        "(Script:supsub (Identifier x) (Number 2) (Identifier i))"
    );
    assert_eq!(
        shape("x^{10}"),
        "(Script:sup (Identifier x) (Row (Number 10)))"
    );
    assert_eq!(
        shape("x^10"),
        "[(Script:sup (Identifier x) (Number 1)) (Number 0)]",
        "an unbraced script is one character"
    );
    assert_eq!(shape("f''"), "(Script:sup (Identifier f) (Operator ″))");
    assert_eq!(
        shape("f'^2"),
        "(Script:sup (Identifier f) (Row (Operator ′) (Number 2)))"
    );
}

#[test]
fn fractions_roots_and_binomials() {
    assert_eq!(
        shape("\\frac{a+b}{2}"),
        "(Fraction (Row (Identifier a) (Operator +) (Identifier b)) (Row (Number 2)))"
    );
    assert_eq!(shape("\\frac12"), "(Fraction (Number 1) (Number 2))");
    assert_eq!(shape("\\sqrt{x}"), "(Radical (Row (Identifier x)))");
    assert_eq!(
        shape("\\sqrt[3]{x}"),
        "(Radical (Row (Number 3)) (Row (Identifier x)))"
    );
    let tree = read("\\binom{n}{k}");
    let fraction = tree
        .pre_order_ids()
        .into_iter()
        .find(|&id| tree.node(id).attribute("line").is_some())
        .expect("a fraction without a bar");
    assert_eq!(
        tree.node(fraction).attribute("line"),
        Some(&AttributeValue::Flag(false))
    );
}

#[test]
fn symbols_are_their_characters() {
    assert_eq!(
        shape("\\alpha \\leq \\beta"),
        "[(Identifier α) (Operator ≤) (Identifier β)]"
    );
    assert_eq!(
        shape("\\forall x \\in \\mathbb{R}"),
        "[(Operator ∀:prefix) (Identifier x) (Operator ∈) (Identifier R:double-struck)]"
    );
    assert_eq!(shape("ℝ"), "(Identifier R:double-struck)");
    assert_eq!(shape("\\not\\in"), "(Operator ∉)");
    assert_eq!(
        shape("a \\not= b"),
        "[(Identifier a) (Operator ≠) (Identifier b)]"
    );
    assert_eq!(
        shape("\\{x\\}"),
        "[(Operator {) (Identifier x) (Operator })]"
    );
}

#[test]
fn big_operators_take_limits_and_integrals_take_scripts() {
    assert_eq!(
        shape("\\sum_{i=1}^n i"),
        "[(UnderOver:underover (Operator ∑:prefix) (Row (Identifier i) (Operator =) (Number 1)) \
         (Identifier n)) (Identifier i)]"
    );
    assert_eq!(
        shape("\\int_0^1 x\\,dx"),
        "[(Script:subsup (Operator ∫:prefix) (Number 0) (Number 1)) (Identifier x) (Space ) \
         (Identifier d) (Identifier x)]"
    );
    assert_eq!(
        shape("\\lim_{x \\to 0} f(x)"),
        "[(UnderOver:under (Identifier lim) (Row (Identifier x) (Operator →) (Number 0))) \
         (Identifier f) (Operator () (Identifier x) (Operator ))]"
    );
    assert_eq!(
        shape("\\int\\limits_0^1"),
        "(UnderOver:underover (Operator ∫:prefix) (Number 0) (Number 1))"
    );
    assert_eq!(
        shape("\\operatorname*{argmax}_x"),
        "(UnderOver:under (Identifier argmax) (Identifier x))"
    );
}

#[test]
fn fences_match_across_left_and_right() {
    assert_eq!(
        shape("\\left( \\frac{1}{2} \\right)"),
        "(Fenced (Operator () (Row (Fraction (Row (Number 1)) (Row (Number 2)))) (Operator )))"
    );
    assert_eq!(
        shape("\\left\\{ x \\middle| x > 0 \\right."),
        "(Fenced (Operator {) (Row (Identifier x) (Operator |) (Identifier x) (Operator >) \
         (Number 0)) (Operator ))"
    );
    assert_eq!(
        shape("\\bigl( x \\bigr)"),
        "[(Operator () (Identifier x) (Operator ))]"
    );
}

#[test]
fn environments_are_tables() {
    assert_eq!(
        shape("\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}"),
        "(Fenced (Operator () (Row (Table:matrix (TableRow (TableCell (Identifier a)) \
         (TableCell (Identifier b))) (TableRow (TableCell (Identifier c)) (TableCell \
         (Identifier d))))) (Operator )))"
    );
    assert!(
        shape("|x| = \\begin{cases} x & x \\ge 0 \\\\ -x & x < 0 \\end{cases}")
            .contains("(Fenced (Operator {) (Row (Table:cases")
    );
    assert_eq!(
        shape("\\begin{aligned} a &= b \\\\ &= c \\\\ \\end{aligned}"),
        "(Table:aligned (TableRow (TableCell (Identifier a)) (TableCell (Operator =) \
         (Identifier b))) (TableRow (TableCell) (TableCell (Operator =) (Identifier c))))"
    );
    assert_eq!(
        shape("\\begin{array}{cc} 1 & 2 \\end{array}"),
        "(Table:array (TableRow (TableCell (Number 1)) (TableCell (Number 2))))"
    );
}

#[test]
fn fonts_accents_and_text() {
    assert_eq!(shape("\\mathbf{v}"), "(Identifier v:bold)");
    assert_eq!(
        shape("\\mathrm{d}x"),
        "[(Identifier d:normal) (Identifier x)]"
    );
    assert_eq!(
        shape("\\mathbf{x+y}"),
        "(Styled:bold (Row (Identifier x) (Operator +) (Identifier y)))"
    );
    assert_eq!(
        shape("\\hat{x}"),
        "(UnderOver:over (Operator ^) (Row (Identifier x)))"
    );
    assert_eq!(
        shape("\\vec v"),
        "(UnderOver:over (Operator →) (Identifier v))"
    );
    assert_eq!(
        shape("x \\text{ if } y"),
        "[(Identifier x) (Text  if ) (Identifier y)]"
    );
    assert_eq!(
        shape("\\operatorname{rank} A"),
        "[(Identifier rank) (Identifier A)]"
    );
    assert_eq!(
        shape("\\overset{def}{=}"),
        "(UnderOver:over (Row (Identifier d) (Identifier e) (Identifier f)) (Row (Operator =)))"
    );
}

#[test]
fn reading_is_total() {
    for source in [
        "\\frac{1}",
        "x^",
        "}",
        "{x",
        "\\left( x",
        "\\right)",
        "a & b",
        "\\unknown{x}",
        "\\begin{pmatrix} a",
        "\\begin{foo} x \\end{foo}",
        "\\sqrt[3",
        "\\",
        "x^^2",
        "\\not+",
        "% just a comment",
        "",
        "\\text{unclosed",
        "\\mathbb{",
        "\\left",
        "\\begin",
        "\\end{x}",
        "$",
        "$$",
        "\\operatorname",
    ] {
        read(source);
    }
    assert_eq!(shape("\\unknown"), "(Error)");
    assert_eq!(shape("}"), "(Error)");
}

#[test]
fn comments_and_whitespace_are_trivia() {
    assert_eq!(
        shape("a % the first\n + b"),
        "[(Identifier a) (Operator +) (Identifier b)]"
    );
}

proptest::proptest! {
    /// Any string of LaTeX's syntax characters, commands and letters reads into
    /// a well-formed, lossless tree.
    #[test]
    fn any_input_reads_losslessly(
        pieces in proptest::collection::vec(
            proptest::sample::select(vec![
                "x", "2", "{", "}", "^", "_", "'", "&", "\\\\", " ", "%c\n", "\\frac", "\\sqrt",
                "[", "]", "\\left", "\\right", "(", ")", "\\begin{pmatrix}", "\\end{pmatrix}",
                "\\begin{cases}", "\\end{cases}", "\\sum", "\\int", "\\limits", "\\alpha",
                "\\mathbb", "\\hat", "\\text{a}", "\\not", "=", "-", "\\", "$", "\\middle",
                "\\operatorname*{f}", "ℝ", "𝑥", "\\overset", "\\big", ".", "|", "\\{",
            ]),
            0..24,
        )
    ) {
        read(&pieces.concat());
    }
}

#[test]
fn a_constant_is_an_identifier_however_it_is_spelled() {
    assert_eq!(
        shape(r"\infty + ∞ + \partial + ∂"),
        "[(Identifier ∞) (Operator +) (Identifier ∞) (Operator +) (Identifier ∂) (Operator +) (Identifier ∂)]"
    );
}

#[test]
fn an_end_must_name_its_environment() {
    assert_eq!(
        shape(r"\begin{pmatrix}x\end{cases}"),
        "(Fenced (Operator () (Row (Table:matrix (TableRow (TableCell (Identifier x))))) (Error))"
    );
    assert_eq!(
        shape(r"\begin{matrix}x\end{cases}"),
        "(Table:matrix (TableRow (TableCell (Identifier x))) (Error))"
    );
    assert_eq!(
        shape(r"\begin{matrix}x\end{matrix}"),
        "(Table:matrix (TableRow (TableCell (Identifier x))))"
    );
}

#[test]
fn row_spacing_and_column_counts_are_syntax() {
    assert_eq!(
        shape(r"\begin{matrix}a\\[1ex]b\end{matrix}"),
        "(Table:matrix (TableRow (TableCell (Identifier a))) (TableRow (TableCell (Identifier b))))"
    );
    assert_eq!(
        shape(
            r"\begin{matrix}a\\[\baselineskip]b\\[2pt % comment
            ]c\end{matrix}"
        ),
        "(Table:matrix (TableRow (TableCell (Identifier a))) (TableRow (TableCell (Identifier b))) (TableRow (TableCell (Identifier c))))"
    );
    assert_eq!(
        shape(r"\begin{matrix}a\\[\endlinechar pt]b\end{matrix}"),
        "(Table:matrix (TableRow (TableCell (Identifier a))) (TableRow (TableCell (Identifier b))))"
    );
    // An unclosed `[` is content, and the `\end` is still found.
    assert_eq!(
        shape(r"\begin{matrix}a\\[1ex\end{matrix}"),
        "(Table:matrix (TableRow (TableCell (Identifier a))) (TableRow (TableCell (Operator [) (Number 1) (Identifier e) (Identifier x))))"
    );
    assert_eq!(
        shape(r"\begin{alignedat}{2}a&=b\end{alignedat}"),
        "(Table:aligned (TableRow (TableCell (Identifier a)) (TableCell (Operator =) (Identifier b))))"
    );
}

#[test]
fn only_an_odd_run_of_backslashes_escapes_a_delimiter() {
    let tree = read(r"$x\\$");
    let formula = tree.node(tree.body().expect("body"));
    let first = tree.node(formula.children[0]);
    assert_eq!((first.span.start, first.span.end), (0, 1), "the $ opens");
    let escaped = read(r"$x\$");
    let formula = escaped.node(escaped.body().expect("body"));
    let first = escaped.node(formula.children[0]);
    assert_ne!(first.node_type, NodeType::TOKEN, "\\$ is not a delimiter");
}

#[test]
fn one_character_of_a_decimal_is_a_dot() {
    assert_eq!(shape(r"\frac.5"), "(Fraction (Operator .) (Number 5))");
}

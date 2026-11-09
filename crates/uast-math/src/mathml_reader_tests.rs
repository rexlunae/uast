//! Tests of the Presentation MathML reader.

use uast_core::{AttributeValue, NodeType, Tree};

use crate::layout_outline::{assert_lossless, shape_of};
use crate::{Conventions, Interpretation, LatexReader, MathmlReader};

fn read(source: &str) -> Tree {
    let tree = MathmlReader::parse(source).expect("a well-formed tree");
    assert_lossless(&tree, source);
    tree
}

fn m(source: &str) -> String {
    shape_of(&read(source))
}

const NS: &str = r#"xmlns="http://www.w3.org/1998/Math/MathML""#;

#[test]
fn elements_are_the_dialect_kinds() {
    let cases = [
        (
            "<math><mi>&alpha;</mi><mo>&PlusMinus;</mo><mn>2</mn><mi>&#x1D465;</mi><mi mathvariant='bold'>v</mi></math>",
            "[(Identifier α) (Operator ±) (Number 2) (Identifier x:italic) (Identifier v:bold)]",
        ),
        (
            "<math><mfrac><mn>1</mn><mn>2</mn></mfrac><mfrac linethickness='0'><mi>n</mi><mi>k</mi></mfrac></math>",
            "[(Fraction (Number 1) (Number 2)) (Fraction (Identifier n) (Identifier k))]",
        ),
        (
            "<math><msqrt><mi>x</mi><mo>+</mo><mn>1</mn></msqrt><mroot><mi>x</mi><mn>3</mn></mroot></math>",
            "[(Radical (Row (Identifier x) (Operator +) (Number 1))) (Radical (Identifier x) (Number 3))]",
        ),
        (
            "<math><msubsup><mi>x</mi><mi>i</mi><mn>2</mn></msubsup><munderover><mo>&sum;</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><mover accent='true'><mi>x</mi><mo>^</mo></mover></math>",
            "[(Script:subsup (Identifier x) (Identifier i) (Number 2)) (UnderOver:underover (Operator ∑) (Row (Identifier i) (Operator =) (Number 1)) (Identifier n)) (UnderOver:over (Identifier x) (Operator ^))]",
        ),
        (
            "<math><mtable><mtr><mtd><mn>1</mn></mtd><mtd><mn>0</mn></mtd></mtr><mtr><mtd><mn>0</mn></mtd><mtd><mn>1</mn></mtd></mtr></mtable></math>",
            "(Table:matrix (TableRow (TableCell (Number 1)) (TableCell (Number 0))) (TableRow (TableCell (Number 0)) (TableCell (Number 1))))",
        ),
        (
            "<math><mfenced><mi>a</mi><mi>b</mi></mfenced><mfenced open='[' close=')' separators=';'><mi>a</mi><mi>b</mi><mi>c</mi></mfenced></math>",
            "[(Fenced (Operator () (Row (Identifier a) (Operator ,) (Identifier b)) (Operator ))) (Fenced (Operator [) (Row (Identifier a) (Operator ;) (Identifier b) (Operator ;) (Identifier c)) (Operator )))]",
        ),
        (
            "<math><mmultiscripts><mi>C</mi><none/><mn>2</mn><mprescripts/><mn>6</mn><mn>14</mn></mmultiscripts></math>",
            "(Prescript (Identifier C) (Row) (Number 2) (Number 6) (Number 14))",
        ),
        (
            "<math><mstyle mathvariant='double-struck'><mi>R</mi></mstyle><mstyle displaystyle='true'><mi>x</mi></mstyle></math>",
            "[(Styled:double-struck (Identifier R)) (Row (Identifier x))]",
        ),
        (
            "<math><mtext> if  x </mtext><mspace width='1em'/><ms>s</ms></math>",
            "[(Text if x) (Space ) (Text s)]",
        ),
    ];
    for (source, shape) in cases {
        assert_eq!(m(source), shape, "{source}");
    }
}

#[test]
fn annotations_and_labels_are_kept_as_tokens() {
    assert_eq!(
        m(
            "<math><semantics><mrow><mi>x</mi></mrow><annotation encoding='application/x-tex'>x</annotation></semantics></math>"
        ),
        "(Row (Row (Identifier x)))"
    );
    assert_eq!(
        m(
            "<math><mtable><mlabeledtr><mtd><mtext>(1)</mtext></mtd><mtd><mi>x</mi></mtd></mlabeledtr></mtable></math>"
        ),
        "(Table:matrix (TableRow (TableCell (Identifier x))))"
    );
}

#[test]
fn the_document_around_the_formula_is_kept() {
    let source = format!(
        "<?xml version=\"1.0\"?>\n<!-- a formula -->\n<math {NS} display=\"block\">\n  <mi>x</mi>\n</math>\n"
    );
    let tree = read(&source);
    assert_eq!(shape_of(&tree), "(Identifier x)");
    let root = tree.node(tree.root());
    assert_eq!(
        root.attribute("language").and_then(AttributeValue::as_text),
        Some(MathmlReader::LANGUAGE)
    );
    let formula = tree.node(root.children[0]);
    assert_eq!(
        formula
            .attribute("display")
            .and_then(AttributeValue::as_text),
        Some("block")
    );
    // A fragment whose root is another element is still a formula.
    assert_eq!(m("<mrow><mi>a</mi></mrow>"), "(Row (Identifier a))");
}

#[test]
fn what_cannot_be_read_is_an_error_in_place() {
    for source in [
        "<math><mfrac><mn>1</mn></mfrac></math>",
        "<math><mblah/><mi>x</mi></math>",
        "<math><mi>&nosuchentity;</mi></math>",
        "<math><mrow>loose text</mrow></math>",
        "<math><mrow>&nosuchentity;<mi>x</mi></mrow></math>",
        "<math><mmultiscripts>&alpha;</mmultiscripts></math>",
        "<math><mfrac><mrow>text</mrow></mfrac></math>",
        "<math><mfrac><mblah/></mfrac></math>",
        "<math><merror><mi>&bogus;</mi></merror></math>",
        "<math><mtable><mrow>text</mrow><mtr><mi>x</mi></mtr></mtable></math>",
        "<math><mtable><mlabeledtr><mtd/><mi>x</mi></mlabeledtr></mtable></math>",
        "<math><mmultiscripts><mi>C</mi><mn>2</mn></mmultiscripts></math>",
        "<math><mmultiscripts><mprescripts/><mi>C</mi><mn>2</mn></mmultiscripts></math>",
        "<math><mtable><mi>x</mi></mtable></math>",
        "<math><svg:g xmlns:svg='http://www.w3.org/2000/svg'/></math>",
        "<math><mi>x</mi>",
        "",
        "not xml at all",
    ] {
        let tree = read(source);
        let errors = tree
            .pre_order_ids()
            .into_iter()
            .filter(|&id| tree.node(id).node_type == NodeType::ERROR)
            .count();
        assert!(errors > 0, "{source}");
    }
    assert_eq!(
        m("<math><mblah/><mi>x</mi></math>"),
        "[(Error) (Identifier x)]"
    );
}

#[test]
fn mathml_means_what_latex_means() {
    let cases = [
        (
            "<math><mfrac><mn>1</mn><mn>2</mn></mfrac><mo>+</mo><msup><mi>x</mi><mn>2</mn></msup></math>",
            r"\frac{1}{2} + x^2",
        ),
        (
            "<math><mrow><mi>sin</mi><mo>&ApplyFunction;</mo><mi>x</mi></mrow></math>",
            r"\sin x",
        ),
        (
            "<math><mn>2</mn><mo>&InvisibleTimes;</mo><mi>x</mi></math>",
            "2x",
        ),
        (
            "<math><mi>f</mi><mo>&ApplyFunction;</mo><mrow><mo>(</mo><mi>x</mi><mo>)</mo></mrow></math>",
            "f(x)",
        ),
        (
            "<math><munderover><mo>&sum;</mo><mrow><mi>i</mi><mo>=</mo><mn>1</mn></mrow><mi>n</mi></munderover><mi>i</mi></math>",
            r"\sum_{i=1}^{n} i",
        ),
        (
            "<math><msqrt><mi>x</mi></msqrt><mo>&le;</mo><mfenced><mi>a</mi><mi>b</mi></mfenced></math>",
            r"\sqrt{x} \le (a, b)",
        ),
    ];
    let conventions = Conventions::default();
    for (mathml, latex) in cases {
        let from_mathml = Interpretation::of(&read(mathml), &conventions);
        let from_latex = Interpretation::of(&LatexReader::parse(latex).unwrap(), &conventions);
        assert_eq!(
            from_mathml.expression().to_string(),
            from_latex.expression().to_string(),
            "{mathml}"
        );
    }
}

#[test]
fn attributes_and_nested_glyphs_resolve_mathml_entities() {
    assert_eq!(
        m(
            "<math><mfenced open='&lbrace;' close='&rbrace;' separators='&verbar;'><mi>a</mi><mi>b</mi></mfenced></math>"
        ),
        "(Fenced (Operator {) (Row (Identifier a) (Operator |) (Identifier b)) (Operator }))"
    );
    assert_eq!(
        m("<math><mi><mglyph src='q.png' alt='Q'/></mi></math>"),
        "(Identifier Q)"
    );
    // A known MathML entity in container text is white space or an error by
    // what it stands for.
    assert_eq!(
        m("<math><mrow>&ThinSpace;<mi>x</mi></mrow></math>"),
        "(Row (Identifier x))"
    );
}

#[test]
fn accents_default_to_what_the_script_operator_is() {
    let accent = |source: &str| {
        let tree = read(source);
        tree.pre_order_ids()
            .into_iter()
            .find_map(|id| match tree.node(id).attribute("accent") {
                Some(AttributeValue::Flag(flag)) => Some(*flag),
                _ => None,
            })
            .expect("an accent attribute")
    };
    assert!(accent("<math><mover><mi>x</mi><mo>^</mo></mover></math>"));
    assert!(accent(
        "<math><mover><mi>x</mi><mo>&rarr;</mo></mover></math>"
    ));
    assert!(accent("<math><munder><mi>x</mi><mo>_</mo></munder></math>"));
    assert!(!accent(
        "<math><mover accent='false'><mi>x</mi><mo>^</mo></mover></math>"
    ));
    assert!(!accent("<math><mover><mi>x</mi><mi>a</mi></mover></math>"));
    assert!(!accent(
        "<math><munderover><mo>&sum;</mo><mi>i</mi><mi>n</mi></munderover></math>"
    ));
    assert!(accent(
        "<math><munderover accent='true'><mi>x</mi><mi>i</mi><mi>n</mi></munderover></math>"
    ));
}

#[test]
fn explicit_application_applies_any_name() {
    let conventions = Conventions::default();
    let applied = Interpretation::of(
        &read(
            "<math><mi>F</mi><mo>&ApplyFunction;</mo><mrow><mo>(</mo><mi>x</mi><mo>)</mo></mrow></math>",
        ),
        &conventions,
    );
    let as_function = Interpretation::of(
        &LatexReader::parse("F(x)").unwrap(),
        &Conventions::default().with_function("F"),
    );
    assert_eq!(
        applied.expression().to_string(),
        as_function.expression().to_string()
    );
    assert!(applied.ambiguities().is_empty());
    // Without the operator, the same layout is a product.
    let product = Interpretation::of(
        &read("<math><mi>F</mi><mrow><mo>(</mo><mi>x</mi><mo>)</mo></mrow></math>"),
        &conventions,
    );
    assert_ne!(
        product.expression().to_string(),
        applied.expression().to_string()
    );
    // An argument with no brackets is the one argument.
    let bare = Interpretation::of(
        &read("<math><mi>F</mi><mo>&ApplyFunction;</mo><mi>x</mi><mo>+</mo><mn>1</mn></math>"),
        &conventions,
    );
    let expected = Interpretation::of(
        &LatexReader::parse("F(x) + 1").unwrap(),
        &Conventions::default().with_function("F"),
    );
    assert_eq!(
        bare.expression().to_string(),
        expected.expression().to_string()
    );
}

#[test]
fn multiscripts_with_one_pair_after_are_scripts() {
    let conventions = Conventions::default();
    let meaning = |source: &str| {
        Interpretation::of(&read(source), &conventions)
            .expression()
            .to_string()
    };
    let latex = |source: &str| {
        Interpretation::of(&LatexReader::parse(source).unwrap(), &conventions)
            .expression()
            .to_string()
    };
    assert_eq!(
        meaning("<math><mmultiscripts><mi>x</mi><mi>n</mi><mn>2</mn></mmultiscripts></math>"),
        latex("x_n^2")
    );
    assert_eq!(
        meaning("<math><mmultiscripts><mi>x</mi><none/><mn>2</mn></mmultiscripts></math>"),
        latex("x^2")
    );
    assert!(
        meaning("<math><mmultiscripts><mi>C</mi><none/><mn>2</mn><mprescripts/><mn>6</mn><mn>14</mn></mmultiscripts></math>")
            .contains("prescripts")
    );
}

proptest::proptest! {
    #[test]
    fn reading_is_total_and_lossless(
        parts in proptest::collection::vec(
            proptest::sample::select(vec![
                "<mi>x</mi>", "<mn>2</mn>", "<mo>+</mo>", "<mrow>", "</mrow>",
                "<mfrac>", "</mfrac>", "<msup>", "</msup>", "<msqrt>", "</msqrt>",
                "<mtable>", "</mtable>", "<mtr>", "</mtr>", "<mtd>", "</mtd>",
                "<mmultiscripts>", "</mmultiscripts>", "<mprescripts/>", "<none/>",
                "<mfenced>", "</mfenced>", "&alpha;", "&bogus;", " ", "text",
                "<mblah/>", "<merror>", "</merror>", "<mi>&bogus;</mi>",
            ]),
            0..16,
        )
    ) {
        let source = format!("<math>{}</math>", parts.concat());
        let tree = MathmlReader::parse(&source).expect("a tree");
        assert_lossless(&tree, &source);
        let _ = Interpretation::of(&tree, &Conventions::default());
    }
}

#[test]
fn a_table_with_a_child_that_is_not_a_row_has_no_meaning() {
    let tree = read("<math><mtable><mi>x</mi><mtr><mtd><mn>1</mn></mtd></mtr></mtable></math>");
    let meaning = Interpretation::of(&tree, &Conventions::default());
    assert!(meaning.expression().has_error());
}

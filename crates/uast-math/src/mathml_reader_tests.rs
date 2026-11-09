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

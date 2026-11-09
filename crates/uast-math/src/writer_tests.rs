//! Writing meanings as Content MathML and OpenMath.

use crate::{
    ContentMathmlWriter, Conventions, Interpretation, LatexReader, MathExpression, OpenMathWriter,
};

fn meaning(source: &str) -> MathExpression {
    let tree = LatexReader::parse(source).expect("a formula");
    Interpretation::of(&tree, &Conventions::default())
        .expression()
        .clone()
}

/// The element inside the `math` or `OMOBJ` wrapper.
fn content(source: &str) -> String {
    let mut out = String::new();
    ContentMathmlWriter::element(&meaning(source), &mut out);
    out
}

fn openmath(source: &str) -> String {
    let mut out = String::new();
    OpenMathWriter::element(&meaning(source), &mut out);
    out
}

#[test]
fn bindings_write_their_bound_variables() {
    assert_eq!(
        content(r"\sum_{i=1}^{n} i"),
        concat!(
            "<apply><csymbol cd=\"arith1\">sum</csymbol>",
            "<apply><csymbol cd=\"interval1\">integer_interval</csymbol>",
            "<cn type=\"integer\">1</cn><ci>n</ci></apply>",
            "<bind><csymbol cd=\"fns1\">lambda</csymbol><bvar><ci>i</ci></bvar><ci>i</ci></bind>",
            "</apply>"
        )
    );
    assert_eq!(
        openmath(r"\forall x \, x = x"),
        concat!(
            "<OMBIND><OMS cd=\"quant1\" name=\"forall\"/><OMBVAR><OMV name=\"x\"/></OMBVAR>",
            "<OMA><OMS cd=\"relation1\" name=\"eq\"/><OMV name=\"x\"/><OMV name=\"x\"/></OMA>",
            "</OMBIND>"
        )
    );
}

#[test]
fn rationals_are_nums1_rational() {
    assert_eq!(
        content("0.25"),
        concat!(
            "<apply><csymbol cd=\"nums1\">rational</csymbol>",
            "<cn type=\"integer\">1</cn><cn type=\"integer\">4</cn></apply>"
        )
    );
    assert_eq!(
        openmath("0.25"),
        "<OMA><OMS cd=\"nums1\" name=\"rational\"/><OMI>1</OMI><OMI>4</OMI></OMA>"
    );
}

#[test]
fn applied_variables_and_styles() {
    assert_eq!(content("f(x)"), "<apply><ci>f</ci><ci>x</ci></apply>");
    // A style that tells variables apart is kept in the name.
    assert_eq!(content(r"\mathbf{x}"), "<ci>𝐱</ci>");
    assert_eq!(openmath(r"\mathbb{R}"), "<OMS cd=\"setname1\" name=\"R\"/>");
}

#[test]
fn text_and_errors_are_escaped() {
    let text = MathExpression::new(crate::MathExpressionKind::Text("a < b & c".into()), None);
    let mut out = String::new();
    ContentMathmlWriter::element(&text, &mut out);
    assert_eq!(out, "<cs>a &lt; b &amp; c</cs>");
    let error = MathExpression::error("the operator \"(\" alone");
    let mut out = String::new();
    OpenMathWriter::element(&error, &mut out);
    assert_eq!(
        out,
        "<OME><OMS cd=\"uast1\" name=\"unreadable\"/><OMSTR>the operator &quot;(&quot; alone</OMSTR></OME>"
    );
}

#[test]
fn documents_name_their_namespace() {
    let expression = meaning("x");
    assert_eq!(
        ContentMathmlWriter::write(&expression),
        "<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><ci>x</ci></math>"
    );
    assert_eq!(
        OpenMathWriter::write(&expression),
        "<OMOBJ xmlns=\"http://www.openmath.org/OpenMath\" version=\"2.0\"><OMV name=\"x\"/></OMOBJ>"
    );
}

#[test]
fn what_is_written_is_well_formed_xml() {
    let text = MathExpression::new(
        crate::MathExpressionKind::Text("a\u{1}<b>&\"c\"\u{FFFF}".into()),
        None,
    );
    for expression in [
        meaning(r"\sum_{i=1}^{n} \frac{i}{2} \le \int_0^1 x^2 \, dx"),
        meaning(r"\{ x \in \mathbb{R} \mid x > 0 \}"),
        text,
    ] {
        for written in [
            ContentMathmlWriter::write(&expression),
            OpenMathWriter::write(&expression),
        ] {
            assert!(uast_xml::XmlParser::read(&written).is_ok(), "{written}");
            assert!(!written.contains('\u{1}'), "{written}");
        }
    }
}

#[test]
fn every_variable_has_its_own_written_form() {
    use uast_core::MathVariant;

    use crate::Variable;

    let variables = [
        Variable::new("α"),
        Variable::styled("α", Some(MathVariant::Script)),
        Variable::styled("α", Some(MathVariant::Bold)),
        Variable::new("x"),
        Variable::styled("x", Some(MathVariant::Bold)),
        Variable::new("a\nb"),
        Variable::new("a b"),
    ];
    for write in [ContentMathmlWriter::write, OpenMathWriter::write] {
        let written: Vec<String> = variables
            .iter()
            .map(|variable| write(&MathExpression::variable(variable.clone())))
            .collect();
        for (index, form) in written.iter().enumerate() {
            assert!(uast_xml::XmlParser::read(form).is_ok(), "{form}");
            for other in &written[index + 1..] {
                assert_ne!(form, other);
            }
        }
    }
    // A style the name can carry needs no markup.
    assert_eq!(
        content_of(&Variable::styled("x", Some(MathVariant::Bold))),
        "<ci>𝐱</ci>"
    );
    // White space survives XML's attribute normalization.
    let written = OpenMathWriter::write(&MathExpression::variable(Variable::new("a\nb")));
    let document = uast_xml::XmlParser::read(&written).unwrap();
    let omv = document.child_elements(document.root_element())[0];
    assert_eq!(
        document.attribute_value(omv, "name").as_deref(),
        Some("a\nb")
    );
}

fn content_of(variable: &crate::Variable) -> String {
    let mut out = String::new();
    ContentMathmlWriter::element(&MathExpression::variable(variable.clone()), &mut out);
    out
}

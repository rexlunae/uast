//! Writing meanings as Content MathML and OpenMath.

use crate::{
    ContentMathmlReader, ContentMathmlWriter, Conventions, Interpretation, LatexReader,
    MathExpression, OpenMathReader, OpenMathWriter,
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
        // Names the bare written form would misread: a literal styled glyph,
        // and white space at the ends.
        Variable::new("𝐱"),
        Variable::new(" x "),
        Variable::styled(" x ", Some(MathVariant::Bold)),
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
    // Each reads back as the variable it was.
    for variable in &variables {
        let expression = MathExpression::variable(variable.clone());
        assert_eq!(
            ContentMathmlReader::read(&ContentMathmlWriter::write(&expression)),
            expression
        );
        assert_eq!(
            OpenMathReader::read(&OpenMathWriter::write(&expression)),
            expression
        );
        let bound = MathExpression::bind(
            crate::MathSymbol::Lambda,
            vec![variable.clone()],
            expression.clone(),
        );
        assert_eq!(
            ContentMathmlReader::read(&ContentMathmlWriter::write(&bound)),
            bound
        );
        assert_eq!(OpenMathReader::read(&OpenMathWriter::write(&bound)), bound);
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

#[test]
fn what_is_written_reads_back_as_the_same_meaning() {
    for source in [
        r"x^2 + 2x + 1 = 0",
        r"\frac{3}{4} - 0.5",
        r"\sum_{i=1}^{n} i^2",
        r"\int_0^1 x^2 \, dx",
        r"\forall x \, \exists y \, x < y",
        r"\{ x \in \mathbb{R} \mid x > 0 \}",
        r"\mathbf{v} \cdot \mathbf{w}",
        r"f(x, y) \ne \sin x",
        r"\begin{cases} 1 & x > 0 \\ 0 & \text{otherwise} \end{cases}",
        r"\frac{",
    ] {
        let expression = meaning(source);
        let content = ContentMathmlReader::read(&ContentMathmlWriter::write(&expression));
        assert_eq!(content.to_string(), expression.to_string(), "{source}");
        let openmath = OpenMathReader::read(&OpenMathWriter::write(&expression));
        assert_eq!(openmath.to_string(), expression.to_string(), "{source}");
    }
}

#[test]
fn markup_from_elsewhere_is_read() {
    let content = ContentMathmlReader::read(
        "<math xmlns='http://www.w3.org/1998/Math/MathML'><semantics>\
         <apply><csymbol cd='arith1'>plus</csymbol><ci> x </ci><cn type='rational'>1<sep/>3</cn>\
         <cn>-2.5</cn></apply><annotation encoding='text'>x</annotation></semantics></math>",
    );
    let openmath = OpenMathReader::read(
        "<OMOBJ><OMA><OMS cd='arith1' name='plus'/><OMV name='x'/>\
         <OMA><OMS cd='nums1' name='rational'/><OMI>1</OMI><OMI>3</OMI></OMA>\
         <OMATTR><OMATP><OMS cd='a' name='b'/><OMSTR>c</OMSTR></OMATP><OMF dec='-2.5'/></OMATTR>\
         </OMA></OMOBJ>",
    );
    assert_eq!(content.to_string(), openmath.to_string());
    assert!(!content.has_error(), "{content}");
}

#[test]
fn what_cannot_be_read_is_an_error_in_the_meaning() {
    for source in [
        "",
        "<math><apply>",
        "<math><mi>x</mi></math>",
        "<math><csymbol cd='nowhere'>nothing</csymbol></math>",
        "<math><cn>1e999</cn></math>",
        "<math><apply/></math>",
        "<math><bind><ci>x</ci><ci>x</ci></bind></math>",
        "<math><apply><csymbol cd='nums1'>rational</csymbol><cn>1</cn><cn>0</cn></apply></math>",
        "<math><ci>x</ci><ci>y</ci></math>",
        "<math><apply>loose<ci>x</ci></apply></math>",
        "<math><cn>1<ci>x</ci></cn></math>",
        "<math><cn type='rational'>1<ci>x</ci><sep/>2</cn></math>",
    ] {
        assert!(ContentMathmlReader::read(source).has_error(), "{source}");
    }
    for source in [
        "<OMOBJ><OMI>1.5</OMI></OMOBJ>",
        "<OMOBJ><OMS cd='nowhere' name='nothing'/></OMOBJ>",
        "<OMOBJ><OMBIND><OMV name='x'/><OMBVAR/><OMV name='x'/></OMBIND></OMOBJ>",
        "<OMOBJ><OMF hex='3FF0000000000000'/></OMOBJ>",
        "<OMOBJ><OMX/></OMOBJ>",
        "<OMOBJ><OMI>1<OMV name='x'/></OMI></OMOBJ>",
    ] {
        assert!(OpenMathReader::read(source).has_error(), "{source}");
    }
    let nested = format!("{}{}", "<apply>".repeat(400), "</apply>".repeat(400));
    assert!(ContentMathmlReader::read(&format!("<math>{nested}</math>")).has_error());
}

#[test]
fn every_number_reads_back() {
    use uast_core::Rational;

    for value in [
        Rational::from_integer(i128::MIN),
        Rational::from_integer(i128::MAX),
        Rational::new(i128::MIN, 3).unwrap(),
        Rational::new(-7, 4).unwrap(),
    ] {
        let expression = MathExpression::number(value);
        assert_eq!(
            ContentMathmlReader::read(&ContentMathmlWriter::write(&expression)),
            expression
        );
        assert_eq!(
            OpenMathReader::read(&OpenMathWriter::write(&expression)),
            expression
        );
    }
    // Zeroes that change nothing do not overflow.
    let one = format!("<math><cn>0001.{}</cn></math>", "0".repeat(60));
    assert_eq!(ContentMathmlReader::read(&one).to_string(), "1");
    assert_eq!(
        ContentMathmlReader::read("<math><cn>-0.0</cn></math>").to_string(),
        "0"
    );
    // An exponent reads while the value fits.
    assert_eq!(
        ContentMathmlReader::read("<math><cn>1e5</cn></math>").to_string(),
        "100000"
    );
}

//! Tests of reading pragmatic Content MathML.

use crate::ContentMathmlReader;

#[test]
fn pragmatic_markup_reads_as_its_strict_rewrite() {
    for (source, meaning) in [
        (
            "<math><apply><times/><ci>k</ci><ci>S</ci></apply></math>",
            "times(k, S)",
        ),
        (
            "<math><apply><minus/><ci>x</ci></apply></math>",
            "unary_minus(x)",
        ),
        (
            "<math><apply><minus/><ci>x</ci><cn>1</cn></apply></math>",
            "minus(x, 1)",
        ),
        (
            "<math><apply><root/><ci>x</ci></apply></math>",
            "root(x, 2)",
        ),
        (
            "<math><apply><root/><degree><cn>3</cn></degree><ci>x</ci></apply></math>",
            "root(x, 3)",
        ),
        ("<math><apply><log/><ci>x</ci></apply></math>", "log(10, x)"),
        (
            "<math><apply><log/><logbase><cn>2</cn></logbase><ci>x</ci></apply></math>",
            "log(2, x)",
        ),
        (
            "<math><apply><eq/><apply><diff/><bvar><ci>t</ci></bvar><ci>V</ci></apply><cn>1</cn></apply></math>",
            "eq(diff(lambda[t](V))(t), 1)",
        ),
        (
            "<math><apply><diff/><bvar><ci>t</ci><degree><cn>2</cn></degree></bvar><ci>x</ci></apply></math>",
            "diff(lambda[t](x), 2)(t)",
        ),
        (
            "<math><lambda><bvar><ci>x</ci></bvar><apply><times/><ci>x</ci><ci>x</ci></apply></lambda></math>",
            "lambda[x](times(x, x))",
        ),
        (
            "<math><piecewise><piece><cn>1</cn><apply><lt/><ci>x</ci><cn>0</cn></apply></piece><otherwise><cn>2</cn></otherwise></piecewise></math>",
            "piecewise(piece(1, lt(x, 0)), otherwise(2))",
        ),
        (
            "<math><apply><int/><bvar><ci>x</ci></bvar><lowlimit><cn>0</cn></lowlimit><uplimit><cn>1</cn></uplimit><ci>x</ci></apply></math>",
            "defint(interval_cc(0, 1), lambda[x](x))",
        ),
        (
            "<math><apply><sum/><bvar><ci>i</ci></bvar><lowlimit><cn>1</cn></lowlimit><uplimit><ci>n</ci></uplimit><ci>i</ci></apply></math>",
            "sum(integer_interval(1, n), lambda[i](i))",
        ),
        (
            "<math><apply><forall/><bvar><ci>x</ci></bvar><condition><apply><gt/><ci>x</ci><cn>0</cn></apply></condition><apply><geq/><ci>x</ci><cn>0</cn></apply></apply></math>",
            "forall[x](implies(gt(x, 0), geq(x, 0)))",
        ),
        (
            "<math><apply><int/><bvar><ci>x</ci></bvar><domainofapplication><ci>D</ci></domainofapplication><ci>f</ci></apply></math>",
            "defint(D, lambda[x](f))",
        ),
        (
            "<math><apply><int/><bvar><ci>x</ci></bvar><condition><apply><gt/><ci>x</ci><cn>0</cn></apply></condition><ci>x</ci></apply></math>",
            "defint(suchthat(R, lambda[x](gt(x, 0))), lambda[x](x))",
        ),
        (
            "<math><apply><sum/><bvar><ci>i</ci></bvar><domainofapplication><ci>S</ci></domainofapplication><ci>i</ci></apply></math>",
            "sum(S, lambda[i](i))",
        ),
        (
            "<math><apply><product/><bvar><ci>p</ci></bvar><condition><apply><in/><ci>p</ci><primes/></apply></condition><ci>p</ci></apply></math>",
            "product(suchthat(Z, lambda[p](in(p, P))), lambda[p](p))",
        ),
        (
            "<math><apply><exists/><bvar><ci>x</ci></bvar><domainofapplication><ci>D</ci></domainofapplication><apply><eq/><ci>x</ci><cn>0</cn></apply></apply></math>",
            "exists[x](and(in(x, D), eq(x, 0)))",
        ),
        (
            "<math><apply><partialdiff/><bvar><ci>x</ci><degree><cn>2</cn></degree></bvar><bvar><ci>y</ci><degree><cn>3</cn></degree></bvar><ci>f</ci></apply></math>",
            "partialdiffdegree(list(2, 3), plus(2, 3), lambda[x, y](f))(x, y)",
        ),
        (
            "<math><apply><partialdiff/><bvar><ci>x</ci></bvar><bvar><ci>y</ci></bvar><degree><cn>2</cn></degree><ci>f</ci></apply></math>",
            "partialdiffdegree(list(1, 1), 2, lambda[x, y](f))(x, y)",
        ),
        (
            "<math><set><bvar><ci>x</ci></bvar><condition><apply><gt/><ci>x</ci><cn>0</cn></apply></condition><ci>x</ci></set></math>",
            "set_of[x](gt(x, 0))",
        ),
        (
            "<math><set><bvar><ci>x</ci></bvar><domainofapplication><ci>D</ci></domainofapplication><apply><power/><ci>x</ci><cn>2</cn></apply></set></math>",
            "map(lambda[x](power(x, 2)), D)",
        ),
        (
            "<math><set><bvar><ci>x</ci></bvar><condition><apply><gt/><ci>x</ci><cn>0</cn></apply></condition><apply><power/><ci>x</ci><cn>2</cn></apply></set></math>",
            "map(lambda[x](power(x, 2)), set_of[x](gt(x, 0)))",
        ),
        (
            "<math><list><bvar><ci>x</ci></bvar><domainofapplication><ci>D</ci></domainofapplication><ci>x</ci></list></math>",
            "map(lambda[x](x), D)",
        ),
        (
            "<math><list><bvar><ci>x</ci></bvar><domainofapplication><ci>L</ci></domainofapplication><condition><apply><gt/><ci>x</ci><cn>0</cn></apply></condition></list></math>",
            "map(lambda[x](x), suchthat(L, lambda[x](gt(x, 0))))",
        ),
        (
            "<math><apply><forall/><bvar><ci>x</ci></bvar><bvar><ci>y</ci></bvar><domainofapplication><reals/></domainofapplication><apply><lt/><ci>x</ci><ci>y</ci></apply></apply></math>",
            "forall[x, y](implies(and(in(x, R), in(y, R)), lt(x, y)))",
        ),
        (
            "<math><cn type='e-notation'>6.02<sep/>23</cn></math>",
            "602000000000000000000000",
        ),
        ("<math><cn type='integer'> 7 </cn></math>", "7"),
        ("<math><cn>INF</cn></math>", "infinity"),
        (
            "<math><csymbol encoding='text' definitionURL='http://www.sbml.org/sbml/symbols/time'> t </csymbol></math>",
            "t",
        ),
        ("<math><apply><ci>f</ci><ci>x</ci></apply></math>", "f(x)"),
        ("<math><pi/></math>", "pi"),
        ("<math><exponentiale/></math>", "e"),
        (
            "<math><interval closure='open'><cn>0</cn><cn>1</cn></interval></math>",
            "interval_oo(0, 1)",
        ),
        (
            "<math><vector><cn>1</cn><cn>2</cn></vector></math>",
            "vector(1, 2)",
        ),
        (
            "<math><apply><and/><true/><false/></apply></math>",
            "and(true, false)",
        ),
    ] {
        let read = ContentMathmlReader::read(source);
        assert!(!read.has_error(), "{source}: {read}");
        assert_eq!(read.to_string(), meaning, "{source}");
    }
}

#[test]
fn pragmatic_markup_that_cannot_be_read_is_an_error() {
    for source in [
        "<math><notanumber/></math>",
        "<math><list><bvar><ci>x</ci></bvar><bvar><ci>y</ci></bvar><domainofapplication><list><cn>1</cn><cn>2</cn></list></domainofapplication></list></math>",
        "<math><list><bvar><ci>x</ci></bvar><condition><apply><gt/><ci>x</ci><cn>0</cn></apply></condition></list></math>",
        "<math><apply><sum/><bvar><ci>i</ci></bvar><ci>i</ci></apply></math>",
        "<math><apply><plus/><bvar><ci>x</ci></bvar><ci>x</ci><ci>y</ci></apply></math>",
        "<math><piecewise><piece><cn>1</cn></piece></piecewise></math>",
        "<math><interval closure='sideways'><cn>0</cn><cn>1</cn></interval></math>",
        "<math><cn type='e-notation'>6.02</cn></math>",
        "<math><cn base='16'>FF</cn></math>",
        "<math><csymbol>time</csymbol></math>",
        "<math><apply><ci>f</ci><bvar><ci>x</ci></bvar><ci>x</ci></apply></math>",
    ] {
        assert!(ContentMathmlReader::read(source).has_error(), "{source}");
    }
}

#[test]
fn an_element_of_a_document_reads_with_the_document_s_namespaces() {
    use uast_xml::XmlParser;

    let source = r#"<model xmlns:cellml="http://www.cellml.org/cellml/2.0#">
  <math xmlns="http://www.w3.org/1998/Math/MathML">
    <apply><eq/><ci>v</ci><cn cellml:units="volt">1</cn></apply>
    <apply><eq/><ci>w</ci><cn cellml:units="volt">2</cn></apply>
  </math>
</model>"#;
    let document = XmlParser::read(source).unwrap();
    let math = document.child_elements(document.root_element())[0];
    let equations: Vec<_> = document
        .child_elements(math)
        .into_iter()
        .map(|equation| ContentMathmlReader::read_element(&document, equation).to_string())
        .collect();
    assert_eq!(equations, ["eq(v, 1)", "eq(w, 2)"]);
    // A math element holding two expressions is not one meaning.
    assert!(ContentMathmlReader::read_element(&document, math).has_error());
}

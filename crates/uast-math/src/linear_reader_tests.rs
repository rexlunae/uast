//! Tests of the UnicodeMath and AsciiMath readers.

use uast_core::{AttributeValue, Tree};

use crate::layout_outline::{assert_lossless, shape_of};
use crate::{AsciiMathReader, UnicodeMathReader};

fn unicode(source: &str) -> Tree {
    let tree = UnicodeMathReader::parse(source).expect("a well-formed tree");
    assert_lossless(&tree, source);
    tree
}

fn ascii(source: &str) -> Tree {
    let tree = AsciiMathReader::parse(source).expect("a well-formed tree");
    assert_lossless(&tree, source);
    tree
}

fn u(source: &str) -> String {
    shape_of(&unicode(source))
}

fn a(source: &str) -> String {
    shape_of(&ascii(source))
}

#[test]
fn roots_name_their_notation() {
    for (tree, language) in [
        (unicode("x"), "code:unicodemath"),
        (ascii("x"), "code:asciimath"),
    ] {
        assert_eq!(
            tree.node(tree.root()).attribute("language"),
            Some(&AttributeValue::Text(language.into()))
        );
    }
}

#[test]
fn plain_unicode_as_prose_writes_it() {
    assert_eq!(
        u("x² + y² = 1"),
        "[(Script:sup (Identifier x) (Number 2)) (Operator +) (Script:sup (Identifier y) \
         (Number 2)) (Operator =) (Number 1)]"
    );
    assert_eq!(
        u("aₙ₊₁"),
        "(Script:sub (Identifier a) (Row (Identifier n) (Operator +) (Number 1)))"
    );
    assert_eq!(
        u("x⁻¹"),
        "(Script:sup (Identifier x) (Row (Operator −) (Number 1)))"
    );
    assert_eq!(u("10²³"), "(Script:sup (Number 10) (Number 23))");
    assert_eq!(
        u("∀x∈ℝ"),
        "[(Operator ∀:prefix) (Identifier x) (Operator ∈) (Identifier R:double-struck)]"
    );
    assert_eq!(u("sin x"), "[(Identifier sin) (Identifier x)]");
    assert_eq!(u("xy"), "[(Identifier x) (Identifier y)]");
    assert_eq!(
        u("f′(x)"),
        "[(Script:sup (Identifier f) (Operator ′)) (Fenced (Operator () (Row (Identifier x)) (Operator )))]"
    );
}

#[test]
fn unicode_math_builds_up() {
    assert_eq!(
        u("(a+b)/2"),
        "(Fraction (Row (Identifier a) (Operator +) (Identifier b)) (Number 2))",
        "brackets around a numerator only group"
    );
    assert_eq!(
        u("x^(n+1)"),
        "(Script:sup (Identifier x) (Row (Identifier n) (Operator +) (Number 1)))"
    );
    assert_eq!(
        u("∑_(i=1)^n i"),
        "[(UnderOver:underover (Operator ∑:prefix) (Row (Identifier i) (Operator =) (Number 1)) \
         (Identifier n)) (Identifier i)]"
    );
    assert_eq!(
        u("∫_0^1 f"),
        "[(Script:subsup (Operator ∫:prefix) (Number 0) (Number 1)) (Identifier f)]"
    );
    assert_eq!(
        u("√(a²+b²)"),
        "(Radical (Row (Script:sup (Identifier a) (Number 2)) (Operator +) (Script:sup \
         (Identifier b) (Number 2))))"
    );
    assert_eq!(u("∛x"), "(Radical (Number 3) (Identifier x))");
    assert_eq!(
        u("■(a&b@c&d)"),
        "(Table:matrix (TableRow (TableCell (Identifier a)) (TableCell (Identifier b))) \
         (TableRow (TableCell (Identifier c)) (TableCell (Identifier d))))"
    );
    assert_eq!(
        u("|x|+(y)"),
        "[(Fenced (Operator |) (Row (Identifier x)) (Operator |)) (Operator +) (Fenced \
         (Operator () (Row (Identifier y)) (Operator )))]"
    );
    assert_eq!(
        u("[a, b)"),
        "(Fenced (Operator [) (Row (Identifier a) (Operator ,) (Identifier b)) (Operator )))",
        "a half-open interval pairs its brackets"
    );
}

#[test]
fn asciimath_symbols_and_structures() {
    assert_eq!(
        a("sum_(i=1)^n i^3=((n(n+1))/2)^2"),
        "[(UnderOver:underover (Operator ∑:prefix) (Row (Identifier i) (Operator =) (Number 1)) \
         (Identifier n)) (Script:sup (Identifier i) (Number 3)) (Operator =) (Script:sup (Fenced \
         (Operator () (Row (Fraction (Row (Identifier n) (Fenced (Operator () (Row (Identifier n) \
         (Operator +) (Number 1)) (Operator )))) (Number 2))) (Operator ))) (Number 2))]"
    );
    assert_eq!(
        a("x <= y != z"),
        "[(Identifier x) (Operator ≤) (Identifier y) (Operator ≠) (Identifier z)]"
    );
    assert_eq!(
        a("sqrt(x) in RR"),
        "[(Radical (Row (Identifier x))) (Operator ∈) (Identifier R:double-struck)]"
    );
    assert_eq!(
        a("root(3)(x)"),
        "(Radical (Row (Number 3)) (Row (Identifier x)))"
    );
    assert_eq!(
        a("frac(a)(b)"),
        "(Fraction (Row (Identifier a)) (Row (Identifier b)))"
    );
    assert_eq!(a("sinx"), "[(Identifier sin) (Identifier x)]");
    assert_eq!(
        a("lim_(x->0)"),
        "(UnderOver:under (Identifier lim) (Row (Identifier x) (Operator →) (Number 0)))"
    );
    assert_eq!(a("bb v"), "(Identifier v:bold)");
    assert_eq!(a("hat x"), "(UnderOver:over (Operator ^) (Identifier x))");
    assert_eq!(
        a("abs(x)"),
        "(Fenced (Operator |) (Row (Identifier x)) (Operator |))"
    );
    assert_eq!(a("text(if) x"), "[(Text if) (Identifier x)]");
    assert_eq!(
        a("AA x EE y"),
        "[(Operator ∀:prefix) (Identifier x) (Operator ∃:prefix) (Identifier y)]"
    );
    assert_eq!(
        a("x^-1"),
        "(Script:sup (Identifier x) (Row (Operator −:prefix) (Number 1)))"
    );
}

#[test]
fn asciimath_matrices() {
    assert_eq!(
        a("[[a,b],[c,d]]"),
        "(Fenced (Operator [) (Row (Table:matrix (TableRow (TableCell (Identifier a)) \
         (TableCell (Identifier b))) (TableRow (TableCell (Identifier c)) (TableCell \
         (Identifier d))))) (Operator ]))"
    );
    assert_eq!(
        a("((1),(2))"),
        "(Fenced (Operator () (Row (Table:matrix (TableRow (TableCell (Number 1))) (TableRow \
         (TableCell (Number 2))))) (Operator )))"
    );
    assert_eq!(
        a("(a,b)"),
        "(Fenced (Operator () (Row (Identifier a) (Operator ,) (Identifier b)) (Operator )))",
        "a pair is not a matrix"
    );
}

#[test]
fn a_unicode_math_fraction_takes_the_runs_beside_it() {
    assert_eq!(
        u("dy/dx"),
        "(Fraction (Row (Identifier d) (Identifier y)) (Row (Identifier d) (Identifier x)))"
    );
    assert_eq!(
        u("a+b/c"),
        "[(Identifier a) (Operator +) (Fraction (Identifier b) (Identifier c))]"
    );
    assert_eq!(u("2x y"), "[(Number 2) (Identifier x) (Identifier y)]");
    // AsciiMath's `/` takes one simple expression on each side.
    assert_eq!(
        a("2x/3y"),
        "[(Number 2) (Fraction (Identifier x) (Number 3)) (Identifier y)]"
    );
}

#[test]
fn a_denominator_keeps_its_scripts() {
    for shape in [u("a/b²"), u("a/b^2"), a("a/b^2")] {
        assert_eq!(
            shape,
            "(Fraction (Identifier a) (Script:sup (Identifier b) (Number 2)))"
        );
    }
    assert_eq!(
        u("a/b_i"),
        "(Fraction (Identifier a) (Script:sub (Identifier b) (Identifier i)))"
    );
    assert_eq!(
        u("a/f′"),
        "(Fraction (Identifier a) (Script:sup (Identifier f) (Operator ′)))"
    );
    assert_eq!(
        u("a/-b"),
        "(Fraction (Identifier a) (Row (Operator -:prefix) (Identifier b)))"
    );
    assert_eq!(
        u("a/-b²"),
        "(Fraction (Identifier a) (Row (Operator -:prefix) (Script:sup (Identifier b) (Number 2))))"
    );
}

#[test]
fn adjacent_primes_are_one_mark() {
    assert_eq!(u("f''"), "(Script:sup (Identifier f) (Operator ″))");
    assert_eq!(u("f′′"), u("f″"));
    assert_eq!(
        a("f''(x)"),
        "[(Script:sup (Identifier f) (Operator ″)) (Fenced (Operator () (Row (Identifier x)) (Operator )))]"
    );
}

#[test]
fn leading_dot_decimals_are_numbers() {
    assert_eq!(u(".5"), "(Number .5)");
    assert_eq!(u("x.y"), "[(Identifier x) (Operator .) (Identifier y)]");
}

#[test]
fn a_fencing_function_may_have_space_before_its_bracket() {
    assert_eq!(a("abs (x)"), a("abs(x)"));
    assert_eq!(
        a("abs(x)"),
        "(Fenced (Operator |) (Row (Identifier x)) (Operator |))"
    );
}

#[test]
fn constants_are_identifiers() {
    assert_eq!(u("x→∞"), "[(Identifier x) (Operator →) (Identifier ∞)]");
    assert_eq!(u("∅"), "(Identifier ∅)");
}

#[test]
fn reading_is_total() {
    for source in [
        "", "/", "^", "x^", "(", ")", "((", "|", "||x|", "■", "■(", "@", "&", "√", "a//b",
        "\"open", "x_", "∑_", "(a/)", "■(a@)", "/2", "x′^", "a^(b", "\u{0}",
    ] {
        unicode(source);
    }
    for source in [
        "",
        "/",
        "frac",
        "frac(a)",
        "root",
        "sqrt",
        "abs",
        "abs x",
        "[[a,b],[c]]",
        "text(",
        "\"x",
        "((",
        "hat",
        "bb",
        "overset(a)",
        "{: x",
        ":}",
        "x^",
        "^^^^",
        "[[a,b],[c,d]",
    ] {
        ascii(source);
    }
}

proptest::proptest! {
    #[test]
    fn any_unicode_input_reads_losslessly(
        pieces in proptest::collection::vec(
            proptest::sample::select(vec![
                "x", "2", "²", "₀", "ⁿ", "(", ")", "[", "]", "|", "/", "^", "_", "√", "∛", "■",
                "@", "&", "∑", "∫", " ", "sin", "′", "'", "+", "−", "=", "ℝ", "\"t\"", "〖", "〗",
            ]),
            0..24,
        )
    ) {
        unicode(&pieces.concat());
    }

    #[test]
    fn any_asciimath_input_reads_losslessly(
        pieces in proptest::collection::vec(
            proptest::sample::select(vec![
                "x", "2", "(", ")", "[", "]", ",", "|", "/", "^", "_", "sqrt", "root", "frac", "abs",
                "sum", "int", "lim", " ", "<=", "->", "bb", "hat", "ubrace", "text(a)", "{:", ":}",
                "overset", "RR", "-", "'",
            ]),
            0..24,
        )
    ) {
        ascii(&pieces.concat());
    }
}

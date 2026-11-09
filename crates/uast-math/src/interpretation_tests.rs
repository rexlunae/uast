//! What formulas mean, whichever notation wrote them.

use proptest::prelude::*;
use uast_core::MathNode;

use crate::{
    AsciiMathReader, Conventions, Interpretation, LatexReader, MathExpression, MathExpressionKind,
    MathSymbol, Reading, UnicodeMathReader,
};

fn latex(source: &str) -> Interpretation {
    let tree = LatexReader::parse(source).expect("a formula");
    Interpretation::of(&tree, &Conventions::default())
}

fn meaning(source: &str) -> String {
    latex(source).expression().to_string()
}

fn readings(interpretation: &Interpretation) -> Vec<(Reading, Vec<Reading>)> {
    interpretation
        .ambiguities()
        .iter()
        .map(|ambiguity| (ambiguity.chosen(), ambiguity.rejected().to_vec()))
        .collect()
}

#[test]
fn arithmetic_follows_precedence() {
    assert_eq!(
        meaning("x^2 + 2x + 1 = 0"),
        "eq(plus(power(x, 2), times(2, x), 1), 0)"
    );
    assert_eq!(meaning("-x^2"), "unary_minus(power(x, 2))");
    assert_eq!(meaning(r"a \cdot b \times c"), "times(a, b, c)");
    assert_eq!(
        meaning(r"\frac{1}{2} + \frac{1}{3}"),
        "plus(divide(1, 2), divide(1, 3))"
    );
    assert_eq!(meaning("(x+1)(x-1)"), "times(plus(x, 1), minus(x, 1))");
    assert_eq!(meaning("n!"), "factorial(n)");
    assert_eq!(meaning(r"x \bmod 3"), "remainder(x, 3)");
}

#[test]
fn numbers_are_exact() {
    assert_eq!(meaning("3.14"), "157/50");
    assert_eq!(meaning("2^{10} = 1024"), "eq(power(2, 10), 1024)");
}

#[test]
fn roots_binomials_and_scripts() {
    assert_eq!(meaning(r"\sqrt{2}"), "root(2, 2)");
    assert_eq!(meaning(r"\sqrt[3]{x}"), "root(x, 3)");
    assert_eq!(meaning(r"\binom{n}{k}"), "binomial(n, k)");
    assert_eq!(meaning("x_i"), "index(x, i)");
    assert_eq!(meaning("a_{ij}"), "index(a, i, j)");
    assert_eq!(meaning(r"\log_2 n"), "log(2, n)");
}

#[test]
fn a_named_function_applies_and_an_unknown_name_multiplies() {
    let applied = latex("f(x)");
    assert_eq!(applied.expression().to_string(), "f(x)");
    assert!(applied.ambiguities().is_empty());
    assert_eq!(meaning("g(x, y)"), "g(x, y)");
    assert!(latex("g(x, y)").ambiguities().is_empty());
    assert_eq!(meaning("f(g(x))"), "f(g(x))");
    assert_eq!(meaning(r"\gcd(a, b)"), "gcd(a, b)");

    let product = latex("a(b+c)");
    assert_eq!(product.expression().to_string(), "times(a, plus(b, c))");
    assert_eq!(
        readings(&product),
        [(Reading::Multiplication, vec![Reading::Application])]
    );
}

#[test]
fn conventions_decide_which_letters_are_functions() {
    let tree = LatexReader::parse("F(b)").expect("a formula");
    let default = Interpretation::of(&tree, &Conventions::default());
    assert_eq!(default.expression().to_string(), "times(F, b)");
    let with_f = Interpretation::of(&tree, &Conventions::default().with_function("F"));
    assert_eq!(with_f.expression().to_string(), "F(b)");
}

#[test]
fn a_default_function_name_can_be_a_variable() {
    let tree = LatexReader::parse("f(b)").expect("a formula");
    let default = Interpretation::of(&tree, &Conventions::default());
    assert_eq!(default.expression().to_string(), "f(b)");
    let without = Interpretation::of(&tree, &Conventions::default().without_function("f"));
    assert_eq!(without.expression().to_string(), "times(f, b)");
}

/// Whether `symbol` appears anywhere in `expression`.
fn mentions(expression: &MathExpression, symbol: MathSymbol) -> bool {
    match expression.kind() {
        MathExpressionKind::Symbol(found) => *found == symbol,
        MathExpressionKind::Apply { head, arguments } => {
            mentions(head, symbol) || arguments.iter().any(|argument| mentions(argument, symbol))
        }
        MathExpressionKind::Bind { body, .. } => mentions(body, symbol),
        _ => false,
    }
}

#[test]
fn a_bound_letter_is_not_a_constant() {
    for (source, constant) in [
        (r"\sum_{e=1}^{n} e^2", MathSymbol::E),
        (r"\int_0^1 e^2 \, de", MathSymbol::E),
        (r"\frac{d}{de} e^2", MathSymbol::E),
        (r"\forall i \, i^2 \ge 0", MathSymbol::I),
    ] {
        let interpretation = latex(source);
        assert!(!mentions(interpretation.expression(), constant), "{source}");
        assert!(interpretation.ambiguities().is_empty(), "{source}");
    }
    // A constant written as one stays one under a binder of another letter.
    assert!(mentions(
        latex(r"\sum_{i=1}^{n} \mathrm{e}^{i}").expression(),
        MathSymbol::E
    ));
}

#[test]
fn multiple_integrals_bind_each_differential() {
    assert_eq!(
        meaning(r"\iint_D f(x,y) \, dx \, dy"),
        "defint(D, lambda[x, y](f(x, y)))"
    );
    assert_eq!(
        meaning(r"\iiint g \, dx \, dy \, dz"),
        "int(lambda[x, y, z](g))"
    );
    assert_eq!(
        meaning(r"\int\int f \, dx \, dy"),
        "int(lambda[y](int(lambda[x](f))))"
    );
}

#[test]
fn a_style_reaches_the_letters_it_styles() {
    assert_eq!(meaning(r"\mathbf{x+y}"), "plus(𝐱, 𝐲)");
    assert_eq!(meaning(r"\mathbf{x}"), "𝐱");
    assert_eq!(meaning(r"\mathbf{x + \mathit{y}}"), "plus(𝐱, y)");
}

#[test]
fn a_derivative_states_one_order() {
    assert_eq!(
        meaning(r"\frac{d^2y}{dx^2}"),
        "diff(lambda[x](diff(lambda[x](y))))"
    );
    // Orders that disagree are not a derivative.
    for source in [r"\frac{d^2y}{dx^3}", r"\frac{dy}{dx^2}", r"\frac{d^2y}{dx}"] {
        assert!(meaning(source).starts_with("divide("), "{source}");
    }
}

#[test]
fn elementary_functions_take_their_argument() {
    assert_eq!(meaning(r"\sin(x+y)"), "sin(plus(x, y))");
    assert_eq!(meaning(r"\sin x \cos y"), "times(sin(x), cos(y))");
    assert_eq!(meaning(r"\sin^2 x"), "power(sin(x), 2)");
    let inverse = latex(r"\sin^{-1} x");
    assert_eq!(inverse.expression().to_string(), "arcsin(x)");
    assert_eq!(
        readings(&inverse),
        [(Reading::Inverse, vec![Reading::Power])]
    );
    assert_eq!(meaning(r"\det A"), "determinant(A)");
}

#[test]
fn relations_chain_and_logic_nests() {
    assert_eq!(meaning(r"a < b \le c"), "and(lt(a, b), leq(b, c))");
    assert_eq!(meaning(r"P \Rightarrow Q"), "implies(P, Q)");
    assert_eq!(meaning(r"\neg P \lor Q"), "or(not(P), Q)");
    assert_eq!(meaning(r"x := 2"), "defined(x, 2)");
}

#[test]
fn quantifiers_bind_their_variable() {
    assert_eq!(
        meaning(r"\forall \varepsilon > 0 \, \exists \delta > 0"),
        "forall[ε](implies(gt(ε, 0), exists[δ](gt(δ, 0))))"
    );
    assert_eq!(meaning(r"\forall x \, x = x"), "forall[x](eq(x, x))");
    let tree = UnicodeMathReader::parse("∀x∈ℝ: x² ≥ 0").expect("a formula");
    let unicode = Interpretation::of(&tree, &Conventions::default());
    assert_eq!(
        unicode.expression().to_string(),
        "forall[x](implies(in(x, R), geq(power(x, 2), 0)))"
    );
}

#[test]
fn sets() {
    assert_eq!(meaning(r"x \in A"), "in(x, A)");
    assert_eq!(meaning(r"A \cup B \cap C"), "union(A, intersect(B, C))");
    assert_eq!(meaning(r"\{1, 2, 3\}"), "set(1, 2, 3)");
    assert_eq!(
        meaning(r"\{ x \in \mathbb{R} \mid x > 0 \}"),
        "suchthat(R, lambda[x](gt(x, 0)))"
    );
    let cardinality = latex("|A| = n");
    assert_eq!(cardinality.expression().to_string(), "eq(size(A), n)");
    assert_eq!(
        readings(&cardinality),
        [(Reading::Cardinality, vec![Reading::AbsoluteValue])]
    );
}

#[test]
fn brackets_pair_without_left_and_right() {
    assert_eq!(meaning("(a, b]"), "interval_oc(a, b)");
    assert_eq!(meaning("[0, 1)"), "interval_co(0, 1)");
    let pair = latex("(0, 1)");
    assert_eq!(pair.expression().to_string(), "list(0, 1)");
    assert_eq!(readings(&pair), [(Reading::Tuple, vec![Reading::Interval])]);
    assert_eq!(meaning(r"\lfloor x \rfloor"), "floor(x)");
    assert_eq!(meaning(r"\|v\|"), "norm(v)");
    assert_eq!(meaning(r"\langle u, v \rangle"), "inner_product(u, v)");
    assert_eq!(meaning("|a - |b||"), "abs(minus(a, abs(b)))");
    assert_eq!(meaning(r"\left| x \right|"), "abs(x)");
    // TeX puts a script after a bracket on the bracket; it is on the group.
    assert_eq!(meaning("(x+1)^2"), "power(plus(x, 1), 2)");
    assert_eq!(meaning("(a+b)_i"), "index(plus(a, b), i)");
    assert_eq!(
        meaning(r"\left( \frac{a}{b} \right)^2"),
        "power(divide(a, b), 2)"
    );
}

#[test]
fn big_operators_bind_their_index() {
    assert_eq!(
        meaning(r"\sum_{i=1}^{n} i^2"),
        "sum(integer_interval(1, n), lambda[i](power(i, 2)))"
    );
    assert_eq!(
        meaning(r"\prod_{k=1}^n k"),
        "product(integer_interval(1, n), lambda[k](k))"
    );
    assert_eq!(
        meaning(r"\sum_{i=1}^n \sum_{j=1}^m a_{ij}"),
        "sum(integer_interval(1, n), lambda[i](sum(integer_interval(1, m), lambda[j](index(a, i, j)))))"
    );
}

#[test]
fn integrals_bind_their_differential() {
    assert_eq!(
        meaning(r"\int_0^1 x^2 \, dx"),
        "defint(interval_cc(0, 1), lambda[x](power(x, 2)))"
    );
    assert_eq!(meaning(r"\int \sin x \, dx"), "int(lambda[x](sin(x)))");
}

#[test]
fn limits_record_where_the_variable_goes() {
    assert_eq!(
        meaning(r"\lim_{x \to 0} \frac{\sin x}{x} = 1"),
        "eq(limit(0, both_sides, lambda[x](divide(sin(x), x))), 1)"
    );
}

#[test]
fn derivatives() {
    assert_eq!(meaning(r"\frac{d}{dx} x^2"), "diff(lambda[x](power(x, 2)))");
    assert_eq!(meaning(r"\frac{dy}{dx}"), "diff(lambda[x](y))");
    assert_eq!(meaning("f'(x)"), "diff(f)(x)");
    let unicode = |source| {
        let tree = UnicodeMathReader::parse(source).expect("a formula");
        Interpretation::of(&tree, &Conventions::default())
            .expression()
            .to_string()
    };
    assert_eq!(unicode("dy/dx"), "diff(lambda[x](y))");
    assert_eq!(unicode("∂f/∂x"), "partialdiff(lambda[x](f))");
}

#[test]
fn superscripts_that_are_not_powers() {
    let transpose = latex("A^T");
    assert_eq!(transpose.expression().to_string(), "transpose(A)");
    assert_eq!(
        readings(&transpose),
        [(Reading::Transpose, vec![Reading::Power])]
    );
    let euler = latex(r"e^{i\pi} + 1 = 0");
    assert_eq!(
        euler.expression().to_string(),
        "eq(plus(power(e, times(i, pi)), 1), 0)"
    );
    assert_eq!(
        readings(&euler),
        [(Reading::EulersNumber, vec![Reading::Variable])]
    );
}

#[test]
fn tables_are_matrices_and_cases() {
    assert_eq!(
        meaning(r"\begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}"),
        "matrix(matrixrow(1, 2), matrixrow(3, 4))"
    );
    assert_eq!(
        meaning(r"\det \begin{vmatrix} a & b \\ c & d \end{vmatrix}"),
        "determinant(matrix(matrixrow(a, b), matrixrow(c, d)))"
    );
    assert_eq!(
        meaning(r"|x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}"),
        "eq(abs(x), piecewise(piece(x, geq(x, 0)), piece(unary_minus(x), lt(x, 0))))"
    );
}

#[test]
fn every_notation_means_the_same() {
    let conventions = Conventions::default();
    let read = |tree| Interpretation::of(&tree, &conventions).expression().clone();
    let from_latex = read(LatexReader::parse(r"\frac{\sqrt{x}}{2}").unwrap());
    let from_ascii = read(AsciiMathReader::parse("sqrt(x)/2").unwrap());
    assert_eq!(from_latex.to_string(), from_ascii.to_string());

    let squares = "eq(plus(power(x, 2), power(y, 2)), power(r, 2))";
    assert_eq!(
        read(UnicodeMathReader::parse("x² + y² = r²").unwrap()).to_string(),
        squares
    );
    assert_eq!(
        read(LatexReader::parse("x^2 + y^2 = r^2").unwrap()).to_string(),
        squares
    );
    assert_eq!(
        read(AsciiMathReader::parse("sum_(i=1)^n i").unwrap()).to_string(),
        "sum(integer_interval(1, n), lambda[i](i))"
    );
    assert_eq!(
        read(AsciiMathReader::parse("[[1,2],[3,4]]").unwrap()).to_string(),
        "matrix(matrixrow(1, 2), matrixrow(3, 4))"
    );
}

#[test]
fn meanings_point_back_at_the_layout() {
    let tree = LatexReader::parse("a + b").unwrap();
    let interpretation = Interpretation::of(&tree, &Conventions::default());
    let expression = interpretation.expression();
    assert_eq!(expression.head_symbol(), Some(MathSymbol::Plus));
    for argument in expression.arguments() {
        let node = argument.source().expect("a variable read from a leaf");
        assert_eq!(tree.node(node).node_type, MathNode::Identifier.node_type());
    }
}

#[test]
fn what_cannot_be_read_is_an_error_not_a_guess() {
    let interpretation = latex(r"a \equiv b \pmod{n}");
    assert!(interpretation.expression().has_error());
}

#[test]
fn interpretations_round_trip_through_json() {
    let interpretation = latex(r"\sum_{i=1}^{n} \sin^{-1} x_i");
    let json = serde_json::to_string(&interpretation).unwrap();
    let back: Interpretation = serde_json::from_str(&json).unwrap();
    assert_eq!(back, interpretation);
    let expression: MathExpression =
        serde_json::from_str(&serde_json::to_string(interpretation.expression()).unwrap()).unwrap();
    assert_eq!(&expression, interpretation.expression());
}

proptest! {
    #[test]
    fn any_latex_has_a_meaning(source in r"[a-z0-9+\-*/=<>()\[\]{}|^_!,.\\ ]{0,40}") {
        if let Ok(tree) = LatexReader::parse(&source) {
            let _ = Interpretation::of(&tree, &Conventions::default());
        }
    }

    #[test]
    fn any_unicode_math_has_a_meaning(source in r"[a-z0-9+\-−×÷=≤≥<>()\[\]{}|²³√∑∫∀∃∈ℝ:, ]{0,40}") {
        if let Ok(tree) = UnicodeMathReader::parse(&source) {
            let _ = Interpretation::of(&tree, &Conventions::default());
        }
    }

    #[test]
    fn any_asciimath_has_a_meaning(source in r"[a-z0-9+\-*/=<>()\[\]{}|^_!,. ]{0,40}") {
        if let Ok(tree) = AsciiMathReader::parse(&source) {
            let _ = Interpretation::of(&tree, &Conventions::default());
        }
    }
}

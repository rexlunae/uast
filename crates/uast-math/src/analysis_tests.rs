//! What can be said about formulas from their meaning.

use uast_core::Rational;

use crate::{
    AsciiMathReader, Conventions, EvaluationError, Evaluator, FormulaAnalysis, Interpretation,
    LatexReader, MathDiagnostic, MathExpression, MathSymbol, Polynomial, PolynomialIdentity,
    StatementKind, UnicodeMathReader, Variable,
};

fn meaning(source: &str) -> MathExpression {
    let tree = LatexReader::parse(source).expect("a formula");
    Interpretation::of(&tree, &Conventions::default())
        .expression()
        .clone()
}

fn analyse(source: &str) -> FormulaAnalysis {
    FormulaAnalysis::of(&meaning(source))
}

fn names(variables: &[Variable]) -> Vec<&str> {
    variables.iter().map(Variable::name).collect()
}

fn integer(value: i128) -> Rational {
    Rational::from_integer(value)
}

fn fraction(numerator: i128, denominator: i128) -> Rational {
    Rational::new(numerator, denominator).expect("a fraction")
}

#[test]
fn statement_kinds() {
    let cases = [
        ("x^2 + 1", StatementKind::Expression),
        ("x^2 = 4", StatementKind::Equation),
        ("a = b = c", StatementKind::Equation),
        (r"a < b \le c", StatementKind::Inequality),
        (r"x \ne 0", StatementKind::Inequality),
        ("x := 2", StatementKind::Definition),
        (r"x \in \mathbb{R}", StatementKind::Membership),
        (r"A \subseteq B", StatementKind::Membership),
        (r"P \Rightarrow Q", StatementKind::Logical),
        (r"\forall x \, x = x", StatementKind::Logical),
        (
            r"\begin{aligned} x + y &= 2 \\ x - y &= 0 \end{aligned}",
            StatementKind::System,
        ),
    ];
    for (source, kind) in cases {
        assert_eq!(analyse(source).kind(), kind, "{source}");
    }
}

#[test]
fn free_and_bound_variables() {
    let sum = analyse(r"\sum_{i=1}^{n} a_i x^i");
    assert_eq!(names(sum.free_variables()), ["a", "n", "x"]);
    let [index] = sum.bound_variables() else {
        panic!("one bound variable");
    };
    assert_eq!(index.variable().name(), "i");
    assert_eq!(index.binder(), MathSymbol::Lambda);
    assert_eq!(index.under(), Some(MathSymbol::Sum));

    let integral = analyse(r"\int_0^1 f(t) \, dt");
    assert_eq!(names(integral.free_variables()), ["f"]);
    assert_eq!(
        integral.bound_variables()[0].under(),
        Some(MathSymbol::DefInt)
    );

    let quantified = analyse(r"\forall \varepsilon > 0 \, \exists \delta > 0");
    assert!(quantified.free_variables().is_empty());
    let binders: Vec<_> = quantified
        .bound_variables()
        .iter()
        .map(|binding| (binding.variable().name(), binding.binder()))
        .collect();
    assert_eq!(
        binders,
        [("ε", MathSymbol::Forall), ("δ", MathSymbol::Exists)]
    );
}

#[test]
fn a_variable_free_and_bound_is_noted() {
    let analysis = analyse(r"\int_0^1 x \, dx + x");
    assert_eq!(names(analysis.free_variables()), ["x"]);
    assert!(
        analysis
            .diagnostics()
            .contains(&MathDiagnostic::FreeAndBound {
                variable: Variable::new("x"),
            })
    );
}

#[test]
fn closed_terms_have_exact_values() {
    let cases = [
        (r"\frac{1}{2} + \frac{1}{3}", fraction(5, 6)),
        ("0.1 + 0.2", fraction(3, 10)),
        ("2^{10}", integer(1024)),
        ("2^{-2}", fraction(1, 4)),
        (r"\sqrt{\frac{9}{4}}", fraction(3, 2)),
        (r"\sqrt[3]{-27}", integer(-3)),
        ("4^{1/2}", integer(2)),
        ("|3 - 5|", integer(2)),
        ("5!", integer(120)),
        (r"\binom{10}{3}", integer(120)),
        (r"\gcd(12, 18)", integer(6)),
        (r"\lfloor 7/2 \rfloor + \lceil 7/2 \rceil", integer(7)),
        (r"17 \bmod 5", integer(2)),
        (r"\sum_{i=1}^{100} i", integer(5050)),
        (r"\prod_{k=1}^{5} k", integer(120)),
        (r"\sum_{i=1}^{3} \sum_{j=1}^{i} j", integer(10)),
        (r"\log_2 8", integer(3)),
        (r"\max(3, 7, 5)", integer(7)),
    ];
    for (source, value) in cases {
        let analysis = analyse(source);
        assert_eq!(analysis.value(), Some(value), "{source}");
        assert!(analysis.diagnostics().is_empty(), "{source}");
    }
}

#[test]
fn values_that_are_not_rational_are_not_approximated() {
    let evaluator = Evaluator::new();
    assert_eq!(
        evaluator.value(&meaning(r"\sqrt{2}")),
        Err(EvaluationError::Irrational)
    );
    assert_eq!(
        evaluator.value(&meaning(r"2\pi")),
        Err(EvaluationError::Irrational)
    );
    assert_eq!(analyse(r"\sqrt{2}").value(), None);
}

#[test]
fn division_by_zero_is_a_diagnostic() {
    let analysis = analyse(r"\frac{1}{3 - 3}");
    assert_eq!(analysis.value(), None);
    assert!(matches!(
        analysis.diagnostics(),
        [MathDiagnostic::DivisionByZero { .. }]
    ));
}

#[test]
fn closed_statements_have_truth() {
    let cases = [
        ("1 + 1 = 2", true),
        (r"\frac{1}{3} < 0.34", true),
        (r"2^{10} \le 1000", false),
        ("1 < 2 < 3", true),
        ("1 < 3 < 2", false),
        (r"3 \ne 3", false),
        (r"1 = 1 \Rightarrow 2 = 3", false),
        (
            r"\sum_{i=1}^{4} i^3 = \left( \sum_{i=1}^{4} i \right)^2",
            true,
        ),
    ];
    for (source, truth) in cases {
        assert_eq!(analyse(source).truth(), Some(truth), "{source}");
    }
}

#[test]
fn evaluation_with_values_given() {
    let quadratic = meaning("x^2 - 5x + 6");
    let at = |x: i128| {
        Evaluator::new()
            .with(Variable::new("x"), integer(x))
            .value(&quadratic)
    };
    assert_eq!(at(2), Ok(integer(0)));
    assert_eq!(at(3), Ok(integer(0)));
    assert_eq!(at(0), Ok(integer(6)));
    assert_eq!(
        Evaluator::new().value(&quadratic),
        Err(EvaluationError::Unbound(Variable::new("x")))
    );
    let piecewise = meaning(r"\begin{cases} -x & x < 0 \\ x & x \ge 0 \end{cases}");
    let at = |x: i128| {
        Evaluator::new()
            .with(Variable::new("x"), integer(x))
            .value(&piecewise)
    };
    assert_eq!(at(-4), Ok(integer(4)));
    assert_eq!(at(4), Ok(integer(4)));
}

#[test]
fn polynomial_identities() {
    let cases = [
        ("(x+1)^2 = x^2 + 2x + 1", PolynomialIdentity::Holds),
        ("(a+b)(a-b) = a^2 - b^2", PolynomialIdentity::Holds),
        (
            "(x+y)^3 = x^3 + 3x^2 y + 3x y^2 + y^3",
            PolynomialIdentity::Holds,
        ),
        (r"\frac{x}{2} + \frac{x}{2} = x", PolynomialIdentity::Holds),
        ("x + 1 = x", PolynomialIdentity::Contradiction),
        (
            "x^2 = 4",
            PolynomialIdentity::Condition {
                unknowns: vec![Variable::new("x")],
                degree: 2,
            },
        ),
        (
            "2x + 3y = 7",
            PolynomialIdentity::Condition {
                unknowns: vec![Variable::new("x"), Variable::new("y")],
                degree: 1,
            },
        ),
    ];
    for (source, identity) in cases {
        assert_eq!(analyse(source).identity(), Some(&identity), "{source}");
    }
    // Not a polynomial equation.
    assert_eq!(analyse(r"\sin x = 0").identity(), None);
    assert_eq!(analyse("x < 1").identity(), None);
}

#[test]
fn polynomials_print_in_normal_form() {
    let polynomial = |source| Polynomial::from_expression(&meaning(source)).expect("a polynomial");
    assert_eq!(polynomial("(x-1)^3").to_string(), "x^3 - 3*x^2 + 3*x - 1");
    assert_eq!(polynomial("(x+y)^2").to_string(), "x^2 + 2*x*y + y^2");
    assert_eq!(polynomial(r"\frac{1}{2}x - x").to_string(), "-1/2*x");
    assert_eq!(polynomial("x - x").to_string(), "0");
    assert_eq!(polynomial("(x+1)^2").degree(), 2);
    assert!(Polynomial::from_expression(&meaning("x^{-1}")).is_none());
    assert!(Polynomial::from_expression(&meaning(r"\frac{1}{x}")).is_none());
}

#[test]
fn unreadable_parts_are_diagnosed_not_evaluated() {
    let analysis = analyse(r"1 + \unknowncommand");
    assert_eq!(analysis.value(), None);
    assert!(
        analysis
            .diagnostics()
            .iter()
            .any(|diagnostic| matches!(diagnostic, MathDiagnostic::Unreadable { .. }))
    );
}

#[test]
fn every_notation_analyses_alike() {
    let unicode = UnicodeMathReader::parse("(x+1)² = x² + 2x + 1").unwrap();
    let ascii = AsciiMathReader::parse("(x+1)^2 = x^2 + 2x + 1").unwrap();
    for tree in [unicode, ascii] {
        let meaning = Interpretation::of(&tree, &Conventions::default());
        assert_eq!(
            FormulaAnalysis::of(meaning.expression()).identity(),
            Some(&PolynomialIdentity::Holds)
        );
    }
}

#[test]
fn analyses_round_trip_through_json() {
    let analysis = analyse(r"\sum_{i=1}^{n} i = \frac{n(n+1)}{2}");
    let json = serde_json::to_string(&analysis).unwrap();
    let back: FormulaAnalysis = serde_json::from_str(&json).unwrap();
    assert_eq!(back, analysis);
}

#[test]
fn evaluation_is_bounded() {
    let nested = meaning(r"\sum_{i=1}^{1000} \sum_{j=1}^{1000} j");
    assert_eq!(
        Evaluator::new().value(&nested),
        Err(EvaluationError::TooManyTerms)
    );
    assert_eq!(
        Evaluator::new().value(&meaning("2^{100000}")),
        Err(EvaluationError::Overflow)
    );
    assert_eq!(
        Evaluator::new().value(&meaning("100!")),
        Err(EvaluationError::Overflow)
    );
}

proptest::proptest! {
    #[test]
    fn any_formula_can_be_analysed(source in r"[a-z0-9+\-*/=<>()\[\]{}|^_!,.\\ ]{0,40}") {
        if let Ok(tree) = LatexReader::parse(&source) {
            let meaning = Interpretation::of(&tree, &Conventions::default());
            let _ = FormulaAnalysis::of(meaning.expression());
        }
    }
}

#[test]
fn large_exact_roots_and_binomials_are_found() {
    let evaluator = Evaluator::new();
    let root = 1_000_000_000_000_001_000_i128;
    let square = root * root;
    assert_eq!(
        evaluator.value(&meaning(&format!(r"\sqrt{{{square}}}"))),
        Ok(integer(root))
    );
    assert_eq!(
        evaluator.value(&meaning(&format!("{square}^{{1/2}}"))),
        Ok(integer(root))
    );
    assert_eq!(
        evaluator.value(&meaning(&format!(r"\sqrt{{{}}}", square + 1))),
        Err(EvaluationError::Irrational)
    );
    assert_eq!(
        evaluator.value(&meaning(r"\binom{128}{64}")),
        Ok(integer(23_951_146_041_928_082_866_135_587_776_380_551_750))
    );
    assert_eq!(
        evaluator.value(&meaning(r"\binom{10}{3}")),
        Ok(integer(120))
    );
}

#[test]
fn a_closed_division_by_zero_in_an_open_formula_is_noted() {
    let analysis = analyse(r"x + \frac{1}{0}");
    assert!(
        analysis
            .diagnostics()
            .iter()
            .any(|diagnostic| matches!(diagnostic, MathDiagnostic::DivisionByZero { .. }))
    );
    assert!(analyse(r"\frac{1}{x}").diagnostics().is_empty());
    assert!(analyse(r"x + \frac{1}{2 - 2}").diagnostics().len() == 1);
    // A piece that is never taken is not evaluated, so it is not undefined.
    let unreachable = r"x + \begin{cases} \frac{1}{0} & 0 = 1 \\ 1 & \text{otherwise} \end{cases}";
    assert!(analyse(unreachable).diagnostics().is_empty());
    let after_true = r"x + \begin{cases} 1 & 0 = 0 \\ \frac{1}{0} & \text{otherwise} \end{cases}";
    assert!(analyse(after_true).diagnostics().is_empty());
    let open = r"x + \begin{cases} \frac{1}{0} & x > 0 \\ 1 & \text{otherwise} \end{cases}";
    assert_eq!(analyse(open).diagnostics().len(), 1);
    // Nor is what a settled conjunction or disjunction never reaches.
    assert!(
        analyse(r"x > 0 \land (0 = 1 \land \frac{1}{0} = 1)")
            .diagnostics()
            .is_empty()
    );
    assert!(
        analyse(r"x > 0 \land (0 = 0 \lor \frac{1}{0} = 1)")
            .diagnostics()
            .is_empty()
    );
    assert_eq!(
        analyse(r"x > 0 \land (0 = 0 \land \frac{1}{0} = 1)")
            .diagnostics()
            .len(),
        1
    );
}

#[test]
fn the_smallest_coefficient_prints_one_sign() {
    let polynomial = Polynomial::constant(integer(i128::MIN));
    assert_eq!(polynomial.to_string(), i128::MIN.to_string());
}

# uast-math

Mathematical notation in the UAST, in two layers.

**Layout.** A formula written in LaTeX, AsciiMath, plain Unicode, UnicodeMath
or Presentation MathML is read into one lossless tree in the `math` dialect
(dialect id 26, node kinds `uast_core::MathNode`, modelled on Presentation
MathML): a `Fraction` is a `Fraction` whichever spelling made it. The root's
`language` names the notation (`code:latex`, `code:asciimath`,
`code:unicodemath`, `code:mathml`) and its body is a `Formula`. Every byte of
the source is in exactly one leaf, and the commands, braces and tags that build
a structure are `Token` children of it. A leaf's `value` is the symbol meant,
not its spelling: `\alpha`, `alpha`, `α` and `&alpha;` are all `α`, and a
mathematical alphanumeric such as `ℝ` is the letter `R` with variant
`double-struck`. `Tree::check` enforces the dialect's production rules.

**Meaning.** An `Interpretation` reads a layout tree into a `MathExpression`
in the shape of OpenMath: numbers (exact rationals), variables, symbols from
content dictionaries, applications and bindings, which point back by `NodeId`
to the layout they were read from. Notation that has more than one reading
(`f(x)`, `x⁻¹`, `(a, b)`, `|x|`) is recorded as an `Ambiguity` with the
reading taken and the readings rejected, and `Conventions` let a caller settle
what the formula alone cannot. A meaning can then be analysed, evaluated
exactly, and exchanged as Content MathML or OpenMath.

This crate builds on [uast-core](https://crates.io/crates/uast-core) (the
`math` dialect, `Rational`), [uast-xml](https://crates.io/crates/uast-xml) (for
MathML and OpenMath) and
[uast-natural-language](https://crates.io/crates/uast-natural-language) (for
formulas found in prose). [uast-model](https://crates.io/crates/uast-model)
uses it to read the MathML equations of SBML and CellML.

## Readers

Every reader is total: input that is not the notation (an unknown command, a
stray `}`, a missing argument, an element MathML does not define, XML that is
not well-formed) becomes an `Error` node over its span, and the rest of the
formula is still read. `parse` fails only if the tree itself cannot be built.

- `LatexReader`: math mode as `amsmath` writes it — groups, scripts and
  primes, `\frac` and `\binom`, `\sqrt[n]`, `\left…\middle…\right` and sized
  delimiters, the matrix, `cases`, `aligned` and `array` environments, big
  operators and `\limits`, `\operatorname`, font commands, accents,
  `\overset`, `\text`, spacing, `\not`, and the commonly used plain TeX,
  LaTeX, `amsmath` and `amssymb` symbols of `LatexSymbol`. `$…$`, `$$…$$`,
  `\(…\)` and `\[…\]` are tokens and decide `display`.
- `AsciiMathReader`: AsciiMath as asciimath.org defines it, its symbol table
  matched longest first (`<=` is `≤`, `sinx` is `sin x`), matrices written as
  bracketed rows, and `abs`, `norm`, `floor` and `ceil` as fences.
- `UnicodeMathReader`: plain Unicode as it appears in prose and comments
  (`x² + y² = 1`, `∀ε>0 ∃δ>0`) and UnicodeMath, the linear format of Unicode
  Technical Note 28 (`a/b`, `x^(n+1)`, `∑_(i=1)^n`, `■(a&b@c&d)`), one reader
  for both.
- `MathmlReader`: Presentation MathML through `uast-xml`, with MathML's named
  entities (`&InvisibleTimes;`) resolved. Tags, comments and whitespace
  between elements are tokens.
- `OperatorDictionary`: the class of each operator character (TeX's atom
  classes from Unicode's `MathClass` and MathML's operator dictionary), and the
  negated form of a relation.

## Meaning and analysis

- `MathSymbol`: what `+`, `≤`, `∈`, `sin` or `∑` means, each named by its
  OpenMath content dictionary and symbol (`arith1.plus`, `relation1.leq`,
  `set1.in`) from `arith1`, `relation1`, `logic1`, `quant1`, `set1`,
  `setname1`, `nums1`, `transc1`, `calculus1`, `limit1`, `linalg1`,
  `linalg2`, `interval1`, `integer1`, `integer2`, `rounding1`, `minmax1`,
  `piece1`, `fns1`, `list1`, `combinat1` and `complex1`. Symbols the standard
  dictionaries lack (`±`, `≡`, `∝`) are in the dictionary `uast1`.
- `Interpretation`: the meaning of a formula and its ambiguities. A relation
  chain `a < b ≤ c` is the conjunction of its links, a big operator with
  limits binds its index, an integral binds the variable its `d` names, and
  `{x ∈ S ∣ P}` binds `x`.
- `FormulaAnalysis`: the `StatementKind` (expression, equation, inequality,
  definition, membership, logical, system), the free variables, the bound
  variables with their binders, the exact value or truth of a closed formula,
  whether a polynomial equation holds identically (`PolynomialIdentity`), and
  `MathDiagnostic`s (unreadable parts, division by zero, shadowed and
  free-and-bound variables).
- `Evaluator`: exact evaluation over the rationals with values given to
  variables: arithmetic, powers, exact roots, absolute value, floor and
  ceiling, factorial, binomials, gcd, lcm, min, max, remainder, sums and
  products over integer ranges, piecewise definitions, relations and logic. A
  value that is not rational (`√2`, `π`) is `EvaluationError::Irrational`,
  never an approximation, and an evaluation past 100,000 terms of sums and
  products is `EvaluationError::TooManyTerms`.
- `Polynomial`: the normal form over the rationals that decides identities,
  so `(x+1)^2` and `x^2 + 2x + 1` read to equal values.

## Interchange and prose

- `ContentMathmlWriter` writes Strict Content MathML (MathML 3, chapter 4);
  `OpenMathWriter` writes OpenMath 2 objects in the XML encoding.
- `ContentMathmlReader` reads Strict Content MathML and the pragmatic markup
  SBML, CellML and most tools write, rewritten into Strict form as MathML 3
  §4.6 says; `read_element` reads an element of a document already parsed.
  `OpenMathReader` reads OpenMath 2 XML. Both are total: an unreadable part is
  an error inside the meaning.
- `FormulaEmbedder` is an `Embedder` for `DiscourseParser::parse_embedding`:
  formulas between TeX delimiters, and runs of plain Unicode math, become
  embedded `math` subtrees of a sentence. As in Pandoc, `$5 and $10` stays
  words.

## Usage

```toml
[dependencies]
uast-math = "0.1"
uast-core = "0.1"
```

One statement in three notations has one meaning:

```rust
use uast_core::MathNode;
use uast_math::{
    AsciiMathReader, Conventions, FormulaAnalysis, Interpretation, LatexReader,
    StatementKind, UnicodeMathReader, Variable,
};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let conventions = Conventions::default();
let trees = [
    LatexReader::parse(r"x^2 + 1 \geq 2x")?,
    AsciiMathReader::parse("x^2 + 1 >= 2x")?,
    UnicodeMathReader::parse("x² + 1 ≥ 2x")?,
];
for tree in &trees {
    let formula = tree.body().expect("a root holds a formula");
    let kind = MathNode::from_type(tree.node(formula).node_type);
    assert_eq!(kind, Some(MathNode::Formula));
}

let meanings: Vec<String> = trees
    .iter()
    .map(|tree| Interpretation::of(tree, &conventions).expression().to_string())
    .collect();
let expected = "geq(plus(power(x, 2), 1), times(2, x))";
assert!(meanings.iter().all(|meaning| meaning == expected));

let meaning = Interpretation::of(&trees[0], &conventions);
let analysis = FormulaAnalysis::of(meaning.expression());
assert_eq!(analysis.kind(), StatementKind::Inequality);
assert_eq!(analysis.free_variables(), [Variable::new("x")]);
# Ok(())
# }
```

Exact evaluation, and an identity decided:

```rust
use uast_core::Rational;
use uast_math::{
    Conventions, Evaluator, FormulaAnalysis, Interpretation, LatexReader,
    PolynomialIdentity, Variable,
};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let conventions = Conventions::default();

let sum = LatexReader::parse(r"\sum_{i=1}^{n} i^2")?;
let meaning = Interpretation::of(&sum, &conventions);
let evaluator = Evaluator::new().with(Variable::new("n"), Rational::from_integer(10));
assert_eq!(evaluator.value(meaning.expression()), Ok(Rational::from_integer(385)));

let square = LatexReader::parse("(x+1)^2 = x^2 + 2x + 1")?;
let meaning = Interpretation::of(&square, &conventions);
let analysis = FormulaAnalysis::of(meaning.expression());
assert_eq!(analysis.identity(), Some(&PolynomialIdentity::Holds));
# Ok(())
# }
```

## Through `uast-grammar`

The `math` feature of [uast-grammar](https://crates.io/crates/uast-grammar) is
on by default and re-exports the readers, writers, meaning and analysis types
at the root: `uast_grammar::LatexReader`, `uast_grammar::Interpretation`,
`uast_grammar::FormulaAnalysis`, `uast_grammar::MathExpression`, and so on.
`MathNode` and the dialect's other enums are not re-exported by the facade;
they are in `uast-core`.

## License

MIT. See [LICENSE](LICENSE).

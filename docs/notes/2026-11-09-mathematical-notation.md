# Mathematical notation: gaps and a plan to read formulas and say what they mean

*2026-11-09. Erica asked for the UAST to read mathematical formulas and
equations and to produce semantics about them. This note audits what the UAST
can say about a formula today, decides the shape formula trees and their
meaning take, and orders the work into pull requests the way the
language-coverage plan ([2026-11-06](2026-11-06-language-coverage-gaps.md)) and
the network-protocol plan did.*

"Every notation" is not a closed set, so the note asks a question that can be
answered: **for a formula written in any of the notations people actually
type — LaTeX, MathML, AsciiMath, and plain Unicode as it appears in prose — can
the UAST hold it without loss, show its structure (fractions, scripts,
radicals, matrices, big operators), and say what it means: which operators
apply to what, which variables are bound and which are free, what kind of
statement it is, and whether it holds?**

## What the UAST can say about a formula today

Almost nothing.

| Question | Today | Why |
|---|---|---|
| Name a notation | **Partly.** `code:latex`, `code:tex`, `code:asciimath`, `code:mathml`, `code:mathematica`, `code:typst` parse | `GrammarName::LISTED` has them as names only; `openmath` and `unicodemath` are missing |
| Read a formula | **No** | no parser for any notation; LaTeX would only reach the spine as tree-sitter `Group` roles of a whole document |
| Hold a formula in prose | As flat tokens | `DiscourseParser` (#44) keeps `x²+y² ∀x∈ℝ` lossless, but as `word` and `symbol` tokens with no structure; `$…$` is three symbol tokens and a word |
| Show structure | **No** | no node kind for a fraction, a script, a radical, a fence, a matrix or a big operator |
| Say what a symbol means | **No** | `CharacterCategory` knows `∈` is a symbol, not that it is set membership |
| Say what a formula means | **No** | `uast-semantic` types scalar *programs* (Python-like `BinaryOp`, `Expression`): no binding, no sets, no relations chains, no exact rationals, no notion of an equation |
| Interchange | **No** | neither Content MathML nor OpenMath is read or written |

What is ready: D1 names artificial languages and their versions, D6 lets any
node open an embedded language (exactly what `$x^2$` inside a sentence is), and
the spine's `Token` kinds already make every reader lossless by construction.

## Gaps

### M-G1. No vocabulary for mathematical layout (blocker)

A formula's *layout* is a tree before it means anything: `\frac{a}{b}`,
`a/b` in UnicodeMath, `<mfrac>` in MathML and `frac(a)(b)` in AsciiMath are
four spellings of one fraction node. The core has no such node, and `Group`
roles would leave every consumer to agree on role strings, which AGENTS.md
rules out for a closed set. Presentation MathML's element set is the de facto
common model every notation maps onto (it is what LaTeX, UnicodeMath and
AsciiMath converters target), so it is the right vocabulary to adopt.

### M-G2. No reader for any notation

The four that matter, by how much text is written in them: **LaTeX** math mode
(papers, StackExchange, Wikipedia, every LLM transcript), **plain Unicode** as
it appears in prose and code comments (`x² + y² = 1`, `∀ε>0 ∃δ>0`), **MathML**
(the web, EPUB, Word's export, Wikipedia's rendering) and **AsciiMath**
(teaching tools, MathJax input). UnicodeMath (Word's linear format, Unicode
Technical Note 28) is plain Unicode with a few extra operators and comes almost
free with it.

### M-G3. No meaning: application, binding and symbol identity

Layout does not say what `f(x+1)` is (an application, or `f` times `x+1`), what
`∑_{i=1}^n i²` binds, or that `≤` is the same relation as `\leq` and `&le;`.
The established model for meaning is **OpenMath / Content MathML**: an
expression is a number, a variable, a *symbol* drawn from a content dictionary
(`arith1.plus`, `relation1.eq`, `set1.in`, `quant1.forall`), an *application*
of a head to arguments, or a *binding* of variables over a body. The UAST
should adopt that model rather than invent one, so that its output is
exchangeable.

### M-G4. Notation is ambiguous, and the ambiguity is a fact

`f(x)`, `sin x`, `xy`, `|x|`, `x'`, `f^{-1}`, `\sin^2 x`, `dx`, `(a,b)` each have
two or more readings that only convention or context decides. A reader that
silently picks one hides an error in the very cases a consumer most needs to
check. The content layer must record each decision it made and the
alternatives it rejected (`Ambiguity` with ranked readings, like
`LanguageHypothesis`), and let a caller supply conventions (which names are
functions, whether juxtaposition of letters is a product or a name).

### M-G5. No analysis

The questions people ask about a formula are: what are its free and bound
variables; is it an equation, an inequality, a definition (`:=`, `≝`), a
membership claim or a bare expression; is it well formed (arity, a binder with
no body, an unmatched fence); what is its value when it is closed; and does it
hold — identically, for some values, or never. None of these has a type or an
implementation.

### M-G6. No interchange

Content MathML and OpenMath (XML) are how computer algebra systems, proof
assistants and digital libraries exchange meaning. Reading them gives the
content layer a second source; writing them lets every reader above export.

### M-G7. Formulas in prose stay flat

`DiscourseParser` keeps a formula inside a sentence as flat tokens. TeX
delimiters (`$…$`, `$$…$$`, `\(…\)`, `\[…\]`) and runs of plain Unicode math
should become embedded formula subtrees through D6, so a sentence that states
an equation carries the equation.

### M-G8. Later

Handwriting and images of formulas (needs a recognizer; the tree is ready for
its output), proof and theorem structure (`theorem`, `proof`, `lemma`
environments), commutative diagrams, physical quantities and units, and
notation-specific CAS languages (Mathematica, Maple) beyond their names.

## Design

### Two layers, one per question

1. **Layout** is a spine tree in a new **`math` dialect** (one registry id,
   taken at merge time per the coordination rule below). It is lossless: every
   byte of the source is in exactly one `Token`, and the tree's spans say where
   each fraction, script and operator was written. The root's `language` names
   the notation (`code:latex`, `code:asciimath`, `code:mathml`,
   `code:unicodemath`), and the body is a `math` `Formula`, the way a GGUF tree's
   body is a `gguf` node. One vocabulary, four notations: a consumer that walks
   `math` nodes never needs to know which notation it came from.
2. **Meaning** is a typed value, not a spine tree: `MathExpression` in a new
   crate `uast-math`, modelled on OpenMath, produced from a layout tree and
   pointing back into it by `NodeId`, the way `DependencyAnalysis` (#53) is a
   layer over a `Discourse` tree. Meaning is not lossless and should not
   pretend to be, so it does not live in the spine.

### The `math` dialect (layout)

Kinds follow Presentation MathML 4 Core, folding elements that differ only by
attribute:

| Kind | Children | MathML | What it is |
|---|---|---|---|
| `Formula` | `Row`-content | `math` | One formula; attribute `display`: `inline` \| `block` |
| `Row` | any* | `mrow` | A horizontal group (braces in LaTeX, parentheses in AsciiMath) |
| `Identifier` | leaf | `mi` | A variable or function name; `value`, `variant` |
| `Number` | leaf | `mn` | A numeral; `value` |
| `Operator` | leaf | `mo` | An operator, fence, separator or relation; `value`, `form`, `class` |
| `Text` | leaf | `mtext` | Prose inside a formula (`\text{if}`) |
| `Space` | leaf | `mspace` | Explicit space (`\quad`, `\,`); `width` in mu |
| `Fraction` | 2 | `mfrac` | Numerator, denominator; `line`: `bar` \| `none` (binomials) |
| `Radical` | 1–2 | `msqrt`/`mroot` | Radicand, optional index |
| `Script` | 2–3 | `msub`/`msup`/`msubsup` | Base and scripts; `position`: `sub` \| `sup` \| `subsup` |
| `UnderOver` | 2–3 | `munder`/`mover`/`munderover` | Limits and accents; `accent` (bool) |
| `Prescript` | 3+ | `mmultiscripts` | Tensor and isotope scripts |
| `Fenced` | 1 | `mrow` + fences | Content between a matched open and close fence; `open`, `close` |
| `Table` | `TableRow`* | `mtable` | Matrices, `cases`, aligned equations; `kind` |
| `TableRow` | `TableCell`* | `mtr` | |
| `TableCell` | `Row`-content | `mtd` | |
| `Styled` | 1 | `mstyle` | `\mathbf{…}` and kin over a group; `variant` |

Rules that keep it honest:

- **Leaves carry the symbol meant, not the spelling.** `\alpha`, `α`, `&alpha;`
  and `alpha` (AsciiMath) are all `Identifier { value: "α" }`; the spelling is
  the span. Mathematical alphanumerics (`𝑥`, `ℝ`, `𝐯`) fold to their base
  letter plus a `variant` (`italic`, `double-struck`, `bold`), which is what
  they mean. The fact is not stored twice: the span is how it was written, the
  value is which symbol it is.
- **Closed sets are types.** `MathVariant`, `OperatorForm` (prefix, infix,
  postfix), `OperatorClass` (relation, binary, large, fence, separator,
  punctuation, accent, ordinary) and `TableKind` are enums with names, as
  AGENTS.md requires.
- **Syntax is tokens.** `\frac`, `{`, `}`, `^`, `<mfrac>` tags are `Token`
  children of the node they build (kind `symbol` or `other`), so concatenation
  of leaves is the source.
- **An operator dictionary is data.** One table maps each operator character to
  its class, default form and precedence (MathML's operator dictionary, Unicode
  `MathClass`), and each LaTeX command and AsciiMath name to the character it
  writes. Readers share it.

### Readers (`uast-math`)

Hand-written recursive descent, one module per notation, all emitting the same
dialect. The crates surveyed (`latex2mathml`, `pulldown-latex`, `mathml-core`
writers) render to strings or events without byte spans for every token, so
none can give a lossless tree; the dictionary data is the reusable part, and it
is taken from the published tables (MathML operator dictionary, Unicode
`MathClass`, the AsciiMath symbol table, `unicode-math`'s command list).

- **LaTeX**: math mode as amsmath writes it — groups, scripts, `\frac`/`\dfrac`/
  `\binom`, `\sqrt[n]`, `\left…\right` and sized fences, `\begin{…}` for
  `matrix`/`pmatrix`/`bmatrix`/`vmatrix`/`cases`/`aligned`/`array`, big
  operators with `\limits`, `\operatorname`, font commands, accents,
  `\text`, spacing, and the symbol commands. Unknown commands become `Error`
  over their span rather than failing the formula.
- **Plain Unicode and UnicodeMath**: superscript and subscript digits (`x²`,
  `a₀`, `x⁻¹`), `√`, `∑`, `∫`, fences, and UnicodeMath's linear forms
  (`a/b`, `x^2`, `∑_(i=1)^n`, `■(…)`).
- **AsciiMath**: the published grammar and symbol table.
- **Presentation MathML**: an XML reader with byte positions (`quick-xml`),
  entities resolved, tags as tokens.

### Meaning (`uast-math`)

```text
MathExpression = Number(ExactNumber)                 // integers, rationals, decimals; no floats
               | Variable(name, variant)
               | Symbol(MathSymbol)                  // a content-dictionary symbol
               | Apply(head, arguments)
               | Bind(binder, variables, body)       // ∑ ∏ ∫ ∀ ∃ λ lim, set-builder
               | Error(message)
```

`MathSymbol` is an enum whose every variant names its OpenMath content
dictionary and symbol (`arith1.plus`, `relation1.leq`, `set1.in`,
`logic1.implies`, `quant1.forall`, `calculus1.int`, `limit1.limit`,
`setname1.R`, `nums1.pi`, `transc1.sin`, `linalg2.matrix`, …), so the identity
of `≤` is a type, read from and written to the standard name. Every expression
carries the `NodeId` of the layout node it came from.

Lowering from layout to meaning is a Pratt parser over each `Row` driven by
the operator dictionary, plus rules for the structures: a `Fraction` divides,
a superscript powers (or inverts, transposes, primes, by its content), a
subscript indexes, a big operator with limits binds its index variable, an
integral binds the variable its `d` names, a relation chain `a < b ≤ c` is the
conjunction of its links, `{x ∈ S ∣ P}` is set-builder binding. Every choice
between readings is an `Ambiguity` with the reading taken and those rejected,
and a `Conventions` value lets the caller say which identifiers are functions
and whether `xy` is a product.

### Analysis

`FormulaAnalysis` answers the M-G5 questions: free and bound variables (with
the binder that binds each), the statement kind (`Expression`, `Equation`,
`Inequality`, `Definition`, `Membership`, `Logical`, `System` for a `cases` or
aligned block), diagnostics, exact evaluation of closed expressions over the
rationals, and a polynomial normal form over the rationals that decides
whether a polynomial equation holds identically (`(x+1)² = x² + 2x + 1`), and
names its unknowns and degree when it does not.

## Coordination

The CPU/GPU instruction-set thread takes dialect id 25 (`machine`) and the
network-protocol thread takes the next one (`wire`). Ids are taken at merge
time by whoever merges later, so this note does not fix the `math` id; the
`math` PR rebases onto whatever has merged and takes the next free one. Both
other threads add rows to `GrammarName::LISTED`, `DialectId` and the registry
table, so every PR here touches those files in small, sorted hunks.

The physical-models thread owns quantities and units (`Dimension`, `Unit`,
`Quantity`, an exact `Decimal`), and its formats (CellML, SBML, FMI, Modelica)
carry their equations as embedded `code:mathml` or as `MathExpression`. Two
pieces are shared rather than duplicated: an exact `Rational` in `uast-core`
that the meaning layer computes with, added by whichever thread needs it first,
and a `uast-xml` crate with byte spans for every tag, attribute, text run and
entity, which that thread builds and the MathML reader (M4) uses. If `uast-xml`
has not landed when M4 comes up, M5 and M6 go first.

## Proposed order

1. **M0** this note, and the names `code:openmath` and `code:unicodemath`.
2. **M1** the `math` dialect (`MathNode`, `MathVariant`, `OperatorForm`,
   `OperatorClass`, `ScriptPosition`, `LimitPosition`, `TableKind`,
   `MathDisplay`), its registry row and its production rules.
3. **M2** the `uast-math` crate: the operator dictionary and symbol tables,
   and the LaTeX reader.
4. **M3** the plain Unicode / UnicodeMath reader and the AsciiMath reader.
5. **M4** the Presentation MathML reader.
6. **M5** the meaning layer: `MathExpression`, `MathSymbol`, lowering,
   `Ambiguity` and `Conventions`.
7. **M6** analysis: variables, statement kinds, diagnostics, exact evaluation,
   polynomial identity.
8. **M7** interchange: read and write Content MathML and OpenMath XML.
9. **M8** formulas in prose: TeX delimiters and Unicode math runs in the
   `Discourse` tree become embedded `math` subtrees.

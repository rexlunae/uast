//! The symbols of a formula's meaning, named as OpenMath names them.

use serde::{Deserialize, Serialize};
use std::fmt;

use crate::ContentDictionary;

/// A symbol of mathematics: what `+`, `≤`, `∈`, `sin` or `∑` means.
///
/// Every symbol is named by an OpenMath content dictionary and a name within
/// it (`arith1.plus`, `relation1.leq`, `set1.in`), so a meaning is exchangeable
/// with Content MathML and OpenMath, and the identity of `≤` is a type rather
/// than a character. Symbols the standard dictionaries do not define (`±`,
/// `≡`, `∝`, a subscript as an index) are in the dictionary `uast1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum MathSymbol {
    /// Addition.
    Plus,
    /// Subtraction.
    Minus,
    /// Negation.
    UnaryMinus,
    /// Multiplication.
    Times,
    /// Division.
    Divide,
    /// Exponentiation.
    Power,
    /// The n-th root: `root(x, n)`.
    Root,
    /// Absolute value.
    Abs,
    /// A sum over a domain of a function: `sum(domain, λi. body)`.
    Sum,
    /// A product over a domain of a function.
    Product,
    /// Greatest common divisor.
    Gcd,
    /// Least common multiple.
    Lcm,
    /// `±`, both signs.
    PlusMinus,
    /// `∓`.
    MinusPlus,
    /// Equality.
    Eq,
    /// Inequality, `≠`.
    Neq,
    /// Less than.
    Lt,
    /// Greater than.
    Gt,
    /// Less than or equal.
    Leq,
    /// Greater than or equal.
    Geq,
    /// Approximately equal.
    Approx,
    /// `≡`: identically equal, or congruent modulo something.
    Identical,
    /// `∼`.
    Similar,
    /// `≅`.
    Congruent,
    /// `∝`.
    Proportional,
    /// A definition: `≔`, `:=`, `≝`, `≜`.
    Defined,
    /// `≪`.
    MuchLess,
    /// `≫`.
    MuchGreater,
    /// Divisibility, `∣`.
    Divides,
    /// `∤`.
    NotDivides,
    /// A rightward arrow: tends to, maps between sets, or implies.
    Arrow,
    /// `↦`.
    MapsTo,
    /// Conjunction.
    And,
    /// Disjunction.
    Or,
    /// Negation.
    Not,
    /// Implication.
    Implies,
    /// Logical equivalence, `⇔`.
    Equivalent,
    /// Exclusive or.
    Xor,
    /// Truth.
    True,
    /// Falsity.
    False,
    /// Universal quantification.
    Forall,
    /// Existential quantification.
    Exists,
    /// Membership.
    In,
    /// Non-membership.
    NotIn,
    /// Subset or equal, `⊆`.
    Subset,
    /// Proper subset, `⊂`.
    ProperSubset,
    /// Not a subset, `⊈`.
    NotSubset,
    /// Not a proper subset, `⊄`.
    NotProperSubset,
    /// Superset or equal, `⊇`.
    Superset,
    /// Proper superset, `⊃`.
    ProperSuperset,
    /// Union.
    Union,
    /// Intersection.
    Intersect,
    /// Set difference.
    SetDiff,
    /// The empty set.
    EmptySet,
    /// A set given by its elements.
    Set,
    /// The elements of a set satisfying a predicate: `suchthat(set, λx. P)`.
    SuchThat,
    /// The image of a set under a function: `map(λx. f, set)`.
    Map,
    /// The set of values satisfying a predicate when no set to draw them
    /// from is stated: `set_of[x](P)`, a binder.
    SetOf,
    /// Cartesian product.
    CartesianProduct,
    /// Cardinality.
    Size,
    /// The natural numbers.
    Naturals,
    /// The integers.
    Integers,
    /// The rational numbers.
    Rationals,
    /// The real numbers.
    Reals,
    /// The complex numbers.
    Complexes,
    /// The prime numbers.
    Primes,
    /// The open interval `(a, b)`.
    IntervalOo,
    /// The interval `(a, b]`.
    IntervalOc,
    /// The interval `[a, b)`.
    IntervalCo,
    /// The closed interval `[a, b]`.
    IntervalCc,
    /// The integers from one bound to another.
    IntegerInterval,
    /// π.
    Pi,
    /// Euler's number.
    E,
    /// The imaginary unit.
    I,
    /// Infinity.
    Infinity,
    /// Sine.
    Sin,
    /// Cosine.
    Cos,
    /// Tangent.
    Tan,
    /// Cotangent.
    Cot,
    /// Secant.
    Sec,
    /// Cosecant.
    Csc,
    /// Inverse sine.
    Arcsin,
    /// Inverse cosine.
    Arccos,
    /// Inverse tangent.
    Arctan,
    /// Inverse cotangent.
    Arccot,
    /// Inverse secant.
    Arcsec,
    /// Inverse cosecant.
    Arccsc,
    /// Hyperbolic sine.
    Sinh,
    /// Hyperbolic cosine.
    Cosh,
    /// Hyperbolic tangent.
    Tanh,
    /// Hyperbolic cotangent.
    Coth,
    /// Hyperbolic secant.
    Sech,
    /// Hyperbolic cosecant.
    Csch,
    /// The exponential function.
    Exp,
    /// The natural logarithm.
    Ln,
    /// The logarithm to a base: `log(base, x)`.
    Log,
    /// The derivative of a function of one variable.
    Diff,
    /// A partial derivative.
    PartialDiff,
    /// A mixed partial derivative: `partialdiffdegree(orders, total, λx y. f)`,
    /// the orders a list in the order of the variables.
    PartialDiffDegree,
    /// An antiderivative.
    Int,
    /// A definite integral over a domain.
    DefInt,
    /// A limit: `limit(point, approach, λx. body)`.
    Limit,
    /// Approach from both sides.
    BothSides,
    /// Approach from above.
    Above,
    /// Approach from below.
    Below,
    /// Function abstraction.
    Lambda,
    /// Function composition.
    Compose,
    /// The inverse of a function.
    Inverse,
    /// A matrix of rows.
    Matrix,
    /// One row of a matrix.
    MatrixRow,
    /// A vector.
    Vector,
    /// Determinant.
    Determinant,
    /// Transpose.
    Transpose,
    /// Dot product.
    ScalarProduct,
    /// Cross product.
    VectorProduct,
    /// Factorial.
    Factorial,
    /// The remainder of a division, `mod`.
    Remainder,
    /// Floor.
    Floor,
    /// Ceiling.
    Ceiling,
    /// Complex conjugate.
    Conjugate,
    /// Binomial coefficient.
    Binomial,
    /// Minimum.
    Min,
    /// Maximum.
    Max,
    /// A piecewise definition.
    Piecewise,
    /// One piece: a value and its condition.
    Piece,
    /// The value where no other piece applies.
    Otherwise,
    /// An ordered tuple or list.
    List,
    /// A list with a function applied to each element: `map(λx. f, list)`.
    ListMap,
    /// The elements of a list satisfying a predicate, in order: `suchthat(list, λx. P)`.
    ListSuchThat,
    /// A norm, `‖x‖`.
    Norm,
    /// An inner product or pairing, `⟨a, b⟩`.
    InnerProduct,
    /// A subscript that indexes its base: `index(a, n)` is `aₙ`.
    Index,
    /// The derivative a prime writes: `f′`.
    Prime,
    /// `∇`.
    Gradient,
    /// `∂` on its own.
    Partial,
    /// The degree of a polynomial, or an angle in degrees.
    Degree,
    /// Dimension.
    Dimension,
    /// Kernel.
    Kernel,
    /// The argument of a complex number.
    Argument,
    /// Sign.
    Sign,
    /// Trace.
    Trace,
    /// Rank.
    Rank,
    /// Supremum.
    Supremum,
    /// Infimum.
    Infimum,
    /// Limit superior.
    LimSup,
    /// Limit inferior.
    LimInf,
    /// Probability, `Pr`.
    Probability,
    /// A system of equations or statements, one per row.
    Equations,
    /// `∴`.
    Therefore,
    /// `∵`.
    Because,
    /// `⊥` as a relation.
    Perpendicular,
    /// `∥` as a relation.
    Parallel,
    /// `⊢`.
    Entails,
    /// `⊨`.
    Models,
    /// `⊗`.
    TensorProduct,
    /// `⊕`.
    DirectSum,
}

impl MathSymbol {
    /// Every symbol.
    pub const ALL: [Self; 156] = [
        Self::Plus,
        Self::Minus,
        Self::UnaryMinus,
        Self::Times,
        Self::Divide,
        Self::Power,
        Self::Root,
        Self::Abs,
        Self::Sum,
        Self::Product,
        Self::Gcd,
        Self::Lcm,
        Self::PlusMinus,
        Self::MinusPlus,
        Self::Eq,
        Self::Neq,
        Self::Lt,
        Self::Gt,
        Self::Leq,
        Self::Geq,
        Self::Approx,
        Self::Identical,
        Self::Similar,
        Self::Congruent,
        Self::Proportional,
        Self::Defined,
        Self::MuchLess,
        Self::MuchGreater,
        Self::Divides,
        Self::NotDivides,
        Self::Arrow,
        Self::MapsTo,
        Self::And,
        Self::Or,
        Self::Not,
        Self::Implies,
        Self::Equivalent,
        Self::Xor,
        Self::True,
        Self::False,
        Self::Forall,
        Self::Exists,
        Self::In,
        Self::NotIn,
        Self::Subset,
        Self::ProperSubset,
        Self::NotSubset,
        Self::NotProperSubset,
        Self::Superset,
        Self::ProperSuperset,
        Self::Union,
        Self::Intersect,
        Self::SetDiff,
        Self::EmptySet,
        Self::Set,
        Self::SuchThat,
        Self::Map,
        Self::SetOf,
        Self::CartesianProduct,
        Self::Size,
        Self::Naturals,
        Self::Integers,
        Self::Rationals,
        Self::Reals,
        Self::Complexes,
        Self::Primes,
        Self::IntervalOo,
        Self::IntervalOc,
        Self::IntervalCo,
        Self::IntervalCc,
        Self::IntegerInterval,
        Self::Pi,
        Self::E,
        Self::I,
        Self::Infinity,
        Self::Sin,
        Self::Cos,
        Self::Tan,
        Self::Cot,
        Self::Sec,
        Self::Csc,
        Self::Arcsin,
        Self::Arccos,
        Self::Arctan,
        Self::Arccot,
        Self::Arcsec,
        Self::Arccsc,
        Self::Sinh,
        Self::Cosh,
        Self::Tanh,
        Self::Coth,
        Self::Sech,
        Self::Csch,
        Self::Exp,
        Self::Ln,
        Self::Log,
        Self::Diff,
        Self::PartialDiff,
        Self::PartialDiffDegree,
        Self::Int,
        Self::DefInt,
        Self::Limit,
        Self::BothSides,
        Self::Above,
        Self::Below,
        Self::Lambda,
        Self::Compose,
        Self::Inverse,
        Self::Matrix,
        Self::MatrixRow,
        Self::Vector,
        Self::Determinant,
        Self::Transpose,
        Self::ScalarProduct,
        Self::VectorProduct,
        Self::Factorial,
        Self::Remainder,
        Self::Floor,
        Self::Ceiling,
        Self::Conjugate,
        Self::Binomial,
        Self::Min,
        Self::Max,
        Self::Piecewise,
        Self::Piece,
        Self::Otherwise,
        Self::List,
        Self::ListMap,
        Self::ListSuchThat,
        Self::Norm,
        Self::InnerProduct,
        Self::Index,
        Self::Prime,
        Self::Gradient,
        Self::Partial,
        Self::Degree,
        Self::Dimension,
        Self::Kernel,
        Self::Argument,
        Self::Sign,
        Self::Trace,
        Self::Rank,
        Self::Supremum,
        Self::Infimum,
        Self::LimSup,
        Self::LimInf,
        Self::Probability,
        Self::Equations,
        Self::Therefore,
        Self::Because,
        Self::Perpendicular,
        Self::Parallel,
        Self::Entails,
        Self::Models,
        Self::TensorProduct,
        Self::DirectSum,
    ];

    /// The content dictionary that defines this symbol.
    pub const fn dictionary(self) -> ContentDictionary {
        match self {
            Self::Plus => ContentDictionary::Arith1,
            Self::Minus => ContentDictionary::Arith1,
            Self::UnaryMinus => ContentDictionary::Arith1,
            Self::Times => ContentDictionary::Arith1,
            Self::Divide => ContentDictionary::Arith1,
            Self::Power => ContentDictionary::Arith1,
            Self::Root => ContentDictionary::Arith1,
            Self::Abs => ContentDictionary::Arith1,
            Self::Sum => ContentDictionary::Arith1,
            Self::Product => ContentDictionary::Arith1,
            Self::Gcd => ContentDictionary::Arith1,
            Self::Lcm => ContentDictionary::Arith1,
            Self::PlusMinus => ContentDictionary::Uast1,
            Self::MinusPlus => ContentDictionary::Uast1,
            Self::Eq => ContentDictionary::Relation1,
            Self::Neq => ContentDictionary::Relation1,
            Self::Lt => ContentDictionary::Relation1,
            Self::Gt => ContentDictionary::Relation1,
            Self::Leq => ContentDictionary::Relation1,
            Self::Geq => ContentDictionary::Relation1,
            Self::Approx => ContentDictionary::Relation1,
            Self::Identical => ContentDictionary::Uast1,
            Self::Similar => ContentDictionary::Uast1,
            Self::Congruent => ContentDictionary::Uast1,
            Self::Proportional => ContentDictionary::Uast1,
            Self::Defined => ContentDictionary::Uast1,
            Self::MuchLess => ContentDictionary::Uast1,
            Self::MuchGreater => ContentDictionary::Uast1,
            Self::Divides => ContentDictionary::Integer2,
            Self::NotDivides => ContentDictionary::Uast1,
            Self::Arrow => ContentDictionary::Uast1,
            Self::MapsTo => ContentDictionary::Uast1,
            Self::And => ContentDictionary::Logic1,
            Self::Or => ContentDictionary::Logic1,
            Self::Not => ContentDictionary::Logic1,
            Self::Implies => ContentDictionary::Logic1,
            Self::Equivalent => ContentDictionary::Logic1,
            Self::Xor => ContentDictionary::Logic1,
            Self::True => ContentDictionary::Logic1,
            Self::False => ContentDictionary::Logic1,
            Self::Forall => ContentDictionary::Quant1,
            Self::Exists => ContentDictionary::Quant1,
            Self::In => ContentDictionary::Set1,
            Self::NotIn => ContentDictionary::Set1,
            Self::Subset => ContentDictionary::Set1,
            Self::ProperSubset => ContentDictionary::Set1,
            Self::NotSubset => ContentDictionary::Set1,
            Self::NotProperSubset => ContentDictionary::Set1,
            Self::Superset => ContentDictionary::Uast1,
            Self::ProperSuperset => ContentDictionary::Uast1,
            Self::Union => ContentDictionary::Set1,
            Self::Intersect => ContentDictionary::Set1,
            Self::SetDiff => ContentDictionary::Set1,
            Self::EmptySet => ContentDictionary::Set1,
            Self::Set => ContentDictionary::Set1,
            Self::SuchThat => ContentDictionary::Set1,
            Self::Map => ContentDictionary::Set1,
            Self::SetOf => ContentDictionary::Uast1,
            Self::CartesianProduct => ContentDictionary::Set1,
            Self::Size => ContentDictionary::Set1,
            Self::Naturals => ContentDictionary::Setname1,
            Self::Integers => ContentDictionary::Setname1,
            Self::Rationals => ContentDictionary::Setname1,
            Self::Reals => ContentDictionary::Setname1,
            Self::Complexes => ContentDictionary::Setname1,
            Self::Primes => ContentDictionary::Setname1,
            Self::IntervalOo => ContentDictionary::Interval1,
            Self::IntervalOc => ContentDictionary::Interval1,
            Self::IntervalCo => ContentDictionary::Interval1,
            Self::IntervalCc => ContentDictionary::Interval1,
            Self::IntegerInterval => ContentDictionary::Interval1,
            Self::Pi => ContentDictionary::Nums1,
            Self::E => ContentDictionary::Nums1,
            Self::I => ContentDictionary::Nums1,
            Self::Infinity => ContentDictionary::Nums1,
            Self::Sin => ContentDictionary::Transc1,
            Self::Cos => ContentDictionary::Transc1,
            Self::Tan => ContentDictionary::Transc1,
            Self::Cot => ContentDictionary::Transc1,
            Self::Sec => ContentDictionary::Transc1,
            Self::Csc => ContentDictionary::Transc1,
            Self::Arcsin => ContentDictionary::Transc1,
            Self::Arccos => ContentDictionary::Transc1,
            Self::Arctan => ContentDictionary::Transc1,
            Self::Arccot => ContentDictionary::Transc1,
            Self::Arcsec => ContentDictionary::Transc1,
            Self::Arccsc => ContentDictionary::Transc1,
            Self::Sinh => ContentDictionary::Transc1,
            Self::Cosh => ContentDictionary::Transc1,
            Self::Tanh => ContentDictionary::Transc1,
            Self::Coth => ContentDictionary::Transc1,
            Self::Sech => ContentDictionary::Transc1,
            Self::Csch => ContentDictionary::Transc1,
            Self::Exp => ContentDictionary::Transc1,
            Self::Ln => ContentDictionary::Transc1,
            Self::Log => ContentDictionary::Transc1,
            Self::Diff => ContentDictionary::Calculus1,
            Self::PartialDiff => ContentDictionary::Calculus1,
            Self::PartialDiffDegree => ContentDictionary::Calculus1,
            Self::Int => ContentDictionary::Calculus1,
            Self::DefInt => ContentDictionary::Calculus1,
            Self::Limit => ContentDictionary::Limit1,
            Self::BothSides => ContentDictionary::Limit1,
            Self::Above => ContentDictionary::Limit1,
            Self::Below => ContentDictionary::Limit1,
            Self::Lambda => ContentDictionary::Fns1,
            Self::Compose => ContentDictionary::Fns1,
            Self::Inverse => ContentDictionary::Fns1,
            Self::Matrix => ContentDictionary::Linalg2,
            Self::MatrixRow => ContentDictionary::Linalg2,
            Self::Vector => ContentDictionary::Linalg2,
            Self::Determinant => ContentDictionary::Linalg1,
            Self::Transpose => ContentDictionary::Linalg1,
            Self::ScalarProduct => ContentDictionary::Linalg1,
            Self::VectorProduct => ContentDictionary::Linalg1,
            Self::Factorial => ContentDictionary::Integer1,
            Self::Remainder => ContentDictionary::Integer1,
            Self::Floor => ContentDictionary::Rounding1,
            Self::Ceiling => ContentDictionary::Rounding1,
            Self::Conjugate => ContentDictionary::Complex1,
            Self::Binomial => ContentDictionary::Combinat1,
            Self::Min => ContentDictionary::Minmax1,
            Self::Max => ContentDictionary::Minmax1,
            Self::Piecewise => ContentDictionary::Piece1,
            Self::Piece => ContentDictionary::Piece1,
            Self::Otherwise => ContentDictionary::Piece1,
            Self::List => ContentDictionary::List1,
            Self::ListMap => ContentDictionary::List1,
            Self::ListSuchThat => ContentDictionary::List1,
            Self::Norm => ContentDictionary::Uast1,
            Self::InnerProduct => ContentDictionary::Uast1,
            Self::Index => ContentDictionary::Uast1,
            Self::Prime => ContentDictionary::Uast1,
            Self::Gradient => ContentDictionary::Uast1,
            Self::Partial => ContentDictionary::Uast1,
            Self::Degree => ContentDictionary::Uast1,
            Self::Dimension => ContentDictionary::Uast1,
            Self::Kernel => ContentDictionary::Uast1,
            Self::Argument => ContentDictionary::Uast1,
            Self::Sign => ContentDictionary::Uast1,
            Self::Trace => ContentDictionary::Uast1,
            Self::Rank => ContentDictionary::Uast1,
            Self::Supremum => ContentDictionary::Uast1,
            Self::Infimum => ContentDictionary::Uast1,
            Self::LimSup => ContentDictionary::Uast1,
            Self::LimInf => ContentDictionary::Uast1,
            Self::Probability => ContentDictionary::Uast1,
            Self::Equations => ContentDictionary::Uast1,
            Self::Therefore => ContentDictionary::Uast1,
            Self::Because => ContentDictionary::Uast1,
            Self::Perpendicular => ContentDictionary::Uast1,
            Self::Parallel => ContentDictionary::Uast1,
            Self::Entails => ContentDictionary::Uast1,
            Self::Models => ContentDictionary::Uast1,
            Self::TensorProduct => ContentDictionary::Uast1,
            Self::DirectSum => ContentDictionary::Uast1,
        }
    }

    /// The symbol's name within its content dictionary.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Plus => "plus",
            Self::Minus => "minus",
            Self::UnaryMinus => "unary_minus",
            Self::Times => "times",
            Self::Divide => "divide",
            Self::Power => "power",
            Self::Root => "root",
            Self::Abs => "abs",
            Self::Sum => "sum",
            Self::Product => "product",
            Self::Gcd => "gcd",
            Self::Lcm => "lcm",
            Self::PlusMinus => "plusminus",
            Self::MinusPlus => "minusplus",
            Self::Eq => "eq",
            Self::Neq => "neq",
            Self::Lt => "lt",
            Self::Gt => "gt",
            Self::Leq => "leq",
            Self::Geq => "geq",
            Self::Approx => "approx",
            Self::Identical => "identical",
            Self::Similar => "similar",
            Self::Congruent => "congruent",
            Self::Proportional => "proportional",
            Self::Defined => "defined",
            Self::MuchLess => "much_less",
            Self::MuchGreater => "much_greater",
            Self::Divides => "divides",
            Self::NotDivides => "not_divides",
            Self::Arrow => "arrow",
            Self::MapsTo => "mapsto",
            Self::And => "and",
            Self::Or => "or",
            Self::Not => "not",
            Self::Implies => "implies",
            Self::Equivalent => "equivalent",
            Self::Xor => "xor",
            Self::True => "true",
            Self::False => "false",
            Self::Forall => "forall",
            Self::Exists => "exists",
            Self::In => "in",
            Self::NotIn => "notin",
            Self::Subset => "subset",
            Self::ProperSubset => "prsubset",
            Self::NotSubset => "notsubset",
            Self::NotProperSubset => "notprsubset",
            Self::Superset => "superset",
            Self::ProperSuperset => "prsuperset",
            Self::Union => "union",
            Self::Intersect => "intersect",
            Self::SetDiff => "setdiff",
            Self::EmptySet => "emptyset",
            Self::Set => "set",
            Self::SuchThat => "suchthat",
            Self::Map => "map",
            Self::SetOf => "set_of",
            Self::CartesianProduct => "cartesian_product",
            Self::Size => "size",
            Self::Naturals => "N",
            Self::Integers => "Z",
            Self::Rationals => "Q",
            Self::Reals => "R",
            Self::Complexes => "C",
            Self::Primes => "P",
            Self::IntervalOo => "interval_oo",
            Self::IntervalOc => "interval_oc",
            Self::IntervalCo => "interval_co",
            Self::IntervalCc => "interval_cc",
            Self::IntegerInterval => "integer_interval",
            Self::Pi => "pi",
            Self::E => "e",
            Self::I => "i",
            Self::Infinity => "infinity",
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tan => "tan",
            Self::Cot => "cot",
            Self::Sec => "sec",
            Self::Csc => "csc",
            Self::Arcsin => "arcsin",
            Self::Arccos => "arccos",
            Self::Arctan => "arctan",
            Self::Arccot => "arccot",
            Self::Arcsec => "arcsec",
            Self::Arccsc => "arccsc",
            Self::Sinh => "sinh",
            Self::Cosh => "cosh",
            Self::Tanh => "tanh",
            Self::Coth => "coth",
            Self::Sech => "sech",
            Self::Csch => "csch",
            Self::Exp => "exp",
            Self::Ln => "ln",
            Self::Log => "log",
            Self::Diff => "diff",
            Self::PartialDiff => "partialdiff",
            Self::PartialDiffDegree => "partialdiffdegree",
            Self::Int => "int",
            Self::DefInt => "defint",
            Self::Limit => "limit",
            Self::BothSides => "both_sides",
            Self::Above => "above",
            Self::Below => "below",
            Self::Lambda => "lambda",
            Self::Compose => "left_compose",
            Self::Inverse => "inverse",
            Self::Matrix => "matrix",
            Self::MatrixRow => "matrixrow",
            Self::Vector => "vector",
            Self::Determinant => "determinant",
            Self::Transpose => "transpose",
            Self::ScalarProduct => "scalarproduct",
            Self::VectorProduct => "vectorproduct",
            Self::Factorial => "factorial",
            Self::Remainder => "remainder",
            Self::Floor => "floor",
            Self::Ceiling => "ceiling",
            Self::Conjugate => "conjugate",
            Self::Binomial => "binomial",
            Self::Min => "min",
            Self::Max => "max",
            Self::Piecewise => "piecewise",
            Self::Piece => "piece",
            Self::Otherwise => "otherwise",
            Self::List => "list",
            Self::ListMap => "map",
            Self::ListSuchThat => "suchthat",
            Self::Norm => "norm",
            Self::InnerProduct => "inner_product",
            Self::Index => "index",
            Self::Prime => "prime",
            Self::Gradient => "gradient",
            Self::Partial => "partial",
            Self::Degree => "degree",
            Self::Dimension => "dim",
            Self::Kernel => "ker",
            Self::Argument => "arg",
            Self::Sign => "sgn",
            Self::Trace => "trace",
            Self::Rank => "rank",
            Self::Supremum => "sup",
            Self::Infimum => "inf",
            Self::LimSup => "limsup",
            Self::LimInf => "liminf",
            Self::Probability => "probability",
            Self::Equations => "equations",
            Self::Therefore => "therefore",
            Self::Because => "because",
            Self::Perpendicular => "perpendicular",
            Self::Parallel => "parallel",
            Self::Entails => "entails",
            Self::Models => "models",
            Self::TensorProduct => "tensor_product",
            Self::DirectSum => "direct_sum",
        }
    }

    /// The symbol a content dictionary and name identify.
    pub fn from_openmath(dictionary: &str, name: &str) -> Option<Self> {
        let dictionary = ContentDictionary::from_name(dictionary)?;
        Self::ALL
            .into_iter()
            .find(|symbol| symbol.dictionary() == dictionary && symbol.name() == name)
    }
}

impl fmt::Display for MathSymbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.dictionary().name(), self.name())
    }
}

impl From<MathSymbol> for String {
    fn from(symbol: MathSymbol) -> Self {
        symbol.to_string()
    }
}

impl TryFrom<String> for MathSymbol {
    type Error = String;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value
            .split_once('.')
            .and_then(|(dictionary, name)| Self::from_openmath(dictionary, name))
            .ok_or_else(|| format!("{value:?} is not a known OpenMath symbol"))
    }
}

#[cfg(test)]
mod tests {
    use super::MathSymbol;

    #[test]
    fn symbols_round_trip_through_their_openmath_names() {
        for symbol in MathSymbol::ALL {
            assert_eq!(
                MathSymbol::from_openmath(symbol.dictionary().name(), symbol.name()),
                Some(symbol)
            );
            let json = serde_json::to_string(&symbol).expect("serialize");
            assert_eq!(
                serde_json::from_str::<MathSymbol>(&json).expect("parse"),
                symbol
            );
        }
        assert_eq!(MathSymbol::Leq.to_string(), "relation1.leq");
        assert_eq!(MathSymbol::from_openmath("arith1", "nonesuch"), None);
    }
}

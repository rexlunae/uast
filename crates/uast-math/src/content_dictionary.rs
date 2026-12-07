use std::fmt;

/// An OpenMath content dictionary: the namespace a symbol's name lives in.
///
/// The set is the dictionaries the crate's symbols are defined in. `Uast1` is
/// the crate's own extension dictionary, for the symbols the standard ones do
/// not define.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContentDictionary {
    Arith1,
    Calculus1,
    Combinat1,
    Complex1,
    Fns1,
    Integer1,
    Integer2,
    Interval1,
    Limit1,
    Linalg1,
    Linalg2,
    List1,
    Logic1,
    Minmax1,
    Nums1,
    Piece1,
    Quant1,
    Relation1,
    Rounding1,
    Set1,
    Setname1,
    Transc1,
    Uast1,
}

impl ContentDictionary {
    /// The dictionary's name as OpenMath and Content MathML write it (`cd`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Arith1 => "arith1",
            Self::Calculus1 => "calculus1",
            Self::Combinat1 => "combinat1",
            Self::Complex1 => "complex1",
            Self::Fns1 => "fns1",
            Self::Integer1 => "integer1",
            Self::Integer2 => "integer2",
            Self::Interval1 => "interval1",
            Self::Limit1 => "limit1",
            Self::Linalg1 => "linalg1",
            Self::Linalg2 => "linalg2",
            Self::List1 => "list1",
            Self::Logic1 => "logic1",
            Self::Minmax1 => "minmax1",
            Self::Nums1 => "nums1",
            Self::Piece1 => "piece1",
            Self::Quant1 => "quant1",
            Self::Relation1 => "relation1",
            Self::Rounding1 => "rounding1",
            Self::Set1 => "set1",
            Self::Setname1 => "setname1",
            Self::Transc1 => "transc1",
            Self::Uast1 => "uast1",
        }
    }

    /// The dictionary a `cd` name stands for, if the crate defines symbols in it.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "arith1" => Self::Arith1,
            "calculus1" => Self::Calculus1,
            "combinat1" => Self::Combinat1,
            "complex1" => Self::Complex1,
            "fns1" => Self::Fns1,
            "integer1" => Self::Integer1,
            "integer2" => Self::Integer2,
            "interval1" => Self::Interval1,
            "limit1" => Self::Limit1,
            "linalg1" => Self::Linalg1,
            "linalg2" => Self::Linalg2,
            "list1" => Self::List1,
            "logic1" => Self::Logic1,
            "minmax1" => Self::Minmax1,
            "nums1" => Self::Nums1,
            "piece1" => Self::Piece1,
            "quant1" => Self::Quant1,
            "relation1" => Self::Relation1,
            "rounding1" => Self::Rounding1,
            "set1" => Self::Set1,
            "setname1" => Self::Setname1,
            "transc1" => Self::Transc1,
            "uast1" => Self::Uast1,
            _ => return None,
        })
    }
}

impl fmt::Display for ContentDictionary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

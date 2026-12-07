//! The built-ins the lowering hands the running program by name.

use crate::library::in_place_op::InPlaceOp;

/// A built-in the lowered program reaches by a name no Python program can
/// spell (`$list`), bound in the builtins the interpreter runs with. The
/// lowering names one in the IR, which holds a name as text, and the
/// library binds it; both go through this, so the two cannot disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Intrinsic {
    /// `[a, b]`: a list of its arguments.
    List,
    /// `(a, b)`: a tuple of its arguments.
    Tuple,
    /// `{**a, k: v}`: a dict of what it is given.
    Dict,
    /// `a, *b = value`: the value taken apart for a starred target.
    Unpack,
    /// An f-string's `{value!r:spec}`.
    Format,
    /// The start of a `with` block: the manager's `__enter__`.
    Enter,
    /// `x[a:b] = value`.
    SetSlice,
    /// `del x[a:b]`.
    DelSlice,
    /// `a % b`, which formats a string.
    Mod,
    /// `+a`.
    Positive,
    /// What `from m import *` binds.
    Public,
    /// `import a.b.c`.
    ImportDotted,
    /// `from m import name`.
    ImportFrom,
    /// `raise e from cause`.
    RaiseFrom,
    /// The names a function's body binds that are not bound yet.
    DeclareMissing,
    /// The module's names a `global` statement declares not bound yet.
    DeclareGlobalMissing,
    /// `del name` of a module's name.
    UnbindGlobal,
    /// `del name` of an enclosing function's name.
    UnbindOutside,
    /// A class statement's bases, after `__mro_entries__`.
    Bases,
    /// A class made by its metaclass from what its body defined.
    MadeClass,
    /// A class body's namespace, as `locals()` in it sees it.
    ClassLocals,
    /// `locals()` in a class body, kept in step with its namespace.
    ClassLocalsSync,
    /// A class whose body's variables are not its members.
    ClassOwn,
    /// `locals()` in a function.
    Locals,
    /// The built-in `dir`, which `dir()` is compared with where it is
    /// called.
    Dir,
    /// What `locals()` holds for a name not bound yet.
    Unbound,
    /// A generator of a function's body.
    Generator,
    /// `yield value`.
    Yield,
    /// `yield from iterable`.
    YieldFrom,
    /// A `case [a, *b]` pattern's elements.
    MatchSequence,
    /// A `case {k: v}` pattern's values.
    MatchMapping,
    /// A `case {k: v, **rest}` pattern's rest.
    MatchRest,
    /// A `case C(a, b=c)` pattern's parts.
    MatchClass,
    /// The class `type` is, which metaclasses derive from.
    Type,
    /// `target op= value`.
    InPlace(InPlaceOp),
}

impl Intrinsic {
    /// Every one there is, each augmented assignment among them.
    #[cfg(test)]
    pub(crate) fn all() -> impl Iterator<Item = Intrinsic> {
        use Intrinsic as I;
        [
            I::List,
            I::Tuple,
            I::Dict,
            I::Unpack,
            I::Format,
            I::Enter,
            I::SetSlice,
            I::DelSlice,
            I::Mod,
            I::Positive,
            I::Public,
            I::ImportDotted,
            I::ImportFrom,
            I::RaiseFrom,
            I::DeclareMissing,
            I::DeclareGlobalMissing,
            I::UnbindGlobal,
            I::UnbindOutside,
            I::Bases,
            I::MadeClass,
            I::ClassLocals,
            I::ClassLocalsSync,
            I::ClassOwn,
            I::Locals,
            I::Dir,
            I::Unbound,
            I::Generator,
            I::Yield,
            I::YieldFrom,
            I::MatchSequence,
            I::MatchMapping,
            I::MatchRest,
            I::MatchClass,
            I::Type,
        ]
        .into_iter()
        .chain(InPlaceOp::ALL.into_iter().map(I::InPlace))
    }

    /// The name it is bound under, which the IR names it by.
    pub(crate) fn symbol(self) -> &'static str {
        match self {
            Intrinsic::List => "$list",
            Intrinsic::Tuple => "$tuple",
            Intrinsic::Dict => "$dict",
            Intrinsic::Unpack => "$unpack",
            Intrinsic::Format => "$format",
            Intrinsic::Enter => "$enter",
            Intrinsic::SetSlice => "$setslice",
            Intrinsic::DelSlice => "$delslice",
            Intrinsic::Mod => "$mod",
            Intrinsic::Positive => "$positive",
            Intrinsic::Public => "$public",
            Intrinsic::ImportDotted => "$import_dotted",
            Intrinsic::ImportFrom => "$import_from",
            Intrinsic::RaiseFrom => "$raise_from",
            Intrinsic::DeclareMissing => "$declare_missing",
            Intrinsic::DeclareGlobalMissing => "$declare_global_missing",
            Intrinsic::UnbindGlobal => "$unbind_global",
            Intrinsic::UnbindOutside => "$unbind_outside",
            Intrinsic::Bases => "$bases",
            Intrinsic::MadeClass => "$made_class",
            Intrinsic::ClassLocals => "$class_locals",
            Intrinsic::ClassLocalsSync => "$class_locals_sync",
            Intrinsic::ClassOwn => "$class_own",
            Intrinsic::Locals => "$locals",
            Intrinsic::Dir => "$dir",
            Intrinsic::Unbound => "$unbound",
            Intrinsic::Generator => "$generator",
            Intrinsic::Yield => "$yield",
            Intrinsic::YieldFrom => "$yield_from",
            Intrinsic::MatchSequence => "$match_sequence",
            Intrinsic::MatchMapping => "$match_mapping",
            Intrinsic::MatchRest => "$match_rest",
            Intrinsic::MatchClass => "$match_class",
            Intrinsic::Type => "$type",
            Intrinsic::InPlace(op) => op.symbol(),
        }
    }
}

impl std::fmt::Display for Intrinsic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.symbol())
    }
}

#[cfg(test)]
mod tests {
    use super::Intrinsic;

    #[test]
    fn symbols_are_distinct_and_no_program_can_spell_them() {
        let mut seen = std::collections::HashSet::new();
        for which in Intrinsic::all() {
            assert!(which.symbol().starts_with('$'), "{which}");
            assert!(seen.insert(which.symbol()), "{which} twice");
        }
    }

    #[test]
    fn the_builtins_bind_every_one() {
        let exceptions = crate::library::exceptions::Exceptions::new();
        let builtins = crate::library::builtins::builtins(&exceptions);
        for which in Intrinsic::all() {
            assert!(builtins.has_str(which.symbol()), "{which} is not bound");
        }
    }
}

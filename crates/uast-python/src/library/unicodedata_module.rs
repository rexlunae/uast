//! `unicodedata`, as far as build scripts use it: a character's general
//! category. What it does not have is not there, so a script that needs
//! more fails with `AttributeError` rather than an answer made up.
use crate::library::exception_class::ExceptionClass;
use crate::library::helpers::{arg, fail, native, text};
use crate::library::modules::module_of;
use uast_eval::{ErrorKind, Map, Value};
use unicode_general_category::{GeneralCategory, UNICODE_VERSION, get_general_category};

pub(crate) fn module() -> Map {
    let (major, minor, update) = UNICODE_VERSION;
    module_of(
        "unicodedata",
        vec![
            (
                "category",
                native("category", |i, a| {
                    let given = arg(i, &a, 0, "chr")?;
                    let character = text(i, &given)?;
                    let mut chars = character.chars();
                    match (chars.next(), chars.next()) {
                        (Some(c), None) => match category(c) {
                            Some(name) => Ok(Value::str(name)),
                            None => Err(fail(
                                i,
                                ErrorKind::Value,
                                format!(
                                    "no general category is known here for U+{:04X}",
                                    u32::from(c)
                                ),
                            )),
                        },
                        _ => Err(fail(
                            i,
                            ErrorKind::Type,
                            format!(
                                "category() argument must be a unicode character, not {}",
                                given.kind_name()
                            ),
                        )),
                    }
                }),
            ),
            (
                "name",
                native("name", |i, a| {
                    let given = arg(i, &a, 0, "chr")?;
                    let c = one_character(i, &given, "name")?;
                    match (unicode_names2::name(c), a.positional.get(1)) {
                        (Some(name), _) => Ok(Value::str(name.to_string())),
                        (None, Some(default)) => Ok(default.clone()),
                        (None, None) => Err(fail(i, ErrorKind::Value, "no such name")),
                    }
                }),
            ),
            (
                "lookup",
                native("lookup", |i, a| {
                    let given = arg(i, &a, 0, "name")?;
                    let name = text(i, &given)?;
                    match unicode_names2::character(&name) {
                        Some(c) => Ok(Value::str(c.to_string())),
                        None => Err(crate::library::builtins::raise(
                            i,
                            ExceptionClass::KeyError,
                            vec![Value::str(format!("undefined character name '{name}'"))],
                        )),
                    }
                }),
            ),
            (
                "unidata_version",
                Value::str(format!("{major}.{minor}.{update}")),
            ),
        ],
    )
}

/// The one character `given` is, or the TypeError `function` raises.
fn one_character(
    i: &mut uast_eval::Interpreter,
    given: &Value,
    function: &str,
) -> Result<char, uast_eval::Exception> {
    let character = text(i, given)?;
    let mut chars = character.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => Ok(c),
        _ => {
            let kind = crate::library::sys_module::class_name(i, given);
            let message =
                format!("{function}() argument 1 must be a unicode character, not {kind}");
            Err(fail(i, ErrorKind::Type, message))
        }
    }
}

/// The two letters Unicode (and CPython) name a general category by;
/// none for a category the table names that is not one of Unicode's.
fn category(c: char) -> Option<&'static str> {
    Some(match get_general_category(c) {
        GeneralCategory::UppercaseLetter => "Lu",
        GeneralCategory::LowercaseLetter => "Ll",
        GeneralCategory::TitlecaseLetter => "Lt",
        GeneralCategory::ModifierLetter => "Lm",
        GeneralCategory::OtherLetter => "Lo",
        GeneralCategory::NonspacingMark => "Mn",
        GeneralCategory::SpacingMark => "Mc",
        GeneralCategory::EnclosingMark => "Me",
        GeneralCategory::DecimalNumber => "Nd",
        GeneralCategory::LetterNumber => "Nl",
        GeneralCategory::OtherNumber => "No",
        GeneralCategory::ConnectorPunctuation => "Pc",
        GeneralCategory::DashPunctuation => "Pd",
        GeneralCategory::OpenPunctuation => "Ps",
        GeneralCategory::ClosePunctuation => "Pe",
        GeneralCategory::InitialPunctuation => "Pi",
        GeneralCategory::FinalPunctuation => "Pf",
        GeneralCategory::OtherPunctuation => "Po",
        GeneralCategory::MathSymbol => "Sm",
        GeneralCategory::CurrencySymbol => "Sc",
        GeneralCategory::ModifierSymbol => "Sk",
        GeneralCategory::OtherSymbol => "So",
        GeneralCategory::SpaceSeparator => "Zs",
        GeneralCategory::LineSeparator => "Zl",
        GeneralCategory::ParagraphSeparator => "Zp",
        GeneralCategory::Control => "Cc",
        GeneralCategory::Format => "Cf",
        GeneralCategory::Surrogate => "Cs",
        GeneralCategory::PrivateUse => "Co",
        GeneralCategory::Unassigned => "Cn",
        // Unicode's categories are fixed by its stability policy, and the
        // crate only marks its list open; should one ever be added, it is
        // an error rather than an answer made up.
        _ => return None,
    })
}

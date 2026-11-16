//! Which of the built-in exceptions a class belongs with.

use std::rc::Rc;
use uast_eval::{Class, Value};

/// The built-in exception a class is or derives from, among those whose
/// objects hold more than their arguments. A built-in class that starts a
/// family carries it as the member [`MARK`](Self::MARK), so that a class
/// is told by what it derives from and not by what it is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExceptionFamily {
    /// An exception that is none of the others.
    Plain,
    /// StopIteration, whose objects carry the value a generator returned.
    Stop,
    /// SystemExit, whose objects carry an exit code.
    Exit,
    /// OSError, whose objects carry an error number, a message and the
    /// names of files.
    Os,
    /// BlockingIOError, an OSError that can carry how much was written.
    Blocking,
    /// KeyError, whose one argument is shown as the key it is.
    Key,
    /// ImportError, whose objects carry a message, the name and the path
    /// of the module, and the module a name was to come from.
    Import,
    /// NameError, whose objects carry the name.
    Name,
    /// AttributeError, whose objects carry the name and the object.
    Attribute,
    /// UnicodeEncodeError, whose objects carry the encoding, the text,
    /// where the characters it could not encode start and end, and why.
    UnicodeEncode,
    /// UnicodeDecodeError, the same of bytes it could not decode.
    UnicodeDecode,
    /// UnicodeTranslateError, the same with no encoding.
    UnicodeTranslate,
}

impl ExceptionFamily {
    /// The member a built-in exception class has its family under.
    pub(crate) const MARK: &'static str = "$exception";

    /// The family the built-in class called `name` starts, `None` for one
    /// that belongs with its base.
    pub(crate) fn started_by(name: &str) -> Option<Self> {
        match name {
            "BaseException" => Some(Self::Plain),
            "StopIteration" => Some(Self::Stop),
            "SystemExit" => Some(Self::Exit),
            "OSError" => Some(Self::Os),
            "BlockingIOError" => Some(Self::Blocking),
            "KeyError" => Some(Self::Key),
            "ImportError" => Some(Self::Import),
            "NameError" => Some(Self::Name),
            "AttributeError" => Some(Self::Attribute),
            "UnicodeEncodeError" => Some(Self::UnicodeEncode),
            "UnicodeDecodeError" => Some(Self::UnicodeDecode),
            "UnicodeTranslateError" => Some(Self::UnicodeTranslate),
            _ => None,
        }
    }

    /// This family as the member a class carries it in.
    pub(crate) fn mark(self) -> Value {
        Value::Opaque(Rc::new(self))
    }

    /// The family `class` belongs with, `None` for a class that is no
    /// exception.
    pub(crate) fn of(class: &Class) -> Option<Self> {
        class.member(Self::MARK)?.opaque::<Self>().copied()
    }

    /// The family `class` itself starts, which no class deriving from it
    /// does.
    pub(crate) fn started(class: &Class) -> Option<Self> {
        let mark = class.members.borrow().get_str(Self::MARK)?;
        mark.opaque::<Self>().copied()
    }

    /// Whether a class of this family is OSError or derives from it.
    pub(crate) fn os(self) -> bool {
        matches!(self, Self::Os | Self::Blocking)
    }

    /// What an exception of this family holds that its constructor takes
    /// by name and by name only, each `None` in one not given it.
    pub(crate) fn named(self) -> &'static [&'static str] {
        match self {
            Self::Import => &["name", "path", "name_from"],
            Self::Name => &["name"],
            Self::Attribute => &["name", "obj"],
            _ => &[],
        }
    }

    /// The built-in class whose constructor takes those, as the
    /// constructor names itself when it refuses another.
    pub(crate) fn constructor(self) -> Option<&'static str> {
        match self {
            Self::Import => Some("ImportError"),
            Self::Name => Some("NameError"),
            Self::Attribute => Some("AttributeError"),
            _ => None,
        }
    }

    /// What a Unicode error of this family is given, in order, by name:
    /// empty for any other family.
    pub(crate) fn unicode_fields(self) -> &'static [&'static str] {
        match self {
            Self::UnicodeEncode | Self::UnicodeDecode => {
                &["encoding", "object", "start", "end", "reason"]
            }
            Self::UnicodeTranslate => &["object", "start", "end", "reason"],
            _ => &[],
        }
    }
}

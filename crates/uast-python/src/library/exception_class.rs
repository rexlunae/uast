//! Python's built-in exception classes, as a closed set.

use crate::library::exception_family::ExceptionFamily;
use uast_eval::ErrorKind;

/// One of Python's built-in exception classes. Its name is the one the
/// program knows it by, which [`name`](Self::name) gives where it is
/// looked up or shown; a class of the program's own, which can derive
/// from one, is no variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ExceptionClass {
    BaseException,
    SystemExit,
    KeyboardInterrupt,
    GeneratorExit,
    Exception,
    StopIteration,
    ArithmeticError,
    ZeroDivisionError,
    OverflowError,
    FloatingPointError,
    AssertionError,
    AttributeError,
    BufferError,
    EOFError,
    ImportError,
    ModuleNotFoundError,
    LookupError,
    MemoryError,
    IndexError,
    KeyError,
    NameError,
    UnboundLocalError,
    OSError,
    BlockingIOError,
    ChildProcessError,
    ConnectionError,
    BrokenPipeError,
    ConnectionAbortedError,
    ConnectionRefusedError,
    ConnectionResetError,
    FileNotFoundError,
    FileExistsError,
    InterruptedError,
    IsADirectoryError,
    NotADirectoryError,
    PermissionError,
    ProcessLookupError,
    TimeoutError,
    ReferenceError,
    RuntimeError,
    NotImplementedError,
    PythonFinalizationError,
    RecursionError,
    StopAsyncIteration,
    SyntaxError,
    IndentationError,
    TabError,
    SystemError,
    TypeError,
    ValueError,
    UnicodeError,
    UnicodeDecodeError,
    UnicodeEncodeError,
    UnicodeTranslateError,
    Warning,
    DeprecationWarning,
    EncodingWarning,
    UserWarning,
    PendingDeprecationWarning,
    RuntimeWarning,
    SyntaxWarning,
    FutureWarning,
    ImportWarning,
    UnicodeWarning,
    BytesWarning,
    ResourceWarning,
}

impl ExceptionClass {
    /// Every one, each after its base.
    pub(crate) const ALL: [ExceptionClass; 66] = [
        ExceptionClass::BaseException,
        ExceptionClass::SystemExit,
        ExceptionClass::KeyboardInterrupt,
        ExceptionClass::GeneratorExit,
        ExceptionClass::Exception,
        ExceptionClass::StopIteration,
        ExceptionClass::ArithmeticError,
        ExceptionClass::ZeroDivisionError,
        ExceptionClass::OverflowError,
        ExceptionClass::FloatingPointError,
        ExceptionClass::AssertionError,
        ExceptionClass::AttributeError,
        ExceptionClass::BufferError,
        ExceptionClass::EOFError,
        ExceptionClass::ImportError,
        ExceptionClass::ModuleNotFoundError,
        ExceptionClass::LookupError,
        ExceptionClass::MemoryError,
        ExceptionClass::IndexError,
        ExceptionClass::KeyError,
        ExceptionClass::NameError,
        ExceptionClass::UnboundLocalError,
        ExceptionClass::OSError,
        ExceptionClass::BlockingIOError,
        ExceptionClass::ChildProcessError,
        ExceptionClass::ConnectionError,
        ExceptionClass::BrokenPipeError,
        ExceptionClass::ConnectionAbortedError,
        ExceptionClass::ConnectionRefusedError,
        ExceptionClass::ConnectionResetError,
        ExceptionClass::FileNotFoundError,
        ExceptionClass::FileExistsError,
        ExceptionClass::InterruptedError,
        ExceptionClass::IsADirectoryError,
        ExceptionClass::NotADirectoryError,
        ExceptionClass::PermissionError,
        ExceptionClass::ProcessLookupError,
        ExceptionClass::TimeoutError,
        ExceptionClass::ReferenceError,
        ExceptionClass::RuntimeError,
        ExceptionClass::NotImplementedError,
        ExceptionClass::PythonFinalizationError,
        ExceptionClass::RecursionError,
        ExceptionClass::StopAsyncIteration,
        ExceptionClass::SyntaxError,
        ExceptionClass::IndentationError,
        ExceptionClass::TabError,
        ExceptionClass::SystemError,
        ExceptionClass::TypeError,
        ExceptionClass::ValueError,
        ExceptionClass::UnicodeError,
        ExceptionClass::UnicodeDecodeError,
        ExceptionClass::UnicodeEncodeError,
        ExceptionClass::UnicodeTranslateError,
        ExceptionClass::Warning,
        ExceptionClass::DeprecationWarning,
        ExceptionClass::EncodingWarning,
        ExceptionClass::UserWarning,
        ExceptionClass::PendingDeprecationWarning,
        ExceptionClass::RuntimeWarning,
        ExceptionClass::SyntaxWarning,
        ExceptionClass::FutureWarning,
        ExceptionClass::ImportWarning,
        ExceptionClass::UnicodeWarning,
        ExceptionClass::BytesWarning,
        ExceptionClass::ResourceWarning,
    ];

    /// How many there are.
    pub(crate) const COUNT: usize = Self::ALL.len();

    /// Its place in [`ALL`](Self::ALL).
    pub(crate) fn index(self) -> usize {
        self as usize
    }

    /// The name the program knows it by.
    pub(crate) fn name(self) -> &'static str {
        match self {
            ExceptionClass::BaseException => "BaseException",
            ExceptionClass::SystemExit => "SystemExit",
            ExceptionClass::KeyboardInterrupt => "KeyboardInterrupt",
            ExceptionClass::GeneratorExit => "GeneratorExit",
            ExceptionClass::Exception => "Exception",
            ExceptionClass::StopIteration => "StopIteration",
            ExceptionClass::ArithmeticError => "ArithmeticError",
            ExceptionClass::ZeroDivisionError => "ZeroDivisionError",
            ExceptionClass::OverflowError => "OverflowError",
            ExceptionClass::FloatingPointError => "FloatingPointError",
            ExceptionClass::AssertionError => "AssertionError",
            ExceptionClass::AttributeError => "AttributeError",
            ExceptionClass::BufferError => "BufferError",
            ExceptionClass::EOFError => "EOFError",
            ExceptionClass::ImportError => "ImportError",
            ExceptionClass::ModuleNotFoundError => "ModuleNotFoundError",
            ExceptionClass::LookupError => "LookupError",
            ExceptionClass::MemoryError => "MemoryError",
            ExceptionClass::IndexError => "IndexError",
            ExceptionClass::KeyError => "KeyError",
            ExceptionClass::NameError => "NameError",
            ExceptionClass::UnboundLocalError => "UnboundLocalError",
            ExceptionClass::OSError => "OSError",
            ExceptionClass::BlockingIOError => "BlockingIOError",
            ExceptionClass::ChildProcessError => "ChildProcessError",
            ExceptionClass::ConnectionError => "ConnectionError",
            ExceptionClass::BrokenPipeError => "BrokenPipeError",
            ExceptionClass::ConnectionAbortedError => "ConnectionAbortedError",
            ExceptionClass::ConnectionRefusedError => "ConnectionRefusedError",
            ExceptionClass::ConnectionResetError => "ConnectionResetError",
            ExceptionClass::FileNotFoundError => "FileNotFoundError",
            ExceptionClass::FileExistsError => "FileExistsError",
            ExceptionClass::InterruptedError => "InterruptedError",
            ExceptionClass::IsADirectoryError => "IsADirectoryError",
            ExceptionClass::NotADirectoryError => "NotADirectoryError",
            ExceptionClass::PermissionError => "PermissionError",
            ExceptionClass::ProcessLookupError => "ProcessLookupError",
            ExceptionClass::TimeoutError => "TimeoutError",
            ExceptionClass::ReferenceError => "ReferenceError",
            ExceptionClass::RuntimeError => "RuntimeError",
            ExceptionClass::NotImplementedError => "NotImplementedError",
            ExceptionClass::PythonFinalizationError => "PythonFinalizationError",
            ExceptionClass::RecursionError => "RecursionError",
            ExceptionClass::StopAsyncIteration => "StopAsyncIteration",
            ExceptionClass::SyntaxError => "SyntaxError",
            ExceptionClass::IndentationError => "IndentationError",
            ExceptionClass::TabError => "TabError",
            ExceptionClass::SystemError => "SystemError",
            ExceptionClass::TypeError => "TypeError",
            ExceptionClass::ValueError => "ValueError",
            ExceptionClass::UnicodeError => "UnicodeError",
            ExceptionClass::UnicodeDecodeError => "UnicodeDecodeError",
            ExceptionClass::UnicodeEncodeError => "UnicodeEncodeError",
            ExceptionClass::UnicodeTranslateError => "UnicodeTranslateError",
            ExceptionClass::Warning => "Warning",
            ExceptionClass::DeprecationWarning => "DeprecationWarning",
            ExceptionClass::EncodingWarning => "EncodingWarning",
            ExceptionClass::UserWarning => "UserWarning",
            ExceptionClass::PendingDeprecationWarning => "PendingDeprecationWarning",
            ExceptionClass::RuntimeWarning => "RuntimeWarning",
            ExceptionClass::SyntaxWarning => "SyntaxWarning",
            ExceptionClass::FutureWarning => "FutureWarning",
            ExceptionClass::ImportWarning => "ImportWarning",
            ExceptionClass::UnicodeWarning => "UnicodeWarning",
            ExceptionClass::BytesWarning => "BytesWarning",
            ExceptionClass::ResourceWarning => "ResourceWarning",
        }
    }

    /// The class it derives from; `None` for `BaseException`.
    pub(crate) fn base(self) -> Option<ExceptionClass> {
        use ExceptionClass as E;
        Some(match self {
            E::BaseException => return None,
            E::SystemExit | E::KeyboardInterrupt | E::GeneratorExit | E::Exception => {
                E::BaseException
            }
            E::StopIteration
            | E::ArithmeticError
            | E::AssertionError
            | E::AttributeError
            | E::BufferError
            | E::EOFError
            | E::ImportError
            | E::LookupError
            | E::MemoryError
            | E::NameError
            | E::OSError
            | E::ReferenceError
            | E::RuntimeError
            | E::StopAsyncIteration
            | E::SyntaxError
            | E::SystemError
            | E::TypeError
            | E::ValueError
            | E::Warning => E::Exception,
            E::ZeroDivisionError | E::OverflowError | E::FloatingPointError => E::ArithmeticError,
            E::ModuleNotFoundError => E::ImportError,
            E::IndexError | E::KeyError => E::LookupError,
            E::UnboundLocalError => E::NameError,
            E::BlockingIOError
            | E::ChildProcessError
            | E::ConnectionError
            | E::FileNotFoundError
            | E::FileExistsError
            | E::InterruptedError
            | E::IsADirectoryError
            | E::NotADirectoryError
            | E::PermissionError
            | E::ProcessLookupError
            | E::TimeoutError => E::OSError,
            E::BrokenPipeError
            | E::ConnectionAbortedError
            | E::ConnectionRefusedError
            | E::ConnectionResetError => E::ConnectionError,
            E::NotImplementedError | E::PythonFinalizationError | E::RecursionError => {
                E::RuntimeError
            }
            E::IndentationError => E::SyntaxError,
            E::TabError => E::IndentationError,
            E::UnicodeError => E::ValueError,
            E::UnicodeDecodeError | E::UnicodeEncodeError | E::UnicodeTranslateError => {
                E::UnicodeError
            }
            E::DeprecationWarning
            | E::EncodingWarning
            | E::UserWarning
            | E::PendingDeprecationWarning
            | E::RuntimeWarning
            | E::SyntaxWarning
            | E::FutureWarning
            | E::ImportWarning
            | E::UnicodeWarning
            | E::BytesWarning
            | E::ResourceWarning => E::Warning,
        })
    }

    /// The family it starts, `None` for one that belongs with its base.
    pub(crate) fn family(self) -> Option<ExceptionFamily> {
        use ExceptionClass as E;
        Some(match self {
            E::BaseException => ExceptionFamily::Plain,
            E::StopIteration => ExceptionFamily::Stop,
            E::SystemExit => ExceptionFamily::Exit,
            E::OSError => ExceptionFamily::Os,
            E::BlockingIOError => ExceptionFamily::Blocking,
            E::KeyError => ExceptionFamily::Key,
            E::ImportError => ExceptionFamily::Import,
            E::NameError => ExceptionFamily::Name,
            E::AttributeError => ExceptionFamily::Attribute,
            E::UnicodeEncodeError => ExceptionFamily::UnicodeEncode,
            E::UnicodeDecodeError => ExceptionFamily::UnicodeDecode,
            E::UnicodeTranslateError => ExceptionFamily::UnicodeTranslate,
            _ => return None,
        })
    }

    /// Whether, beside those deriving from OSError, it has no `__new__` of
    /// its own in CPython: its objects are made by its base's.
    pub(crate) fn made_by_base(self) -> bool {
        use ExceptionClass as E;
        matches!(
            self,
            E::AttributeError
                | E::ImportError
                | E::IndentationError
                | E::KeyError
                | E::ModuleNotFoundError
                | E::NameError
                | E::StopIteration
                | E::SyntaxError
                | E::SystemExit
                | E::TabError
                | E::UnboundLocalError
        )
    }

    /// The class an evaluator error of `kind` raises.
    pub(crate) fn of(kind: ErrorKind) -> ExceptionClass {
        use ExceptionClass as E;
        match kind {
            ErrorKind::Type => E::TypeError,
            ErrorKind::Value => E::ValueError,
            ErrorKind::Name => E::NameError,
            ErrorKind::Unbound => E::UnboundLocalError,
            ErrorKind::Attribute => E::AttributeError,
            ErrorKind::Key => E::KeyError,
            ErrorKind::Index => E::IndexError,
            ErrorKind::ZeroDivision => E::ZeroDivisionError,
            ErrorKind::Overflow => E::OverflowError,
            ErrorKind::Memory => E::MemoryError,
            ErrorKind::Assertion => E::AssertionError,
            ErrorKind::Import => E::ModuleNotFoundError,
            ErrorKind::NotFound => E::FileNotFoundError,
            ErrorKind::Os => E::OSError,
            ErrorKind::Unsupported => E::NotImplementedError,
            ErrorKind::Runtime => E::RuntimeError,
            ErrorKind::Exit | ErrorKind::Ended => E::SystemExit,
        }
    }

    /// The other names Python binds some of them under: old names for
    /// OSError.
    pub(crate) const ALIASES: [(&'static str, ExceptionClass); 2] = [
        ("IOError", ExceptionClass::OSError),
        ("EnvironmentError", ExceptionClass::OSError),
    ];
}

impl std::fmt::Display for ExceptionClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::ExceptionClass;

    #[test]
    fn each_is_in_its_place_after_its_base() {
        for (at, class) in ExceptionClass::ALL.into_iter().enumerate() {
            assert_eq!(class.index(), at, "{class}");
            if let Some(base) = class.base() {
                assert!(base.index() < at, "{class} before {base}");
            }
        }
    }
}

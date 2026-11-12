//! The mode a file is opened in, parsed.

use crate::library::file_form::FileForm;
use crate::library::file_opening::FileOpening;

/// The mode a file is opened in: what `open`'s mode string says, parsed
/// once where the program gives it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FileMode {
    pub opening: FileOpening,
    /// `+`: open to read and to write.
    pub update: bool,
    pub form: FileForm,
}

impl FileMode {
    /// `open`'s mode string, parsed; or what CPython's `ValueError` says
    /// of one it refuses.
    pub(crate) fn parse(spelled: &str) -> Result<FileMode, String> {
        let mut opening = None;
        let mut openings = 0;
        let (mut update, mut binary, mut text) = (false, false, false);
        for (n, c) in spelled.char_indices() {
            // Each letter at most once, and only these.
            if !"rwaxb+t".contains(c) || spelled[n + c.len_utf8()..].contains(c) {
                return Err(format!("invalid mode: '{spelled}'"));
            }
            match c {
                '+' => update = true,
                'b' => binary = true,
                't' => text = true,
                _ => {
                    opening = FileOpening::from_letter(c);
                    openings += 1;
                }
            }
        }
        if text && binary {
            return Err("can't have text and binary mode at once".into());
        }
        if openings > 1 {
            return Err("must have exactly one of create/read/write/append mode".into());
        }
        let Some(opening) = opening else {
            return Err(
                "Must have exactly one of create/read/write/append mode and at most one plus"
                    .into(),
            );
        };
        Ok(FileMode {
            opening,
            update,
            form: if binary {
                FileForm::Binary
            } else {
                FileForm::Text(spelled.into())
            },
        })
    }

    /// A stream opened only to read (standard input, a pipe) or only to
    /// write (standard output and error).
    pub(crate) fn stream(opening: FileOpening, binary: bool) -> FileMode {
        let spelled = if opening == FileOpening::Read {
            "r"
        } else {
            "w"
        };
        FileMode {
            opening,
            update: false,
            form: if binary {
                FileForm::Binary
            } else {
                FileForm::Text(spelled.into())
            },
        }
    }

    pub(crate) fn binary(&self) -> bool {
        self.form == FileForm::Binary
    }

    /// Opened to write (`w`, `a` or `x`), where writes go. A file opened
    /// `r+` is read here, not written.
    pub(crate) fn writing(&self) -> bool {
        self.opening != FileOpening::Read
    }

    /// Whether it can be read: opened to read, or with `+`.
    pub(crate) fn readable(&self) -> bool {
        self.opening == FileOpening::Read || self.update
    }

    /// The mode as `mode` reports it: a text file's as the program wrote
    /// it, and a binary file's as CPython spells it, so `wb+` reports
    /// `rb+`.
    pub(crate) fn reported(&self) -> String {
        match &self.form {
            FileForm::Text(spelled) => spelled.to_string(),
            FileForm::Binary => {
                let plus = if self.update { "+" } else { "" };
                match self.opening {
                    FileOpening::Create => format!("xb{plus}"),
                    FileOpening::Append => format!("ab{plus}"),
                    _ if self.update => "rb+".into(),
                    FileOpening::Read => "rb".into(),
                    FileOpening::Write => "wb".into(),
                }
            }
        }
    }

    /// The io classes a file of this mode is an instance of, its own
    /// first: a text file is a TextIOWrapper, and a binary one a
    /// BufferedReader, BufferedWriter or (with `+`) BufferedRandom.
    pub(crate) fn classes(&self) -> &'static [&'static str] {
        match (&self.form, self.update, self.opening) {
            (FileForm::Text(_), _, _) => &["TextIOWrapper", "TextIOBase", "IOBase"],
            (FileForm::Binary, true, _) => &["BufferedRandom", "BufferedIOBase", "IOBase"],
            (FileForm::Binary, false, FileOpening::Read) => {
                &["BufferedReader", "BufferedIOBase", "IOBase"]
            }
            (FileForm::Binary, false, _) => &["BufferedWriter", "BufferedIOBase", "IOBase"],
        }
    }
}

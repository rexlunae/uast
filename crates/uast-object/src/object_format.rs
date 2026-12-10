use std::fmt;

/// The container format of an object file, which is also the name of its grammar
/// (`code:elf`, `code:mach-o`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ObjectFormat {
    Elf,
    Pe,
    Coff,
    MachO,
    Xcoff,
}

impl ObjectFormat {
    /// The format's name, as a grammar name.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            ObjectFormat::Elf => "elf",
            ObjectFormat::Pe => "pe",
            ObjectFormat::Coff => "coff",
            ObjectFormat::MachO => "mach-o",
            ObjectFormat::Xcoff => "xcoff",
        }
    }
}

impl fmt::Display for ObjectFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

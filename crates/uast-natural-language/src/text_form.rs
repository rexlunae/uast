use serde::{Deserialize, Serialize};

/// How a text is laid out, as far as its line breaks go.
///
/// A line break means different things in different texts, and the parser
/// cannot tell which without being told. In prose it is whitespace between
/// sentences, so a sentence may run across it. In verse it *is* the unit: the
/// line break is content, and a line that ends without a full stop is still a
/// complete line. Reading verse as prose loses exactly that distinction --
/// every line becomes its own "sentence" (UAX #29 ends a segment at a line
/// break), so a translator is handed fragments and reports that it found
/// prose but no words to translate.
///
/// This is a closed set, so it is a type rather than a `String` (AGENTS.md,
/// "Types over strings").
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextForm {
    /// Lines are whitespace; sentences may span them. The default reading.
    #[default]
    Prose,
    /// Line breaks delimit `Line`s, and blank lines separate `Stanza`s.
    Verse,
}

impl TextForm {
    /// The wire and attribute name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Prose => "Prose",
            Self::Verse => "Verse",
        }
    }

    /// The form named `name`, or `None` when it is not a form.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Prose" => Some(Self::Prose),
            "Verse" => Some(Self::Verse),
            _ => None,
        }
    }
}

impl std::fmt::Display for TextForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.name())
    }
}

impl std::str::FromStr for TextForm {
    type Err = UnknownTextForm;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::from_name(name).ok_or_else(|| UnknownTextForm {
            name: name.to_owned(),
        })
    }
}

/// A text form name that is not one of [`TextForm`]'s variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownTextForm {
    pub name: String,
}

impl std::fmt::Display for UnknownTextForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "unknown text form: {}", self.name)
    }
}

impl std::error::Error for UnknownTextForm {}

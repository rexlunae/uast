use super::TagClass;

/// An ASN.1 tag: a class and a number. Whether the element is constructed is
/// a fact about its encoding, not its tag, so matching a tag ignores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tag {
    pub class: TagClass,
    pub number: u32,
}

impl Tag {
    /// A universal type: 2 is INTEGER, 16 SEQUENCE.
    pub const fn universal(number: u32) -> Self {
        Self {
            class: TagClass::Universal,
            number,
        }
    }

    /// An application tag: `[APPLICATION 0]`.
    pub const fn application(number: u32) -> Self {
        Self {
            class: TagClass::Application,
            number,
        }
    }

    /// A context-specific tag: `[0]`.
    pub const fn context(number: u32) -> Self {
        Self {
            class: TagClass::Context,
            number,
        }
    }

    /// The universal type's name, in snake case, when this tag is one.
    pub const fn universal_name(self) -> Option<&'static str> {
        if !matches!(self.class, TagClass::Universal) {
            return None;
        }
        Some(match self.number {
            0 => "end_of_contents",
            1 => "boolean",
            2 => "integer",
            3 => "bit_string",
            4 => "octet_string",
            5 => "null",
            6 => "object_identifier",
            7 => "object_descriptor",
            8 => "external",
            9 => "real",
            10 => "enumerated",
            11 => "embedded_pdv",
            12 => "utf8_string",
            13 => "relative_oid",
            14 => "time",
            16 => "sequence",
            17 => "set",
            18 => "numeric_string",
            19 => "printable_string",
            20 => "teletex_string",
            21 => "videotex_string",
            22 => "ia5_string",
            23 => "utc_time",
            24 => "generalized_time",
            25 => "graphic_string",
            26 => "visible_string",
            27 => "general_string",
            28 => "universal_string",
            29 => "character_string",
            30 => "bmp_string",
            31 => "date",
            32 => "time_of_day",
            33 => "date_time",
            34 => "duration",
            _ => return None,
        })
    }
}

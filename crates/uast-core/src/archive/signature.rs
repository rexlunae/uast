//! Where a format states itself, when it states itself at all.

/// Where a file format's signature sits.
///
/// A signature is not always at the start of a file, and a format that says *where*
/// its own signature is says more than one that leaves the question to whoever is
/// sniffing: a GUID table's header is the disk's *second* sector, a disc's first
/// descriptor is at 32 KiB, and a virtual disk states itself in a footer at the end.
/// The position is part of the fact, so it is part of the type.
///
/// A format may have more than one signature — a virtual disk that carries a copy at
/// each end, an image format with two spellings — so a format answers with a slice
/// ([`FileFormat::signatures`]).
///
/// [`FileFormat::signatures`]: crate::FileFormat::signatures
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Signature {
    /// At the start of the file.
    Head(&'static [u8]),
    /// At a fixed offset from the start, after a structure the format puts first.
    At { offset: u64, bytes: &'static [u8] },
    /// In the file's last bytes: `offset_from_end` back from the end, in a footer.
    ///
    /// A footer is anchored to the end rather than to an offset because the payload in
    /// front of it is as long as the disk is, so nothing before it has a fixed address.
    Footer {
        offset_from_end: u64,
        bytes: &'static [u8],
    },
}

impl Signature {
    /// How many bytes from the start of a file this signature needs to answer.
    ///
    /// A footer needs none: its bytes are at the end, and a prefix cannot hold them.
    pub const fn needs_head(&self) -> u64 {
        match self {
            Self::Head(bytes) => bytes.len() as u64,
            Self::At { offset, bytes } => *offset + bytes.len() as u64,
            Self::Footer { .. } => 0,
        }
    }

    /// How far back from the end of a file this signature reaches.
    ///
    /// A window of this many bytes holds the signature at its *start*, because the
    /// signature's bytes run from that offset toward the end of the file: a VHD footer's
    /// cookie is eight bytes long and begins 512 bytes before the end, so 512 bytes of
    /// window already hold all of it.
    pub const fn needs_footer(&self) -> u64 {
        match self {
            Self::Head(_) | Self::At { .. } => 0,
            Self::Footer {
                offset_from_end, ..
            } => *offset_from_end,
        }
    }

    /// Whether a prefix begins with this signature.
    pub fn matches_head(&self, head: &[u8]) -> bool {
        match self {
            Self::Head(bytes) => head.starts_with(bytes),
            Self::At { offset, bytes } => {
                let offset = usize::try_from(*offset).ok();
                offset.is_some_and(|offset| head.get(offset..offset + bytes.len()) == Some(bytes))
            }
            Self::Footer { .. } => false,
        }
    }

    /// Whether the file's last bytes hold this signature.
    ///
    /// `footer` is the *end* of the file, as many bytes as the caller read; the
    /// signature's own `offset_from_end` is measured from the very end, so a footer is
    /// found in a window that reaches the end or not at all.
    pub fn matches_footer(&self, footer: &[u8]) -> bool {
        let Self::Footer {
            offset_from_end,
            bytes,
        } = self
        else {
            return false;
        };
        let Ok(offset) = usize::try_from(*offset_from_end) else {
            return false;
        };
        if footer.len() < offset {
            return false;
        }

        footer[footer.len() - offset..]
            .get(..bytes.len())
            .is_some_and(|found| found == *bytes)
    }

    /// Whether either end holds this signature.
    pub fn matches(&self, head: &[u8], footer: &[u8]) -> bool {
        self.matches_head(head) || self.matches_footer(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::Signature;

    const GPT: Signature = Signature::At {
        offset: 512,
        bytes: b"EFI PART",
    };
    const QCOW2: Signature = Signature::Head(b"QFI\xfb");
    const VHD: Signature = Signature::Footer {
        offset_from_end: 512,
        bytes: b"conectix",
    };

    #[test]
    fn a_signature_says_how_much_of_each_end_it_needs() {
        assert_eq!(QCOW2.needs_head(), 4);
        assert_eq!(QCOW2.needs_footer(), 0);
        // A GUID table's header is its second sector.
        assert_eq!(GPT.needs_head(), 520);
        assert_eq!(GPT.needs_footer(), 0);
        // A footer is 512 bytes of footer, so five hundred and twelve from the end holds
        // its cookie at the start of the window.
        assert_eq!(VHD.needs_head(), 0);
        assert_eq!(VHD.needs_footer(), 512);
    }

    #[test]
    fn a_signature_only_answers_for_the_end_it_names() {
        let mut gpt = vec![0u8; 1024];
        gpt[512..520].copy_from_slice(b"EFI PART");

        assert!(GPT.matches_head(&gpt));
        assert!(GPT.matches(&gpt, &[]));
        // The same bytes at the end are not a boot record of anything: the position is
        // the fact, not the string.
        assert!(!GPT.matches_footer(&gpt));
        assert!(
            !GPT.matches_head(&gpt[..519]),
            "a short prefix cannot answer"
        );
        assert!(!GPT.matches_head(b"EFI PART"), "byte 512 is not byte 0");

        let mut fixed = vec![0u8; 4096];
        fixed.extend_from_slice(b"conectix");
        fixed.extend_from_slice(&vec![0u8; 504]);
        let footer = &fixed[fixed.len() - 520..];

        assert!(VHD.matches_footer(footer));
        assert!(!VHD.matches_head(b"conectix"), "a footer is not a prefix");
        // A window shorter than the footer cannot hold it: the cookie would be outside.
        assert!(
            !VHD.matches_footer(&fixed[fixed.len() - 511..]),
            "a window that does not reach the footer cannot hold it"
        );
        assert!(
            !VHD.matches_head(&fixed),
            "the cookie 512 bytes before the end is not the start"
        );

        // A window of exactly what the signature says it needs holds it at the start, and a
        // window that is longer holds it at the same place measured from the end.
        assert_eq!(VHD.needs_footer(), 512);
        assert!(VHD.matches_footer(&fixed[fixed.len() - 512..]));
        assert!(VHD.matches_footer(&fixed[fixed.len() - 520..]));
        assert!(VHD.matches_footer(&fixed));

        assert!(QCOW2.matches_head(b"QFI\xfbbinary"));
        assert!(!QCOW2.matches_head(b"QFI"), "three bytes are not four");
    }
}

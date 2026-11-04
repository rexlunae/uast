use crate::archive::FormatFamily;
use serde::{Deserialize, Serialize};

/// A file format an archive entry can hold.
///
/// The set covers the formats a corpus of documents, images, media and model
/// checkpoints uses. Each one answers three questions a reader asks first: what
/// extension it is written with ([`FileFormat::extension`]), what the file opens
/// with ([`FileFormat::of_magic`]), and whether the bytes are a container of
/// entries or a single stream ([`FileFormat::family`]).
///
/// The formats the checkpoints under `/tank/share/models` are stored in are here
/// too, because they are the ones whose structure could be read off directly:
/// [`FileFormat::Gguf`] opens with `GGUF`, a 32-bit version, a 64-bit tensor
/// count and a 64-bit key–value count before its metadata, and
/// [`FileFormat::Safetensors`] opens with a 64-bit little-endian header length —
/// 146 416 for the first shard of DS41-mini — followed by a JSON header naming
/// each tensor's dtype, shape and byte offsets.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FileFormat {
    /// A zip archive, and the Office and OpenDocument formats built on it.
    Zip,
    Docx,
    Xlsx,
    Pptx,
    Odt,
    Ods,
    Odp,
    /// A tar archive, whose entries follow the metadata blocks.
    Tar,
    /// A single compressed stream.
    Gzip,
    Bzip2,
    Xz,
    /// Text that parses into a tree.
    Json,
    Yaml,
    Xml,
    Svg,
    Markdown,
    /// A page description.
    Pdf,
    PostScript,
    /// A raster image.
    Png,
    Jpeg,
    Gif,
    Webp,
    Tiff,
    Bmp,
    Ico,
    /// A sound stream.
    Wav,
    Flac,
    Mp3,
    Ogg,
    /// A moving picture.
    Mp4,
    Matroska,
    Webm,
    Avi,
    QuickTime,
    /// A tensor table over a payload.
    Gguf,
    Safetensors,
    /// A format outside this set, which names its own family.
    Other {
        name: String,
        family: FormatFamily,
    },
}

impl FileFormat {
    /// The canonical extension, without the dot.
    pub fn extension(&self) -> Option<&'static str> {
        Some(match self {
            Self::Zip => "zip",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Odt => "odt",
            Self::Ods => "ods",
            Self::Odp => "odp",
            Self::Tar => "tar",
            Self::Gzip => "gz",
            Self::Bzip2 => "bz2",
            Self::Xz => "xz",
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Xml => "xml",
            Self::Svg => "svg",
            Self::Markdown => "md",
            Self::Pdf => "pdf",
            Self::PostScript => "ps",
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
            Self::Tiff => "tiff",
            Self::Bmp => "bmp",
            Self::Ico => "ico",
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Mp3 => "mp3",
            Self::Ogg => "ogg",
            Self::Mp4 => "mp4",
            Self::Matroska => "mkv",
            Self::Webm => "webm",
            Self::Avi => "avi",
            Self::QuickTime => "mov",
            Self::Gguf => "gguf",
            Self::Safetensors => "safetensors",
            Self::Other { .. } => return None,
        })
    }

    /// Parses a file extension, with or without the leading dot.
    pub fn of_extension(extension: &str) -> Option<Self> {
        let extension = extension.trim_start_matches('.').to_ascii_lowercase();
        Some(match extension.as_str() {
            "zip" => Self::Zip,
            "docx" => Self::Docx,
            "xlsx" => Self::Xlsx,
            "pptx" => Self::Pptx,
            "odt" => Self::Odt,
            "ods" => Self::Ods,
            "odp" => Self::Odp,
            "tar" => Self::Tar,
            "gz" | "gzip" => Self::Gzip,
            "bz2" | "bzip2" => Self::Bzip2,
            "xz" => Self::Xz,
            "json" => Self::Json,
            "yaml" | "yml" => Self::Yaml,
            "xml" => Self::Xml,
            "svg" => Self::Svg,
            "md" | "markdown" => Self::Markdown,
            "pdf" => Self::Pdf,
            "ps" | "eps" => Self::PostScript,
            "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            "gif" => Self::Gif,
            "webp" => Self::Webp,
            "tif" | "tiff" => Self::Tiff,
            "bmp" => Self::Bmp,
            "ico" => Self::Ico,
            "wav" => Self::Wav,
            "flac" => Self::Flac,
            "mp3" => Self::Mp3,
            "ogg" | "oga" | "opus" => Self::Ogg,
            "mp4" | "m4v" => Self::Mp4,
            "mkv" => Self::Matroska,
            "webm" => Self::Webm,
            "avi" => Self::Avi,
            "mov" => Self::QuickTime,
            "gguf" => Self::Gguf,
            "safetensors" => Self::Safetensors,
            _ => return None,
        })
    }

    /// Parses the format from a file name or path.
    ///
    /// Only the last extension counts, so `bundle.tar.gz` is the gzip stream
    /// around an archive, and `model.safetensors.index.json` is JSON.
    pub fn of_path(path: &str) -> Option<Self> {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let (_, extension) = name.rsplit_once('.')?;
        Self::of_extension(extension)
    }
}

impl FileFormat {
    /// The family of layouts this format belongs to.
    pub fn family(&self) -> FormatFamily {
        match self {
            Self::Zip
            | Self::Docx
            | Self::Xlsx
            | Self::Pptx
            | Self::Odt
            | Self::Ods
            | Self::Odp
            | Self::Tar => FormatFamily::Container,
            Self::Gzip | Self::Bzip2 | Self::Xz => FormatFamily::Compressed,
            Self::Json | Self::Yaml | Self::Xml | Self::Svg | Self::Markdown => FormatFamily::Text,
            Self::Pdf | Self::PostScript => FormatFamily::Document,
            Self::Png
            | Self::Jpeg
            | Self::Gif
            | Self::Webp
            | Self::Tiff
            | Self::Bmp
            | Self::Ico => FormatFamily::Raster,
            Self::Wav | Self::Flac | Self::Mp3 | Self::Ogg => FormatFamily::Audio,
            Self::Mp4 | Self::Matroska | Self::Webm | Self::Avi | Self::QuickTime => {
                FormatFamily::Video
            }
            Self::Gguf | Self::Safetensors => FormatFamily::Weights,
            Self::Other { family, .. } => *family,
        }
    }

    /// Whether the file is a set of named entries, so the UAST for it is an
    /// [`Archive`](crate::Archive) rather than a document.
    pub fn is_container(&self) -> bool {
        self.family() == FormatFamily::Container
    }

    /// The format whose signature opens `bytes`, when one does.
    ///
    /// A file built on another container reports the container it is built on: a
    /// `.docx` opens like a zip, and what tells the Office formats apart is the
    /// entry list rather than the signature, so [`FileFormat::of_path`] answers
    /// for those. Formats with no signature — YAML, Markdown — are only
    /// recognized from their extension.
    pub fn of_magic(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"%PDF-") {
            return Some(Self::Pdf);
        }
        if bytes.starts_with(b"%!PS") {
            return Some(Self::PostScript);
        }
        // The checkpoint format: `GGUF`, then version, tensor count and
        // key-value count.
        if bytes.starts_with(b"GGUF") {
            return Some(Self::Gguf);
        }
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(Self::Png);
        }
        if bytes.starts_with(b"\xff\xd8\xff") {
            return Some(Self::Jpeg);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(Self::Gif);
        }
        if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
            return Some(Self::Tiff);
        }
        if bytes.starts_with(b"\0\0\x01\0") {
            return Some(Self::Ico);
        }
        if bytes.starts_with(b"fLaC") {
            return Some(Self::Flac);
        }
        if bytes.starts_with(b"OggS") {
            return Some(Self::Ogg);
        }
        if bytes.starts_with(b"ID3") {
            return Some(Self::Mp3);
        }
        if bytes.starts_with(b"BZh") {
            return Some(Self::Bzip2);
        }
        if bytes.starts_with(b"\x1f\x8b") {
            return Some(Self::Gzip);
        }
        if bytes.starts_with(b"\xfd7zXZ\0") {
            return Some(Self::Xz);
        }
        if bytes.starts_with(b"PK\x03\x04")
            || bytes.starts_with(b"PK\x05\x06")
            || bytes.starts_with(b"PK\x07\x08")
        {
            return Some(Self::Zip);
        }
        if bytes.starts_with(b"\x1aE\xdf\xa3") {
            return Some(Self::Matroska);
        }
        // A bitmap's `BM` is too common to trust on its own, so the two zero
        // reserved words after the file size have to be there too.
        if bytes.starts_with(b"BM") && bytes.get(6..10) == Some(b"\0\0\0\0".as_slice()) {
            return Some(Self::Bmp);
        }
        if bytes.starts_with(b"<?xml") {
            return Some(Self::Xml);
        }
        if bytes.starts_with(b"<svg") {
            return Some(Self::Svg);
        }

        // Containers that carry their signature part-way in.
        if bytes
            .get(257..)
            .is_some_and(|rest| rest.starts_with(b"ustar"))
        {
            return Some(Self::Tar);
        }
        if bytes.starts_with(b"RIFF") {
            let tag = bytes.get(8..12)?;
            if tag.starts_with(b"WEBP") {
                return Some(Self::Webp);
            }
            if tag.starts_with(b"WAVE") {
                return Some(Self::Wav);
            }
            if tag.starts_with(b"AVI ") {
                return Some(Self::Avi);
            }
            return None;
        }
        if bytes.get(4..8).is_some_and(|tag| tag.starts_with(b"ftyp")) {
            let brand = bytes.get(8..12)?;
            if brand.starts_with(b"qt  ") {
                return Some(Self::QuickTime);
            }
            return Some(Self::Mp4);
        }

        // A safetensors file opens with the little-endian length of its JSON
        // header, and that header opens with a brace.
        if bytes
            .first_chunk::<8>()
            .is_some_and(|length| u64::from_le_bytes(*length) > 0 && bytes.get(8) == Some(&b'{'))
        {
            return Some(Self::Safetensors);
        }

        // Whatever is left and opens with a brace or a bracket is JSON.
        let first = bytes.iter().position(|byte| !byte.is_ascii_whitespace())?;
        if matches!(bytes[first], b'{' | b'[') {
            return Some(Self::Json);
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::FileFormat;
    use crate::archive::FormatFamily;

    #[test]
    fn signatures_identify_the_formats() {
        let signatures: [(&[u8], FileFormat); 26] = [
            (b"%PDF-1.7", FileFormat::Pdf),
            (b"%!PS-Adobe-3.0", FileFormat::PostScript),
            (b"\x89PNG\r\n\x1a\n", FileFormat::Png),
            (b"\xff\xd8\xff\xe0", FileFormat::Jpeg),
            (b"GIF89a", FileFormat::Gif),
            (b"II*\0", FileFormat::Tiff),
            (b"\0\0\x01\0", FileFormat::Ico),
            (b"fLaC", FileFormat::Flac),
            (b"OggS", FileFormat::Ogg),
            (b"ID3\x03", FileFormat::Mp3),
            (b"BZh9", FileFormat::Bzip2),
            (b"\x1f\x8b\x08", FileFormat::Gzip),
            (b"\xfd7zXZ\0", FileFormat::Xz),
            (b"PK\x03\x04", FileFormat::Zip),
            (b"\x1aE\xdf\xa3", FileFormat::Matroska),
            (b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0", FileFormat::Bmp),
            (b"<?xml version=", FileFormat::Xml),
            (b"<svg xmlns=", FileFormat::Svg),
            (b"RIFF\0\0\0\0WEBPVP8 ", FileFormat::Webp),
            (b"RIFF\0\0\0\0WAVEfmt ", FileFormat::Wav),
            (b"RIFF\0\0\0\0AVI LIST", FileFormat::Avi),
            (b"\0\0\0\x18ftypmp42", FileFormat::Mp4),
            (b"\0\0\0\x14ftypqt  ", FileFormat::QuickTime),
            (b"{\n  \"version\"", FileFormat::Json),
            (b"  \n[1, 2]", FileFormat::Json),
            (b"GGUF\x03\0\0\0", FileFormat::Gguf),
        ];

        for (bytes, expected) in signatures {
            assert_eq!(
                FileFormat::of_magic(bytes).as_ref(),
                Some(&expected),
                "{expected:?}"
            );
        }
    }

    #[test]
    fn a_tar_signature_sits_after_the_first_entry_header() {
        // The ustar magic shares its field with the name and mode, so it is not
        // at the start of the file.
        let mut tar = vec![0u8; 512];
        tar[257..262].copy_from_slice(b"ustar");

        assert_eq!(FileFormat::of_magic(&tar), Some(FileFormat::Tar));
    }

    #[test]
    fn the_checkpoint_formats_are_recognized_by_their_headers() {
        // A GGUF file opens with the magic, then a 32-bit version.
        assert_eq!(
            FileFormat::of_magic(b"GGUF\x03\0\0\0"),
            Some(FileFormat::Gguf)
        );

        // A safetensors shard opens with its JSON header length as a
        // little-endian u64: 146,416 bytes in the first shard of DS41-mini.
        let mut shard = (146_416u64).to_le_bytes().to_vec();
        shard.push(b'{');
        assert_eq!(FileFormat::of_magic(&shard), Some(FileFormat::Safetensors));
    }

    #[test]
    fn extensions_round_trip() {
        for format in [
            FileFormat::Zip,
            FileFormat::Docx,
            FileFormat::Xlsx,
            FileFormat::Pptx,
            FileFormat::Odt,
            FileFormat::Ods,
            FileFormat::Odp,
            FileFormat::Tar,
            FileFormat::Gzip,
            FileFormat::Bzip2,
            FileFormat::Xz,
            FileFormat::Json,
            FileFormat::Yaml,
            FileFormat::Xml,
            FileFormat::Svg,
            FileFormat::Markdown,
            FileFormat::Pdf,
            FileFormat::PostScript,
            FileFormat::Png,
            FileFormat::Jpeg,
            FileFormat::Gif,
            FileFormat::Webp,
            FileFormat::Tiff,
            FileFormat::Bmp,
            FileFormat::Ico,
            FileFormat::Wav,
            FileFormat::Flac,
            FileFormat::Mp3,
            FileFormat::Ogg,
            FileFormat::Mp4,
            FileFormat::Matroska,
            FileFormat::Webm,
            FileFormat::Avi,
            FileFormat::QuickTime,
            FileFormat::Gguf,
            FileFormat::Safetensors,
        ] {
            let extension = format.extension().expect("a known format has an extension");
            assert_eq!(
                FileFormat::of_extension(extension),
                Some(format),
                "{extension}"
            );
        }
    }

    #[test]
    fn a_path_uses_its_last_extension() {
        assert_eq!(FileFormat::of_path("bundle.tar.gz"), Some(FileFormat::Gzip));
        assert_eq!(
            FileFormat::of_path("model.safetensors.index.json"),
            Some(FileFormat::Json)
        );
        assert_eq!(
            FileFormat::of_path("docs/README.md"),
            Some(FileFormat::Markdown)
        );
        assert_eq!(FileFormat::of_path("README"), None);
    }

    #[test]
    fn containers_are_the_formats_that_expand_into_an_archive() {
        for format in [
            FileFormat::Zip,
            FileFormat::Docx,
            FileFormat::Xlsx,
            FileFormat::Pptx,
            FileFormat::Odt,
            FileFormat::Ods,
            FileFormat::Odp,
            FileFormat::Tar,
        ] {
            assert!(format.is_container(), "{format:?}");
            assert_eq!(format.family(), FormatFamily::Container);
        }
        assert!(!FileFormat::Gzip.is_container());
        assert!(!FileFormat::Json.is_container());
    }

    #[test]
    fn a_format_outside_the_set_names_its_own_family() {
        let custom = FileFormat::Other {
            name: "djvu".to_string(),
            family: FormatFamily::Raster,
        };

        assert_eq!(custom.extension(), None);
        assert_eq!(custom.family(), FormatFamily::Raster);
        assert!(!custom.is_container());
    }

    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn the_checkpoints_are_detected_from_the_files_themselves() {
        use std::io::Read;

        let head = |path: &str| -> Option<Vec<u8>> {
            let mut buffer = [0u8; 64];
            let mut file = std::fs::File::open(path).ok()?;
            file.read_exact(&mut buffer).ok()?;
            Some(buffer.to_vec())
        };

        let checkpoints = [
            (
                "/tank/share/models/Qwen3.8-27B/Qwen3.8-27B-Q3_K_M.gguf",
                FileFormat::Gguf,
            ),
            (
                "/tank/share/models/DS41-mini/model-00001-of-00035.safetensors",
                FileFormat::Safetensors,
            ),
            ("/tank/share/models/tokenizer.json", FileFormat::Json),
        ];
        for (path, expected) in checkpoints {
            let Some(head) = head(path) else { continue };
            assert_eq!(
                FileFormat::of_magic(&head).as_ref(),
                Some(&expected),
                "{path}"
            );
        }
    }
}

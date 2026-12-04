use crate::archive::{FormatFamily, Signature};
use serde::{Deserialize, Serialize};

/// A file format an archive entry can hold.
///
/// The set covers the formats a corpus of documents, images, media and model
/// checkpoints uses. Each one answers three questions a reader asks first: what
/// extension it is written with ([`FileFormat::extension`]), what the file states
/// itself as ([`FileFormat::signatures`], [`FileFormat::of_signature`]), and whether
/// the bytes are a container of entries or a single stream ([`FileFormat::family`]).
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
    /// A Compound File Binary structured-storage container.
    Cfb,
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
    Avif,
    Heic,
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
    /// A disk's partition table.
    Gpt,
    Mbr,
    /// A disc image's own filesystem.
    Iso9660,
    /// A disk image that maps a virtual disk onto a file.
    Qcow2,
    /// A virtual disk in Microsoft's VHD container: a footer at the end of the file.
    Vhd,
    /// A virtual disk in Microsoft's VHDX container: two headers and a region table.
    Vhdx,
    /// A virtual disk in VirtualBox's VDI container: a comment line, a header, a block map.
    Vdi,
    /// A virtual disk in VMware's VMDK family: a text descriptor and its extents.
    Vmdk,
    /// A compressed read-only filesystem image.
    Squashfs,
    /// A volume of the Linux extended filesystem: ext2, ext3 or ext4.
    Ext4,
    /// A FAT12, FAT16 or FAT32 volume.
    Fat,
    /// GeoJSON (RFC 7946): features and geometry written as JSON.
    GeoJson,
    /// KML: placemarks and geometry written as XML, the format Google Earth reads.
    Kml,
    /// KMZ: a zip archive holding a KML document and the files it refers to.
    Kmz,
    /// GPX: waypoints, routes and tracks written as XML.
    Gpx,
    /// GML: the OGC's XML encoding of features and geometry.
    Gml,
    /// The main file of an ESRI shapefile: a big-endian header, then geometry records.
    Shapefile,
    /// A shapefile's index: the same header, then the offset and length of each record.
    ShapefileIndex,
    /// A GeoPackage: an SQLite database whose header names it as one.
    GeoPackage,
    /// FlatGeobuf: features in FlatBuffers, with an optional packed R-tree index.
    FlatGeobuf,
    /// PMTiles: a single-file archive of map tiles addressed by a Hilbert-ordered directory.
    PmTiles,
    /// A pcap capture: a file header, then each packet with a record header.
    Pcap,
    /// A pcapng capture: sections of blocks, each section in its own byte order.
    Pcapng,
    /// A Sun snoop capture (RFC 1761), the obsolete Solaris format.
    Snoop,
    /// An ELF object, executable, shared library or core file.
    Elf,
    /// A Windows executable or library: an MS-DOS stub whose header points at a
    /// `PE\0\0` signature and a COFF header.
    Pe,
    /// A Mach-O object, executable or library, in either byte order and word size.
    MachO,
    /// A Mach-O universal ("fat") binary: one Mach-O image per processor.
    UniversalMachO,
    /// A static library: a Unix `ar` archive of object files (`.a`, and MSVC's `.lib`).
    StaticLibrary,
    /// A triangle mesh in STL, ASCII (`solid …`) or binary (an 80-byte header,
    /// a count, and 50-byte facets).
    Stl,
    /// A Wavefront OBJ mesh: text lines of vertices, normals and faces.
    Obj,
    /// A PLY polygon file: a text header declaring elements over ASCII or
    /// binary data.
    Ply,
    /// An OFF (Object File Format) mesh: vertex and face counts, then lists.
    Off,
    /// A glTF 2.0 scene as JSON.
    Gltf,
    /// A glTF 2.0 scene in its binary container, GLB.
    Glb,
    /// A STEP exchange file (ISO 10303-21): CAD and BIM data as numbered entities.
    Step,
    /// An IGES file: CAD data in fixed 80-column records.
    Iges,
    /// A 3MF package: a zip of XML parts describing a model for printing.
    ThreeMf,
    /// A Functional Mock-up Unit: a zip holding `modelDescription.xml` and
    /// the binaries or sources that simulate it.
    Fmu,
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
            Self::Cfb => "cfb",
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
            Self::Avif => "avif",
            Self::Heic => "heic",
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
            Self::Elf => "elf",
            Self::Pe => "exe",
            Self::MachO => "dylib",
            Self::UniversalMachO => return None,
            Self::StaticLibrary => "a",
            Self::Safetensors => "safetensors",
            Self::Gpt => "gpt",
            Self::Mbr => "mbr",
            Self::Iso9660 => "iso9660",
            Self::Qcow2 => "qcow2",
            Self::Vhd => "vhd",
            Self::Vhdx => "vhdx",
            Self::Vdi => "vdi",
            Self::Vmdk => "vmdk",
            Self::Squashfs => "squashfs",
            Self::Ext4 => "ext4",
            Self::Fat => "fat",
            Self::GeoJson => "geojson",
            Self::Kml => "kml",
            Self::Kmz => "kmz",
            Self::Gpx => "gpx",
            Self::Gml => "gml",
            Self::Shapefile => "shp",
            Self::ShapefileIndex => "shx",
            Self::GeoPackage => "gpkg",
            Self::FlatGeobuf => "fgb",
            Self::PmTiles => "pmtiles",
            Self::Pcap => "pcap",
            Self::Pcapng => "pcapng",
            Self::Snoop => "snoop",
            Self::Stl => "stl",
            Self::Obj => "obj",
            Self::Ply => "ply",
            Self::Off => "off",
            Self::Gltf => "gltf",
            Self::Glb => "glb",
            Self::Step => "step",
            Self::Iges => "igs",
            Self::ThreeMf => "3mf",
            Self::Fmu => "fmu",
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
            "cfb" | "doc" | "xls" | "ppt" => Self::Cfb,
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
            "avif" => Self::Avif,
            "heic" | "heif" => Self::Heic,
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
            "gpt" => Self::Gpt,
            "mbr" => Self::Mbr,
            "iso" | "iso9660" => Self::Iso9660,
            "qcow2" => Self::Qcow2,
            "vhd" => Self::Vhd,
            "vhdx" => Self::Vhdx,
            "vdi" => Self::Vdi,
            "vmdk" => Self::Vmdk,
            "squashfs" | "sqsh" | "sfs" => Self::Squashfs,
            "ext2" | "ext3" | "ext4" => Self::Ext4,
            "fat" | "vfat" => Self::Fat,
            "geojson" => Self::GeoJson,
            "kml" => Self::Kml,
            "kmz" => Self::Kmz,
            "gpx" => Self::Gpx,
            "gml" => Self::Gml,
            "shp" => Self::Shapefile,
            "shx" => Self::ShapefileIndex,
            "gpkg" => Self::GeoPackage,
            "fgb" => Self::FlatGeobuf,
            "pmtiles" => Self::PmTiles,
            "pcap" => Self::Pcap,
            "pcapng" => Self::Pcapng,
            "snoop" => Self::Snoop,
            "elf" | "so" => Self::Elf,
            "exe" | "dll" | "sys" | "efi" => Self::Pe,
            "dylib" | "bundle" => Self::MachO,
            "a" | "lib" => Self::StaticLibrary,
            "stl" => Self::Stl,
            "obj" => Self::Obj,
            "ply" => Self::Ply,
            "off" => Self::Off,
            "gltf" => Self::Gltf,
            "glb" => Self::Glb,
            "step" | "stp" | "p21" | "ifc" => Self::Step,
            "igs" | "iges" => Self::Iges,
            "3mf" => Self::ThreeMf,
            "fmu" => Self::Fmu,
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
            | Self::Cfb
            | Self::Tar
            | Self::Kmz
            | Self::ThreeMf
            | Self::Fmu => FormatFamily::Container,
            Self::Gzip | Self::Bzip2 | Self::Xz => FormatFamily::Compressed,
            Self::Json
            | Self::Yaml
            | Self::Xml
            | Self::Svg
            | Self::Markdown
            | Self::GeoJson
            | Self::Kml
            | Self::Gpx
            | Self::Gml
            | Self::Obj
            | Self::Off
            | Self::Gltf
            | Self::Step
            | Self::Iges => FormatFamily::Text,
            Self::Stl | Self::Ply | Self::Glb => FormatFamily::Model,
            Self::Pdf | Self::PostScript => FormatFamily::Document,
            Self::Png
            | Self::Jpeg
            | Self::Gif
            | Self::Webp
            | Self::Tiff
            | Self::Bmp
            | Self::Ico
            | Self::Avif
            | Self::Heic => FormatFamily::Raster,
            Self::Wav | Self::Flac | Self::Mp3 | Self::Ogg => FormatFamily::Audio,
            Self::Mp4 | Self::Matroska | Self::Webm | Self::Avi | Self::QuickTime => {
                FormatFamily::Video
            }
            Self::Gguf | Self::Safetensors => FormatFamily::Weights,
            Self::Gpt
            | Self::Mbr
            | Self::Iso9660
            | Self::Qcow2
            | Self::Vhd
            | Self::Vhdx
            | Self::Vdi
            | Self::Vmdk
            | Self::Squashfs
            | Self::Ext4
            | Self::Fat => FormatFamily::Disk,
            Self::Shapefile
            | Self::ShapefileIndex
            | Self::GeoPackage
            | Self::FlatGeobuf
            | Self::PmTiles => FormatFamily::Geospatial,
            Self::Pcap | Self::Pcapng | Self::Snoop => FormatFamily::Capture,
            Self::Elf | Self::Pe | Self::MachO | Self::UniversalMachO | Self::StaticLibrary => {
                FormatFamily::Executable
            }
            Self::Other { family, .. } => *family,
        }
    }

    /// Whether the file is a set of named entries, so the UAST for it is an
    /// [`Archive`](crate::Archive) rather than a document.
    pub fn is_container(&self) -> bool {
        self.family() == FormatFamily::Container
    }

    /// The signatures this format writes, which is empty when it has none.
    ///
    /// A signature here is a fixed byte string at a fixed place, because the position
    /// is part of the fact: a boot record signs byte 510 of a disk, a GUID table's
    /// header is the *second* sector, a disc's first volume descriptor is at 32 KiB,
    /// and a virtual disk states itself in a footer 512 bytes from the end. A format
    /// recognized by a *rule* rather than a string — an XML prolog, an ISO media
    /// brand, a tar header's checksum, a JSON brace — answers none, because no single
    /// string at one place identifies it.
    ///
    /// More than one entry means any of them identifies the format: a VHD writes
    /// `conectix` at the start of a dynamic image and in the footer of every image, and
    /// a GIF has two spellings.
    pub fn signatures(&self) -> &'static [Signature] {
        match self {
            Self::Pdf => &[Signature::Head(b"%PDF-")],
            Self::Elf => &[Signature::Head(b"\x7fELF")],
            Self::StaticLibrary => &[Signature::Head(b"!<arch>\n")],
            // 0xFEEDFACE (32-bit) and 0xFEEDFACF (64-bit), written in the file's own
            // byte order, so each appears both ways round.
            Self::MachO => &[
                Signature::Head(&[0xCE, 0xFA, 0xED, 0xFE]),
                Signature::Head(&[0xCF, 0xFA, 0xED, 0xFE]),
                Signature::Head(&[0xFE, 0xED, 0xFA, 0xCE]),
                Signature::Head(&[0xFE, 0xED, 0xFA, 0xCF]),
            ],
            // A PE file opens with `MZ` like any MS-DOS program, and what makes it PE is
            // the `PE\0\0` its header points to; a universal binary shares 0xCAFEBABE
            // with Java class files. Both are recognized by a rule, so neither declares a
            // fixed string.
            Self::PostScript => &[Signature::Head(b"%!PS")],
            Self::Gguf => &[Signature::Head(b"GGUF")],
            Self::Png => &[Signature::Head(b"\x89PNG\r\n\x1a\n")],
            Self::Jpeg => &[Signature::Head(b"\xff\xd8\xff")],
            Self::Gif => &[Signature::Head(b"GIF87a"), Signature::Head(b"GIF89a")],
            Self::Tiff => &[Signature::Head(b"II*\0"), Signature::Head(b"MM\0*")],
            Self::Ico => &[Signature::Head(b"\0\0\x01\0")],
            Self::Flac => &[Signature::Head(b"fLaC")],
            Self::Ogg => &[Signature::Head(b"OggS")],
            Self::Gzip => &[Signature::Head(b"\x1f\x8b")],
            Self::Bzip2 => &[Signature::Head(b"BZh")],
            Self::Xz => &[Signature::Head(b"\xfd7zXZ\0")],
            Self::Cfb => &[Signature::Head(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1")],
            // Three spellings, because the detector names all three: a local file header, an
            // end-of-central-directory record (which is what an *empty* archive is), and a
            // spanning marker. A declaration that named one would answer differently from the
            // detector for the other two.
            Self::Zip => &[
                Signature::Head(b"PK\x03\x04"),
                Signature::Head(b"PK\x05\x06"),
                Signature::Head(b"PK\x07\x08"),
            ],
            // A GUID table's header is the disk's second sector, and a boot record is
            // the last two bytes of its first one.
            Self::Gpt => &[Signature::At {
                offset: 512,
                bytes: b"EFI PART",
            }],
            Self::Mbr => &[Signature::At {
                offset: 510,
                bytes: &[0x55, 0xAA],
            }],
            // A disc's first volume descriptor is at sector 16, and the type byte at
            // 32 768 says what it is.
            Self::Iso9660 => &[Signature::At {
                offset: 0x8001,
                bytes: b"CD001",
            }],
            Self::Qcow2 => &[Signature::Head(b"QFI\xfb")],
            // A dynamic image begins with a copy of its footer, and every image ends
            // with one — so the footer alone identifies a fixed image, whose payload is
            // a plain disk and can begin with anything.
            Self::Vhd => &[
                Signature::Head(b"conectix"),
                Signature::Footer {
                    offset_from_end: 512,
                    bytes: b"conectix",
                },
            ],
            // The successor states itself at the front instead of in a footer: an identifier, then
            // two headers at fixed offsets that the identifier tells a reader to expect.
            Self::Vhdx => &[Signature::Head(b"vhdxfile")],
            // The first 64 bytes are a line of text naming the tool that wrote the image, so
            // the format's own signature — 0xBEDA107F, little-endian — is at byte 64.
            Self::Vdi => &[Signature::At {
                offset: 0x40,
                bytes: &[0x7F, 0x10, 0xDA, 0xBE],
            }],
            // A sparse extent opens with `KDMV`; a descriptor is a text file, and its first
            // line is the one thing every descriptor writer puts there.
            Self::Vmdk => &[
                Signature::Head(b"KDMV"),
                Signature::Head(b"# Disk DescriptorFile"),
            ],
            // The superblock's magic, 0x73717368 little-endian.
            Self::Squashfs => &[Signature::Head(b"hsqs")],
            // The superblock is 1 024 bytes in, and its magic 0xEF53 is 56 bytes into that.
            Self::Ext4 => &[Signature::At {
                offset: 1080,
                bytes: &[0x53, 0xEF],
            }],
            // A FAT boot sector ends with the same 55 AA a boot record does, so what tells them
            // apart is the type string: at byte 54 for FAT12 and FAT16, at byte 82 for FAT32.
            Self::Fat => &[
                Signature::At {
                    offset: 54,
                    bytes: b"FAT1",
                },
                Signature::At {
                    offset: 82,
                    bytes: b"FAT32",
                },
            ],
            // The file code 9994, big-endian, opens both the main file and its index: the
            // two share a header and only the extension tells them apart, so the signature
            // names the main file.
            Self::Shapefile => &[Signature::Head(&[0x00, 0x00, 0x27, 0x0A])],
            // An SQLite file states its application in a big-endian word at byte 68. `GPKG`
            // is the current id; `GP10` and `GP11` are what versions 1.0 and 1.1 wrote.
            Self::GeoPackage => &[
                Signature::At {
                    offset: 68,
                    bytes: b"GPKG",
                },
                Signature::At {
                    offset: 68,
                    bytes: b"GP10",
                },
                Signature::At {
                    offset: 68,
                    bytes: b"GP11",
                },
            ],
            // `fgb`, the major version 3, `fgb`, then a patch byte that may be anything.
            Self::FlatGeobuf => &[Signature::Head(b"fgb\x03fgb")],
            Self::PmTiles => &[Signature::Head(b"PMTiles")],
            // The magic number is written in the byte order of the machine that wrote the
            // file, so each of the two resolutions has two spellings, and which spelling a
            // file has is how a reader learns its byte order.
            Self::Pcap => &[
                Signature::Head(&[0xA1, 0xB2, 0xC3, 0xD4]),
                Signature::Head(&[0xD4, 0xC3, 0xB2, 0xA1]),
                Signature::Head(&[0xA1, 0xB2, 0x3C, 0x4D]),
                Signature::Head(&[0x4D, 0x3C, 0xB2, 0xA1]),
            ],
            // A section header block's type reads the same in either byte order; the
            // byte-order magic that follows its length is what says which one the section uses.
            Self::Pcapng => &[Signature::Head(&[0x0A, 0x0D, 0x0D, 0x0A])],
            Self::Snoop => &[Signature::Head(b"snoop\0\0\0")],
            Self::Ply => &[Signature::Head(b"ply\n"), Signature::Head(b"ply\r\n")],
            // A GLB container opens with `glTF`, then its version and length.
            Self::Glb => &[Signature::Head(b"glTF")],
            Self::Step => &[Signature::Head(b"ISO-10303-21;")],
            // The first record is a start-section line: `S` in column 73 and the
            // sequence number 1 right-justified in columns 74–80.
            Self::Iges => &[Signature::At {
                offset: 72,
                bytes: b"S      1",
            }],
            _ => &[],
        }
    }

    /// The format these two ends of a file name, when they name one.
    ///
    /// `head` is a prefix and `footer` the *end* of the file — as much of either as the
    /// caller has, since [`Signature::needs_head`] and [`Signature::needs_footer`] say
    /// how much is enough. A footer is asked first: it names the container the rest of
    /// the file is inside, and a fixed VHD's payload is a plain disk that may well open
    /// with a partition table.
    ///
    /// With an empty `footer` this answers exactly what [`FileFormat::of_magic`] does,
    /// because a footer cannot be in a prefix and a prefix cannot hold a footer.
    pub fn of_signature(head: &[u8], footer: &[u8]) -> Option<Self> {
        // The formats whose signature can be at the end. A format is added here when it
        // gains a trailing signature; a `match` on the enum cannot enumerate variants,
        // so the list is written out.
        const TRAILERS: [FileFormat; 1] = [FileFormat::Vhd];

        for format in TRAILERS {
            if format
                .signatures()
                .iter()
                .any(|signature| signature.matches_footer(footer))
            {
                return Some(format);
            }
        }

        Self::of_magic(head)
    }

    /// The format whose signature `bytes` holds, when one does.
    ///
    /// This is a **prefix** check: it is given the start of a file and nothing else, so
    /// it can only answer for formats that state themselves somewhere in that prefix —
    /// which is not the same as the file *opening* with the signature: a boot record
    /// signs byte 510, and a VDI image opens with a line of text and states itself at
    /// byte 64. A virtual disk that
    /// writes its footer at the end of the file cannot be recognized this way at all —
    /// [`FileFormat::of_signature`] takes both ends and is the form to use when the
    /// whole file is at hand. The declared positions are [`FileFormat::signatures`],
    /// and [`Signature::needs_head`] says how long a prefix each one needs: a GUID
    /// table's header is its second sector, and a disc's first descriptor is at
    /// 32 KiB.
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
        // Executables and their libraries. They are asked before the disk formats: an
        // executable may hold 55 AA at byte 510 as code.
        for format in [Self::Elf, Self::StaticLibrary, Self::MachO] {
            if format
                .signatures()
                .iter()
                .any(|signature| signature.matches_head(bytes))
            {
                return Some(format);
            }
        }
        if is_pe(bytes) {
            return Some(Self::Pe);
        }
        if is_universal_macho(bytes) {
            return Some(Self::UniversalMachO);
        }
        // The disk formats declare where their signature sits, because it is at the
        // start of none of them: a boot record signs byte 510, a GUID table is its
        // second sector, a disc's first descriptor is at 32 KiB, and a qcow2 header is
        // at the front. The order matters — a GUID disk carries a boot record too, so
        // the table is asked before the record.
        for format in [
            Self::Cfb,
            // The geospatial containers state a signature of four bytes or more, which no
            // disk format shares, so they are asked before the two-byte boot record can
            // claim a file that happens to hold 55 AA at byte 510.
            Self::Shapefile,
            Self::GeoPackage,
            Self::FlatGeobuf,
            Self::PmTiles,
            // The model formats likewise state four bytes or more, and their binary
            // payloads may hold 55 AA at byte 510.
            Self::Ply,
            Self::Glb,
            Self::Step,
            Self::Iges,
            Self::Gpt,
            // A boot record is two bytes at 510, which any image may hold as data, so the formats
            // that state a longer signature of their own are asked before it.
            Self::Qcow2,
            Self::Vhdx,
            Self::Vdi,
            Self::Vmdk,
            Self::Squashfs,
            // A FAT volume's boot sector is signed like a boot record, so it is asked first.
            Self::Fat,
            Self::Mbr,
            Self::Iso9660,
            Self::Vhd,
            Self::Pcap,
            Self::Pcapng,
            Self::Snoop,
            // Two bytes deep into the volume is the weakest signature here, so it is asked last.
            Self::Ext4,
        ] {
            if format
                .signatures()
                .iter()
                .any(|signature| signature.matches_head(bytes))
            {
                return Some(format);
            }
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
        // ID3 is optional, so an untagged stream is read from its frame header.
        if bytes.starts_with(b"ID3") || is_mpeg_audio_frame(bytes) {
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
        // Matroska and WebM share the EBML header; the DocType element says
        // which of the two a file is.
        if bytes.starts_with(b"\x1aE\xdf\xa3") {
            return match ebml_doc_type(bytes)? {
                "webm" => Some(Self::Webm),
                "matroska" => Some(Self::Matroska),
                _ => None,
            };
        }
        // A bitmap's `BM` is too common to trust on its own, so the two zero
        // reserved words after the file size have to be there too.
        if bytes.starts_with(b"BM") && bytes.get(6..10) == Some(b"\0\0\0\0".as_slice()) {
            return Some(Self::Bmp);
        }
        // A tar entry's name sits in the first bytes of the header, so a tar
        // whose first name looks like markup has to be claimed before the XML
        // branch reads it as a root element.
        if is_tar_header(bytes) {
            return Some(Self::Tar);
        }
        // A document that declares itself or opens with a root element is XML.
        // The declaration and the doctype may both name a document before the
        // root arrives, so either can answer for a prefix that ends early.
        let (declared, doctype, root) = xml_prolog(bytes);
        if declared || bytes.starts_with(b"<") {
            let is = |name: Option<&[u8]>, wanted: &[u8]| {
                name.is_some_and(|name| name.eq_ignore_ascii_case(wanted))
            };
            if is(root, b"svg") {
                return Some(Self::Svg);
            }
            // KML and GPX name themselves by their root element, which may carry a
            // namespace prefix; a prefixed root counts only when the prefix is bound to
            // the format's namespace. GML has no single root — a GML document's root is
            // whatever feature collection its schema defines — so it is found by its
            // extension.
            if let Some(root) = root {
                if is_root_of(bytes, root, b"kml", KML_NAMESPACES) {
                    return Some(Self::Kml);
                }
                if is_root_of(bytes, root, b"gpx", GPX_NAMESPACES) {
                    return Some(Self::Gpx);
                }
            }
            // HTML is outside this set unless the document declares itself, in
            // which case it is XHTML and reads as XML. Either the root or the
            // doctype names it, and a prefix may have only one of the two.
            if !declared && (is(root, b"html") || is(doctype, b"html")) {
                return None;
            }
            return Some(Self::Xml);
        }

        // Containers that carry their signature part-way in.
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
        // The `ftyp` box is the ISO base media container, which carries video,
        // still images and audio alike. It lists a major brand, a minor version
        // and then compatible brands, and any of them may name what a file
        // holds, so the most specific name wins.
        if bytes.get(4..8).is_some_and(|tag| tag.starts_with(b"ftyp")) {
            // The box opens with its length; zero means it runs to the end of the
            // file, and one means a 64-bit length follows the box type.
            let (start, length) = match u32::from_be_bytes(*bytes.first_chunk::<4>()?) {
                0 => (8, bytes.len()),
                1 => {
                    let extended = bytes.get(8..16)?;
                    let length = u64::from_be_bytes(extended.try_into().ok()?);
                    (16, usize::try_from(length).ok()?)
                }
                length => (8, usize::try_from(length).ok()?),
            };
            let brands = bytes
                .get(start..length.min(bytes.len()))
                .unwrap_or_default();
            let mut chunks = brands.chunks(4);
            let major = chunks.next()?;
            // The second chunk is the minor version, not a brand.
            chunks.next();
            let brands: Vec<&[u8]> = std::iter::once(major).chain(chunks).collect();
            if brands
                .iter()
                .any(|brand| brand.starts_with(b"avif") || brand.starts_with(b"avis"))
            {
                return Some(Self::Avif);
            }
            if brands.iter().any(|brand| {
                brand.starts_with(b"heic")
                    || brand.starts_with(b"heix")
                    || brand.starts_with(b"mif1")
            }) {
                return Some(Self::Heic);
            }
            if brands.iter().any(|brand| brand.starts_with(b"qt  ")) {
                return Some(Self::QuickTime);
            }
            if brands.iter().any(|brand| is_mp4_brand(brand)) {
                return Some(Self::Mp4);
            }
            return None;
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

/// Whether `bytes` open a PE file: `MZ`, and at the offset the MS-DOS header gives at
/// byte 0x3C, `PE\0\0`. A prefix too short to reach the signature is not one.
/// Whether `bytes` open a Mach-O universal binary: a 32- or 64-bit fat header in either
/// byte order (`CAFEBABE`, `CAFEBABF`, or swapped), then an architecture count. A Java
/// class file shares `CAFEBABE` but has its version where the count would be, 45 or
/// more, while a universal binary has a handful of architectures.
fn is_universal_macho(bytes: &[u8]) -> bool {
    let (Some(magic), Some(count)) = (bytes.get(..4), bytes.get(4..8)) else {
        return false;
    };
    let count = [count[0], count[1], count[2], count[3]];
    let count = match magic {
        [0xCA, 0xFE, 0xBA, 0xBE | 0xBF] => u32::from_be_bytes(count),
        [0xBE | 0xBF, 0xBA, 0xFE, 0xCA] => u32::from_le_bytes(count),
        _ => return false,
    };
    count < 0x20
}

fn is_pe(bytes: &[u8]) -> bool {
    if !bytes.starts_with(b"MZ") {
        return false;
    }
    let Some(offset) = bytes.get(0x3C..0x40) else {
        return false;
    };
    let offset = u32::from_le_bytes([offset[0], offset[1], offset[2], offset[3]]) as usize;
    bytes
        .get(offset..offset.saturating_add(4))
        .is_some_and(|signature| signature == b"PE\0\0")
}

/// The DocType an EBML header declares: `webm` or `matroska`.
///
/// The DocType element is the identifier `0x42 0x82`, then a one-byte size,
/// then the name as ASCII.
fn ebml_doc_type(bytes: &[u8]) -> Option<&str> {
    let start = bytes.windows(2).position(|window| window == b"\x42\x82")?;
    let rest = bytes.get(start + 2..)?;
    let size = *rest.first()?;
    if size & 0x80 == 0 {
        return None;
    }
    let length = usize::from(size & 0x7f);
    std::str::from_utf8(rest.get(1..1 + length)?).ok()
}

/// Whether `bytes` opens with an MPEG audio Layer III frame header.
///
/// The sync word is eleven set bits, then the version, layer and bitrate fields
/// have to name a layer that exists with a rate inside its table, and the
/// sample-rate index has to be inside its own. Only Layer III is MP3: Layer I
/// and Layer II are different formats, so they are not claimed here.
fn is_mpeg_audio_frame(bytes: &[u8]) -> bool {
    let Some(header) = bytes.first_chunk::<4>() else {
        return false;
    };
    if header[0] != 0xff || header[1] & 0xe0 != 0xe0 {
        return false;
    }
    let version = (header[1] >> 3) & 0b11;
    let layer = (header[1] >> 1) & 0b11;
    let bitrate = header[2] >> 4;
    let sample_rate = (header[2] >> 2) & 0b11;
    version != 0b01 && layer == 0b01 && bitrate != 0b1111 && sample_rate != 0b11
}

/// Skips a declaration such as a doctype, including any internal subset.
///
/// An internal subset sits in `[...]` and can contain a `>`, so the subset is
/// skipped whole before the closing `>` of the declaration is looked for.
fn skip_doctype(bytes: &[u8]) -> Option<&[u8]> {
    let mut depth = 0usize;
    let mut index = 0;
    while let Some(byte) = bytes.get(index) {
        match byte {
            b'[' => depth += 1,
            b']' if depth > 0 => depth -= 1,
            b'>' if depth == 0 => return bytes.get(index + 1..),
            _ => {}
        }
        index += 1;
    }
    None
}

/// Whether `bytes` opens with a tar header.
///
/// The ustar magic sits part-way into a 512-byte header, so matching it alone
/// would claim any text that happens to carry those bytes there. The header is
/// checked as a header: its checksum field has to match the sum of its bytes
/// with the checksum itself read as spaces.
fn is_tar_header(bytes: &[u8]) -> bool {
    const HEADER: usize = 512;
    const MAGIC: usize = 257;
    const MODE: usize = 100;
    const CHECKSUM: usize = 148;
    const WIDTH: usize = 8;

    if !bytes
        .get(MAGIC..)
        .is_some_and(|rest| rest.starts_with(b"ustar"))
    {
        return false;
    }
    // A prefix may end before the header does, as it may for any signature here.
    // What has arrived has to look like a header, and the mode field shows that:
    // it holds an octal number, where ordinary text does not.
    let Some(header) = bytes.get(..HEADER) else {
        return bytes.get(MODE..MODE + WIDTH).is_some_and(is_octal);
    };
    let Some(field) = header
        .get(CHECKSUM..CHECKSUM + WIDTH)
        .and_then(|field| std::str::from_utf8(field).ok())
    else {
        return false;
    };
    let digits = field.trim_matches(|c: char| c == '\0' || c == ' ');
    let Ok(recorded) = i64::from_str_radix(digits, 8) else {
        return false;
    };
    // Tar readers accept a checksum of either the unsigned sum of the header's
    // bytes or the signed one, and the two differ once a byte is above 127.
    let sum = |signed: bool| -> i64 {
        header
            .iter()
            .enumerate()
            .map(|(index, byte)| {
                if (CHECKSUM..CHECKSUM + WIDTH).contains(&index) {
                    i64::from(b' ')
                } else if signed {
                    i64::from(*byte as i8)
                } else {
                    i64::from(*byte)
                }
            })
            .sum()
    };

    recorded == sum(false) || recorded == sum(true)
}

/// Whether a field holds an octal number, as a tar header's numeric fields do.
fn is_octal(field: &[u8]) -> bool {
    let text = String::from_utf8_lossy(field);
    let digits = text.trim_matches(|c: char| c == '\0' || c == ' ');
    !digits.is_empty() && digits.chars().all(|c| ('0'..='7').contains(&c))
}

/// What the prolog of an XML document names before its content begins.
///
/// Returns whether the document declares itself, the name its doctype carries,
/// and the name of its root element. A prefix may end part-way through any of
/// them, in which case the names that had not arrived yet are `None`.
/// The namespaces a KML document's root may be in: OGC KML 2.2, and the Google
/// Earth namespaces of KML 2.0 to 2.2.
const KML_NAMESPACES: &[&[u8]] = &[
    b"http://www.opengis.net/kml/2.2",
    b"http://earth.google.com/kml/2.0",
    b"http://earth.google.com/kml/2.1",
    b"http://earth.google.com/kml/2.2",
];

/// The namespaces a GPX document's root may be in: GPX 1.0 and 1.1.
const GPX_NAMESPACES: &[&[u8]] = &[
    b"http://www.topografix.com/GPX/1/0",
    b"http://www.topografix.com/GPX/1/1",
];

/// Whether `root`, the root element's qualified name as a slice of `bytes`, is the
/// element `local` of a format whose namespaces are `namespaces`.
///
/// An unprefixed root is matched by name, since a default namespace is what the
/// formats' own writers use and a document without one is still the format. A
/// prefixed root is matched only when its own start tag binds that prefix to one
/// of the format's namespaces exactly: a binding on a later element does not reach
/// the root, and a namespace is the whole URI, not a stem of one.
fn is_root_of(bytes: &[u8], root: &[u8], local: &[u8], namespaces: &[&[u8]]) -> bool {
    let Some(colon) = root.iter().position(|&byte| byte == b':') else {
        return root.eq_ignore_ascii_case(local);
    };
    let (prefix, name) = (&root[..colon], &root[colon + 1..]);
    if !name.eq_ignore_ascii_case(local) {
        return false;
    }
    // `root` is a slice of `bytes`, so the start tag's attributes follow it there.
    let after = (root.as_ptr() as usize - bytes.as_ptr() as usize) + root.len();
    let Some(tag) = bytes.get(after..) else {
        return false;
    };
    let mut declaration = b"xmlns:".to_vec();
    declaration.extend_from_slice(prefix);
    start_tag_attributes(tag).any(|(attribute, value)| {
        attribute == declaration.as_slice() && namespaces.contains(&value)
    })
}

/// The attributes of a start tag, given the bytes after its element name: each
/// name and its value without the quotes, up to the `>` or `/>` that ends the tag.
/// A `>` inside a quoted value does not end it.
fn start_tag_attributes(tag: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut rest = tag;
    std::iter::from_fn(move || {
        let start = rest.iter().position(|byte| !byte.is_ascii_whitespace())?;
        rest = &rest[start..];
        if rest.starts_with(b">") || rest.starts_with(b"/") {
            return None;
        }
        let name_end = rest
            .iter()
            .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'=' | b'>' | b'/'))?;
        let name = &rest[..name_end];
        rest = &rest[name_end..];
        let equals = rest.iter().position(|byte| !byte.is_ascii_whitespace())?;
        if rest[equals] != b'=' || name.is_empty() {
            return None;
        }
        rest = &rest[equals + 1..];
        let open = rest.iter().position(|byte| !byte.is_ascii_whitespace())?;
        let quote = rest[open];
        if !matches!(quote, b'"' | b'\'') {
            return None;
        }
        rest = &rest[open + 1..];
        let close = rest.iter().position(|&byte| byte == quote)?;
        let value = &rest[..close];
        rest = &rest[close + 1..];
        Some((name, value))
    })
}

/// What the prolog of an XML document names before its content begins.
///
/// Returns whether the document declares itself, the name its doctype carries,
/// and the name of its root element. A prefix may end part-way through any of
/// them, in which case the names that had not arrived yet are `None`.
fn xml_prolog(bytes: &[u8]) -> (bool, Option<&[u8]>, Option<&[u8]>) {
    let mut declared = false;
    let mut doctype = None;
    let mut rest = bytes;
    loop {
        let Some(start) = rest.iter().position(|byte| !byte.is_ascii_whitespace()) else {
            return (declared, doctype, None);
        };
        rest = &rest[start..];
        if rest.starts_with(b"<?") {
            declared |= rest.starts_with(b"<?xml");
            let Some(after) = skip_until(rest, b"?>") else {
                return (declared, doctype, None);
            };
            rest = after;
            continue;
        }
        if rest.starts_with(b"<!--") {
            let Some(after) = skip_until(rest, b"-->") else {
                return (declared, doctype, None);
            };
            rest = after;
            continue;
        }
        if rest.starts_with(b"<!") {
            // A doctype names the document type before the root arrives.
            let body = rest.strip_prefix(b"<!DOCTYPE").unwrap_or(&rest[2..]);
            doctype = name_of(body);
            let Some(after) = skip_doctype(rest) else {
                return (declared, doctype, None);
            };
            rest = after;
            continue;
        }
        return (
            declared,
            doctype,
            name_of(rest.strip_prefix(b"<").unwrap_or_default()),
        );
    }
}

/// The name a run of bytes starts with, after any white space.
fn name_of(bytes: &[u8]) -> Option<&[u8]> {
    let start = bytes.iter().position(|byte| !byte.is_ascii_whitespace())?;
    let name = &bytes[start..];
    let end = name
        .iter()
        .position(|byte| {
            !(byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':'))
        })
        .unwrap_or(name.len());
    name.get(..end).filter(|name| !name.is_empty())
}

/// Everything after `marker`, when `marker` appears in `bytes`.
fn skip_until<'a>(bytes: &'a [u8], marker: &[u8]) -> Option<&'a [u8]> {
    let end = bytes
        .windows(marker.len())
        .position(|window| window == marker)?;
    bytes.get(end + marker.len()..)
}

/// Whether an ISO base-media brand names MP4 video.
fn is_mp4_brand(brand: &[u8]) -> bool {
    const BRANDS: [&[u8]; 8] = [
        b"isom", b"iso2", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"M4V ",
    ];

    BRANDS.iter().any(|known| brand.starts_with(known))
}

#[cfg(test)]
mod tests {
    use super::FileFormat;
    use crate::archive::{FormatFamily, Signature};

    #[test]
    fn cfb_signature_and_legacy_office_extensions_name_a_container() {
        let mut bytes = vec![0; 512];
        bytes[..8].copy_from_slice(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1");
        bytes[510..].copy_from_slice(&[0x55, 0xaa]);
        assert_eq!(FileFormat::of_magic(&bytes), Some(FileFormat::Cfb));
        assert_eq!(FileFormat::of_path("report.DOC"), Some(FileFormat::Cfb));
        assert_eq!(FileFormat::of_extension("cfb"), Some(FileFormat::Cfb));
        assert!(FileFormat::Cfb.is_container());
        assert_eq!(FileFormat::Cfb.extension(), Some("cfb"));
        assert!(FileFormat::of_magic(&bytes[..7]).is_none());
    }

    /// A VHD footer: the last 512 bytes of any VHD, whatever the image kind.
    fn vhd_footer() -> Vec<u8> {
        let mut footer = vec![0u8; 512];
        footer[..8].copy_from_slice(b"conectix");
        footer[60..64].copy_from_slice(&2u32.to_be_bytes()); // a fixed image
        footer
    }

    #[test]
    fn a_footer_names_a_format_a_prefix_cannot() {
        // A fixed VHD is a raw disk and a footer: its payload is anything at all, so
        // the only place the format states itself is the end.
        let mut fixed = vec![0u8; 4096];
        fixed.extend_from_slice(&vhd_footer());
        let head = &fixed[..4096];
        let footer = &fixed[fixed.len() - 512..];

        assert_eq!(
            FileFormat::of_signature(head, footer),
            Some(FileFormat::Vhd)
        );
        assert_eq!(
            FileFormat::of_magic(head),
            None,
            "a prefix cannot hold a footer"
        );

        // A dynamic image writes a copy of the footer first, so both ends name it.
        let mut dynamic = Vec::new();
        dynamic.extend_from_slice(&vhd_footer());
        dynamic.extend_from_slice(&vec![0u8; 1024]);
        dynamic.extend_from_slice(&vhd_footer());

        assert_eq!(
            FileFormat::of_signature(&dynamic[..512], &dynamic[dynamic.len() - 512..]),
            Some(FileFormat::Vhd)
        );
        assert_eq!(FileFormat::of_magic(b"conectix"), Some(FileFormat::Vhd));
    }

    #[test]
    fn a_cookie_in_the_middle_is_not_a_signature() {
        // The bytes of a footer, in the wrong place, name nothing.
        let mut mentioned = vec![0u8; 4096];
        mentioned[2048..2056].copy_from_slice(b"conectix");

        assert_eq!(FileFormat::of_magic(&mentioned), None);
        assert_eq!(
            FileFormat::of_signature(&mentioned[..4096], &mentioned[mentioned.len() - 512..]),
            None
        );
        // Nor does a headless prefix with no footer. (A prefix that *does* begin with
        // the cookie is indistinguishable from a dynamic image's first copy, which is
        // why it is claimed: that is where the format says the copy sits.)
        assert_eq!(
            FileFormat::of_signature(&[0u8; 8], &[0u8; 512]),
            None,
            "a zeroed image states itself nowhere"
        );
    }

    #[test]
    fn the_trailer_is_asked_before_the_prefix() {
        // A fixed VHD of a partitioned disk opens with a boot record. The footer says
        // the file is a disk image; the prefix alone would have to call it a table.
        let mut fixed = vec![0u8; 4096];
        fixed[510..512].copy_from_slice(&[0x55, 0xAA]);
        fixed.extend_from_slice(&vhd_footer());

        assert_eq!(FileFormat::of_magic(&fixed[..4096]), Some(FileFormat::Mbr));
        assert_eq!(
            FileFormat::of_signature(&fixed[..4096], &fixed[fixed.len() - 512..]),
            Some(FileFormat::Vhd)
        );
    }

    #[test]
    fn a_declared_signature_says_where_it_sits_and_how_much_it_needs() {
        // The position is part of the fact, so the amount of prefix a reader needs is
        // too: a disc's first descriptor is at 32 KiB, a GUID table's is its second
        // sector, and a footer needs no prefix at all.
        let gpt = &FileFormat::Gpt.signatures()[0];
        assert_eq!(gpt.needs_head(), 520);
        assert_eq!(
            gpt,
            &Signature::At {
                offset: 512,
                bytes: b"EFI PART"
            }
        );

        let iso = &FileFormat::Iso9660.signatures()[0];
        assert_eq!(iso.needs_head(), 0x8001 + 5);
        assert_eq!(iso.needs_footer(), 0);

        let vhd = FileFormat::Vhd.signatures();
        assert!(vhd.iter().any(|signature| signature.needs_footer() == 512));
        assert!(vhd.iter().any(|signature| signature.needs_head() == 8));

        // Formats recognized by a rule declare no signature, because no one string at
        // one place identifies them.
        for format in [
            FileFormat::Xml,
            FileFormat::Json,
            FileFormat::Markdown,
            FileFormat::Tar,
            FileFormat::Mp4,
            FileFormat::Safetensors,
        ] {
            assert!(
                format.signatures().is_empty(),
                "{format:?} is recognized by a rule"
            );
        }
        // And a format that is one string at one place declares it.
        assert_eq!(
            FileFormat::Png.signatures(),
            &[Signature::Head(b"\x89PNG\r\n\x1a\n")]
        );
    }

    #[test]
    fn every_declared_signature_identifies_its_own_format() {
        // Both entry points read the same declaration, so a declared signature that
        // names nothing would be a table entry no reader consults.
        let formats = [
            FileFormat::Pdf,
            FileFormat::PostScript,
            FileFormat::Gguf,
            FileFormat::Png,
            FileFormat::Jpeg,
            FileFormat::Gif,
            FileFormat::Tiff,
            FileFormat::Ico,
            FileFormat::Flac,
            FileFormat::Ogg,
            FileFormat::Gzip,
            FileFormat::Bzip2,
            FileFormat::Xz,
            FileFormat::Zip,
            FileFormat::Gpt,
            FileFormat::Mbr,
            FileFormat::Iso9660,
            FileFormat::Qcow2,
            FileFormat::Vhd,
            FileFormat::Vhdx,
            FileFormat::Vdi,
            FileFormat::Vmdk,
            FileFormat::Squashfs,
            FileFormat::Ext4,
            FileFormat::Fat,
            FileFormat::Shapefile,
            FileFormat::GeoPackage,
            FileFormat::FlatGeobuf,
            FileFormat::PmTiles,
            FileFormat::Pcap,
            FileFormat::Pcapng,
            FileFormat::Snoop,
            FileFormat::Elf,
            FileFormat::StaticLibrary,
            FileFormat::MachO,
        ];

        for format in formats {
            let head_signature = format
                .signatures()
                .iter()
                .find(|signature| !matches!(signature, Signature::Footer { .. }));
            let Some(signature) = head_signature else {
                continue;
            };

            // A prefix that holds the signature where it says it sits, zeroes
            // everywhere else, must be named by that format.
            let mut head = vec![0u8; usize::try_from(signature.needs_head()).expect("a length")];
            match signature {
                Signature::Head(bytes) => head[..bytes.len()].copy_from_slice(bytes),
                Signature::At { offset, bytes } => {
                    let offset = usize::try_from(*offset).expect("an offset");
                    head[offset..offset + bytes.len()].copy_from_slice(bytes);
                }
                Signature::Footer { .. } => unreachable!("a footer was filtered out"),
            }

            assert_eq!(
                FileFormat::of_magic(&head),
                Some(format.clone()),
                "{format:?} declares a signature it is not recognized by"
            );
            assert_eq!(
                FileFormat::of_signature(&head, &[]),
                Some(format.clone()),
                "{format:?}"
            );
        }
    }

    #[test]
    fn executables_are_recognized_by_their_headers() {
        assert_eq!(
            FileFormat::of_magic(b"\x7fELF\x02\x01\x01"),
            Some(FileFormat::Elf)
        );
        assert_eq!(
            FileFormat::of_magic(b"!<arch>\nsum.o/"),
            Some(FileFormat::StaticLibrary)
        );
        assert_eq!(
            FileFormat::of_magic(&[0xCF, 0xFA, 0xED, 0xFE, 0x0C, 0, 0, 0x01]),
            Some(FileFormat::MachO)
        );

        let mut pe = vec![0u8; 0x84];
        pe[..2].copy_from_slice(b"MZ");
        pe[0x3C] = 0x80;
        pe[0x80..0x84].copy_from_slice(b"PE\0\0");
        assert_eq!(FileFormat::of_magic(&pe), Some(FileFormat::Pe));
        pe[0x81] = b'X';
        assert_eq!(
            FileFormat::of_magic(&pe),
            None,
            "an MS-DOS program is not PE"
        );

        let universal = [0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 2];
        assert_eq!(
            FileFormat::of_magic(&universal),
            Some(FileFormat::UniversalMachO)
        );
        for fat in [
            [0xCA, 0xFE, 0xBA, 0xBF, 0, 0, 0, 2],
            [0xBE, 0xBA, 0xFE, 0xCA, 2, 0, 0, 0],
            [0xBF, 0xBA, 0xFE, 0xCA, 2, 0, 0, 0],
        ] {
            assert_eq!(FileFormat::of_magic(&fat), Some(FileFormat::UniversalMachO));
        }
        let java_class = [0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 0x41];
        assert_eq!(FileFormat::of_magic(&java_class), None);

        assert_eq!(
            FileFormat::of_path("libsum.a"),
            Some(FileFormat::StaticLibrary)
        );
        assert_eq!(FileFormat::of_path("sum.dll"), Some(FileFormat::Pe));
        assert_eq!(FileFormat::Elf.family(), FormatFamily::Executable);
    }

    #[test]
    fn an_empty_trailer_answers_as_the_prefix_form_does() {
        for bytes in [
            b"%PDF-1.7".as_slice(),
            b"\x89PNG\r\n\x1a\n",
            b"QFI\xfb",
            b"GGUF\x03\0\0\0",
            b"{\n  \"a\": 1\n}",
        ] {
            assert_eq!(
                FileFormat::of_signature(bytes, &[]),
                FileFormat::of_magic(bytes),
                "{:?}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    #[test]
    fn signatures_identify_the_formats() {
        let signatures: [(&[u8], FileFormat); 25] = [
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
            (b"BM\x36\0\0\0\0\0\0\0\x36\0\0\0", FileFormat::Bmp),
            (b"<?xml version=\"1.0\"?><note/>", FileFormat::Xml),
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

    /// A tar header whose checksum matches its own contents.
    fn tar_header_with(name: &[u8], signed: bool) -> Vec<u8> {
        let mut header = vec![0u8; 512];
        header[..name.len()].copy_from_slice(name);
        header[100..108].copy_from_slice(b"0000644\0");
        header[257..262].copy_from_slice(b"ustar");
        let sum: i64 = header
            .iter()
            .enumerate()
            .map(|(index, byte)| {
                if (148..156).contains(&index) {
                    i64::from(b' ')
                } else if signed {
                    i64::from(*byte as i8)
                } else {
                    i64::from(*byte)
                }
            })
            .sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        header
    }

    fn tar_header(name: &[u8]) -> Vec<u8> {
        tar_header_with(name, false)
    }

    #[test]
    fn a_tar_signature_sits_after_the_first_entry_header() {
        // The ustar magic shares its field with the name and mode, so it is not
        // at the start of the file.
        let tar = tar_header(b"file.txt");

        assert_eq!(FileFormat::of_magic(&tar), Some(FileFormat::Tar));
        // The checksum is what makes it a header rather than a coincidence.
        let mut broken = tar.clone();
        broken[148..156].copy_from_slice(b"0000000\0");
        assert_eq!(FileFormat::of_magic(&broken), None);
    }

    #[test]
    fn a_tar_name_that_looks_like_markup_is_a_tar() {
        // The first entry's name sits where an XML root would, so the tar
        // signature has to be consulted first.
        let tar = tar_header(b"<note/>");

        assert_eq!(FileFormat::of_magic(&tar), Some(FileFormat::Tar));
    }

    #[test]
    fn a_tar_checksum_may_be_signed() {
        // A name above 127 makes the signed and unsigned sums differ, and tar
        // readers accept either one.
        let signed = tar_header_with("é".as_bytes(), true);
        let unsigned = tar_header_with("é".as_bytes(), false);

        assert_eq!(FileFormat::of_magic(&signed), Some(FileFormat::Tar));
        assert_eq!(FileFormat::of_magic(&unsigned), Some(FileFormat::Tar));
    }

    #[test]
    fn a_tar_prefix_is_enough_to_name_the_format() {
        // Magic detection reads a prefix, so the header need not have arrived,
        // and the mode field is what shows the bytes so far look like one.
        let tar = tar_header(b"file.txt");

        assert_eq!(FileFormat::of_magic(&tar[..300]), Some(FileFormat::Tar));
        // A prefix that stops before the signature carries nothing to go on.
        assert_eq!(FileFormat::of_magic(&tar[..100]), None);
    }

    #[test]
    fn text_that_carries_a_tar_magic_is_not_a_tar() {
        // `ustar` can appear at byte 257 of a document that is not a tar, so the
        // position alone does not make one.
        let mut document = b"<note>".to_vec();
        document.resize(257, b'a');
        document.extend_from_slice(b"ustar");
        document.extend_from_slice(b"</note>");

        assert_eq!(FileFormat::of_magic(&document), Some(FileFormat::Xml));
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
            FileFormat::Avif,
            FileFormat::Heic,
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
            FileFormat::GeoJson,
            FileFormat::Kml,
            FileFormat::Kmz,
            FileFormat::Gpx,
            FileFormat::Gml,
            FileFormat::Shapefile,
            FileFormat::ShapefileIndex,
            FileFormat::GeoPackage,
            FileFormat::FlatGeobuf,
            FileFormat::PmTiles,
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
        // A disk image is named by its extension like anything else.
        assert_eq!(FileFormat::of_path("disk.vhd"), Some(FileFormat::Vhd));
        assert_eq!(FileFormat::of_path("disk.qcow2"), Some(FileFormat::Qcow2));
        assert_eq!(FileFormat::Vhd.extension().expect("an extension"), "vhd");
        assert_eq!(FileFormat::Vhd.family(), FormatFamily::Disk);
        assert_eq!(FileFormat::of_path("disk.vhdx"), Some(FileFormat::Vhdx));
        assert_eq!(FileFormat::Vhdx.family(), FormatFamily::Disk);
        assert_eq!(FileFormat::of_path("disk.vdi"), Some(FileFormat::Vdi));
        assert_eq!(FileFormat::Vdi.extension().expect("an extension"), "vdi");
        assert_eq!(FileFormat::Vdi.family(), FormatFamily::Disk);
        assert_eq!(FileFormat::of_path("disk.vmdk"), Some(FileFormat::Vmdk));
        assert_eq!(FileFormat::Vmdk.family(), FormatFamily::Disk);
        assert_eq!(
            FileFormat::of_path("root.squashfs"),
            Some(FileFormat::Squashfs)
        );
        assert_eq!(
            FileFormat::of_magic(b"hsqs\x06\0\0\0"),
            Some(FileFormat::Squashfs)
        );
        assert_eq!(FileFormat::Squashfs.family(), FormatFamily::Disk);
        // Image data that happens to hold 55 aa at byte 510 does not make it a boot record.
        let mut image = vec![0u8; 512];
        image[..4].copy_from_slice(b"hsqs");
        image[510..512].copy_from_slice(&[0x55, 0xAA]);
        assert_eq!(FileFormat::of_magic(&image), Some(FileFormat::Squashfs));
        assert_eq!(FileFormat::of_path("rootfs.ext4"), Some(FileFormat::Ext4));
        let mut volume = vec![0u8; 2048];
        volume[1080..1082].copy_from_slice(&[0x53, 0xEF]);
        assert_eq!(FileFormat::of_magic(&volume), Some(FileFormat::Ext4));
        // A FAT boot sector carries a boot record's signature and a type string.
        let mut boot = vec![0u8; 512];
        boot[510..512].copy_from_slice(&[0x55, 0xAA]);
        assert_eq!(FileFormat::of_magic(&boot), Some(FileFormat::Mbr));
        boot[54..62].copy_from_slice(b"FAT12   ");
        assert_eq!(FileFormat::of_magic(&boot), Some(FileFormat::Fat));
        boot[54..62].fill(0);
        boot[82..90].copy_from_slice(b"FAT32   ");
        assert_eq!(FileFormat::of_magic(&boot), Some(FileFormat::Fat));
        // Both halves of the family are recognized: a sparse extent and a text descriptor.
        assert_eq!(
            FileFormat::of_magic(b"KDMV\x01\0\0\0"),
            Some(FileFormat::Vmdk)
        );
        assert_eq!(
            FileFormat::of_magic(b"# Disk DescriptorFile\nversion=1\n"),
            Some(FileFormat::Vmdk)
        );
    }

    /// A VDI image as `qemu-img create -f vdi` writes it: a comment line, then the signature
    /// at byte 64.
    #[test]
    fn a_vdi_image_is_recognized_by_the_signature_after_its_comment_line() {
        let mut head = vec![0u8; 0x200];
        head[..35].copy_from_slice(b"<<< QEMU VM Virtual Disk Image >>>\n");
        head[0x40..0x44].copy_from_slice(&[0x7F, 0x10, 0xDA, 0xBE]);

        assert_eq!(FileFormat::of_magic(&head), Some(FileFormat::Vdi));
        assert_eq!(FileFormat::of_signature(&head, &[]), Some(FileFormat::Vdi));
        // The signature is at byte 64, not at the front: the same four bytes opening a file
        // are not a VDI image, and a prefix that stops short of byte 68 cannot say so.
        assert_eq!(FileFormat::of_magic(&[0x7F, 0x10, 0xDA, 0xBE]), None);
        assert_ne!(FileFormat::of_magic(&head[..0x43]), Some(FileFormat::Vdi));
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
    fn a_prefix_that_ends_before_the_root_is_still_xml() {
        // Magic detection reads a prefix, so the root may not have arrived yet.
        assert_eq!(
            FileFormat::of_magic(b"<?xml version=\"1.0\"?>"),
            Some(FileFormat::Xml)
        );
        assert_eq!(
            FileFormat::of_magic(b"<?xml version=\"1.0\"?><!-- long"),
            Some(FileFormat::Xml)
        );
    }

    #[test]
    fn a_doctype_before_the_root_is_still_xml() {
        assert_eq!(
            FileFormat::of_magic(
                b"<?xml version=\"1.0\"?><!DOCTYPE note SYSTEM \"note.dtd\"><note/>"
            ),
            Some(FileFormat::Xml)
        );
        // An internal subset can carry a `>` of its own.
        assert_eq!(
            FileFormat::of_magic(
                b"<?xml version=\"1.0\"?><!DOCTYPE note [<!ENTITY x \"y>\">]><note/>"
            ),
            Some(FileFormat::Xml)
        );
        // The root name still decides for an SVG document behind a doctype.
        assert_eq!(
            FileFormat::of_magic(b"<?xml version=\"1.0\"?><!DOCTYPE svg><svg/>"),
            Some(FileFormat::Svg)
        );
    }

    #[test]
    fn a_doctype_naming_html_is_html() {
        // A prefix that ends at the doctype still names the document type, and
        // an HTML document is not in this set.
        assert_eq!(FileFormat::of_magic(b"<!DOCTYPE html>"), None);
        // An omitted root does not help: the doctype has already said what this
        // document is.
        assert_eq!(
            FileFormat::of_magic(b"<!DOCTYPE html><title>Hi</title>"),
            None
        );
        // A declared document with that doctype is XHTML, which is XML.
        assert_eq!(
            FileFormat::of_magic(b"<?xml version=\"1.0\"?><!DOCTYPE html>"),
            Some(FileFormat::Xml)
        );
        // A doctype that names anything else is an XML document type.
        assert_eq!(
            FileFormat::of_magic(b"<!DOCTYPE note>"),
            Some(FileFormat::Xml)
        );
    }

    #[test]
    fn a_declared_html_root_is_xhtml() {
        // XHTML is XML, so a declaration makes the html root an XML document.
        assert_eq!(
            FileFormat::of_magic(
                b"<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"/>"
            ),
            Some(FileFormat::Xml)
        );
        // Without a declaration the same root is HTML, which is not in this set.
        assert_eq!(
            FileFormat::of_magic(b"<html xmlns=\"http://www.w3.org/1999/xhtml\"/>"),
            None
        );
    }

    #[test]
    fn an_extended_media_box_is_read_from_its_own_length() {
        // Size zero: the box runs to the end of the file.
        let mut open = vec![0u8; 4];
        open.extend_from_slice(b"ftyp");
        open.extend_from_slice(b"mp42");
        open.extend_from_slice(b"\0\0\0\0");
        assert_eq!(FileFormat::of_magic(&open), Some(FileFormat::Mp4));

        // Size one: a 64-bit length follows the box type.
        let mut extended = vec![0, 0, 0, 1];
        extended.extend_from_slice(b"ftyp");
        extended.extend_from_slice(b"\0\0\0\0\0\0\0\x14");
        extended.extend_from_slice(b"avif");
        extended.extend_from_slice(b"\0\0\0\0");
        assert_eq!(FileFormat::of_magic(&extended), Some(FileFormat::Avif));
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

    #[test]
    fn the_ebml_doc_type_says_which_container_a_file_is() {
        let ebml = |doc_type: &[u8], length: u8| {
            let mut bytes = b"\x1aE\xdf\xa3".to_vec();
            bytes.extend_from_slice(b"\x42\x82");
            bytes.push(0x80 | length);
            bytes.extend_from_slice(doc_type);
            bytes
        };

        assert_eq!(
            FileFormat::of_magic(&ebml(b"webm", 4)),
            Some(FileFormat::Webm)
        );
        assert_eq!(
            FileFormat::of_magic(&ebml(b"matroska", 8)),
            Some(FileFormat::Matroska)
        );
        // An EBML header that is neither is not a container this set knows.
        assert_eq!(FileFormat::of_magic(&ebml(b"other", 5)), None);
    }

    #[test]
    fn an_untagged_mp3_is_read_from_its_frame_header() {
        // MPEG-1 Layer III, 128 kbit/s, 44.1 kHz: no ID3 tag in front.
        assert_eq!(
            FileFormat::of_magic(b"\xff\xfb\x90\x64"),
            Some(FileFormat::Mp3)
        );
        // A bare 0xFF is not enough on its own.
        assert_eq!(FileFormat::of_magic(b"\xff\x00\x00\x00"), None);
        // Layer 00 is reserved, which keeps ADTS audio out of Mp3.
        assert_eq!(FileFormat::of_magic(b"\xff\xf1\x50\x80"), None);
        // Layer II is its own format, so it is not claimed as MP3.
        assert_eq!(FileFormat::of_magic(b"\xff\xfd\xe0\xc4"), None);
        // Neither is Layer I.
        assert_eq!(FileFormat::of_magic(b"\xff\xff\xe0\xc4"), None);
    }

    #[test]
    fn an_xml_document_is_named_by_its_root_element() {
        assert_eq!(
            FileFormat::of_magic(
                b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>"
            ),
            Some(FileFormat::Svg)
        );
        // A comment may sit between the declaration and the root.
        assert_eq!(
            FileFormat::of_magic(b"<?xml version=\"1.0\"?><!-- drawn --><svg/>"),
            Some(FileFormat::Svg)
        );
        assert_eq!(
            FileFormat::of_magic(b"<?xml version=\"1.0\"?><note/>"),
            Some(FileFormat::Xml)
        );
        // The root has to be the svg element itself, not a longer name.
        assert_eq!(
            FileFormat::of_magic(b"<?xml version=\"1.0\"?><svgIcon/>"),
            Some(FileFormat::Xml)
        );
        // The declaration is optional, so a bare root element is XML too.
        assert_eq!(FileFormat::of_magic(b"<note/>"), Some(FileFormat::Xml));
        assert_eq!(
            FileFormat::of_magic(b"<note a=\"1\"/>"),
            Some(FileFormat::Xml)
        );
    }

    #[test]
    fn kml_and_gpx_are_named_by_their_root_element() {
        assert_eq!(
            FileFormat::of_magic(
                b"<?xml version=\"1.0\"?><kml xmlns=\"http://www.opengis.net/kml/2.2\">"
            ),
            Some(FileFormat::Kml)
        );
        assert_eq!(
            FileFormat::of_magic(b"<gpx version=\"1.1\" creator=\"x\">"),
            Some(FileFormat::Gpx)
        );
        // GML has no root of its own, so it reads as XML and is found by extension.
        assert_eq!(
            FileFormat::of_magic(b"<?xml version=\"1.0\"?><gml:FeatureCollection/>"),
            Some(FileFormat::Xml)
        );
        assert_eq!(FileFormat::of_path("roads.gml"), Some(FileFormat::Gml));
    }

    #[test]
    fn a_prefixed_root_is_named_by_its_namespace() {
        assert_eq!(
            FileFormat::of_magic(
                b"<?xml version=\"1.0\"?><map:kml xmlns:map=\"http://www.opengis.net/kml/2.2\"/>"
            ),
            Some(FileFormat::Kml)
        );
        assert_eq!(
            FileFormat::of_magic(
                b"<t:gpx xmlns:t='http://www.topografix.com/GPX/1/1' version=\"1.1\">"
            ),
            Some(FileFormat::Gpx)
        );
        // The default namespace, and the older Google Earth one, are KML too.
        assert_eq!(
            FileFormat::of_magic(b"<kml xmlns=\"http://earth.google.com/kml/2.1\">"),
            Some(FileFormat::Kml)
        );
        // A prefix bound elsewhere, or not bound at all, is some other element.
        assert_eq!(
            FileFormat::of_magic(b"<x:kml xmlns:x=\"urn:example:other\"/>"),
            Some(FileFormat::Xml)
        );
        // A binding on a later element does not reach the root, and a namespace is
        // the whole URI rather than a stem of one.
        assert_eq!(
            FileFormat::of_magic(
                b"<x:kml xmlns:x=\"urn:other\"><c xmlns:x=\"http://www.opengis.net/kml/2.2\"/></x:kml>"
            ),
            Some(FileFormat::Xml)
        );
        assert_eq!(
            FileFormat::of_magic(b"<x:gpx xmlns:x=\"http://www.topografix.com/GPX/custom\"/>"),
            Some(FileFormat::Xml)
        );
        // Other attributes, and a `>` inside a quoted value, are stepped over.
        assert_eq!(
            FileFormat::of_magic(
                b"<x:gpx creator=\"a > b\" xmlns:x = 'http://www.topografix.com/GPX/1/0'>"
            ),
            Some(FileFormat::Gpx)
        );
        assert_eq!(FileFormat::of_magic(b"<x:gpx/>"), Some(FileFormat::Xml));
    }

    #[test]
    fn the_geospatial_containers_are_named_by_their_headers() {
        // A shapefile's header: file code 9994 big-endian, five unused words, then the
        // file length in 16-bit words (big-endian) and the version 1000 (little-endian).
        let mut shp = vec![0u8; 100];
        shp[..4].copy_from_slice(&9994u32.to_be_bytes());
        shp[24..28].copy_from_slice(&50u32.to_be_bytes());
        shp[28..32].copy_from_slice(&1000u32.to_le_bytes());
        // A boot-record signature at 510 must not win over the shapefile's own header.
        shp.resize(512, 0);
        shp[510] = 0x55;
        shp[511] = 0xAA;
        assert_eq!(FileFormat::of_magic(&shp), Some(FileFormat::Shapefile));

        // A GeoPackage is an SQLite file whose application id says `GPKG`.
        let mut gpkg = b"SQLite format 3\0".to_vec();
        gpkg.resize(100, 0);
        gpkg[68..72].copy_from_slice(b"GPKG");
        assert_eq!(FileFormat::of_magic(&gpkg), Some(FileFormat::GeoPackage));

        assert_eq!(
            FileFormat::of_magic(b"fgb\x03fgb\x01\0\0"),
            Some(FileFormat::FlatGeobuf)
        );
        assert_eq!(
            FileFormat::of_magic(b"PMTiles\x03"),
            Some(FileFormat::PmTiles)
        );
        assert_eq!(
            FileFormat::Shapefile.family(),
            crate::archive::FormatFamily::Geospatial
        );
        assert!(FileFormat::Kmz.is_container());
    }

    #[test]
    fn an_iso_media_brand_decides_what_the_file_holds() {
        let ftyp = |brands: &[&[u8; 4]]| {
            let mut bytes = vec![0, 0, 0, 0x18];
            bytes.extend_from_slice(b"ftyp");
            for brand in brands {
                bytes.extend_from_slice(*brand);
            }
            bytes
        };

        assert_eq!(
            FileFormat::of_magic(&ftyp(&[b"avif"])),
            Some(FileFormat::Avif)
        );
        assert_eq!(
            FileFormat::of_magic(&ftyp(&[b"avis"])),
            Some(FileFormat::Avif)
        );
        assert_eq!(
            FileFormat::of_magic(&ftyp(&[b"heic"])),
            Some(FileFormat::Heic)
        );
        assert_eq!(
            FileFormat::of_magic(&ftyp(&[b"isom"])),
            Some(FileFormat::Mp4)
        );
        assert_eq!(
            FileFormat::of_magic(&ftyp(&[b"mp42"])),
            Some(FileFormat::Mp4)
        );
        // A brand this set does not know is not guessed at.
        assert_eq!(FileFormat::of_magic(&ftyp(&[b"zzzz"])), None);

        // The major brand, a minor version, then compatible brands: a file whose
        // major brand is unknown is still MP4 when a compatible brand says so.
        assert_eq!(
            FileFormat::of_magic(&ftyp(&[b"dash", b"\0\0\0\0", b"mp42"])),
            Some(FileFormat::Mp4)
        );
        // The most specific compatible name wins over a generic major brand.
        assert_eq!(
            FileFormat::of_magic(&ftyp(&[b"mif1", b"\0\0\0\0", b"avif"])),
            Some(FileFormat::Avif)
        );

        // The box declares its own length, so a brand written past the end of it
        // is not a brand of this file: sixteen bytes hold the size, the type, the
        // major brand and the minor version, and nothing else.
        let mut bounded = vec![0, 0, 0, 16];
        bounded.extend_from_slice(b"ftyp");
        bounded.extend_from_slice(b"zzzz");
        bounded.extend_from_slice(b"\0\0\0\0");
        bounded.extend_from_slice(b"mp42");
        assert_eq!(FileFormat::of_magic(&bounded), None);
    }

    #[test]
    fn html_is_not_an_xml_document() {
        // Markup without an XML declaration is outside this set.
        assert_eq!(
            FileFormat::of_magic(b"<!DOCTYPE html><html><body>Hi</body></html>"),
            None
        );
        assert_eq!(FileFormat::of_magic(b"<html><body>Hi</body></html>"), None);
    }

    #[test]
    fn model_formats_are_named_and_recognized() {
        for (path, format, family) in [
            ("part.stl", FileFormat::Stl, FormatFamily::Model),
            ("mesh.obj", FileFormat::Obj, FormatFamily::Text),
            ("scan.ply", FileFormat::Ply, FormatFamily::Model),
            ("shape.off", FileFormat::Off, FormatFamily::Text),
            ("scene.gltf", FileFormat::Gltf, FormatFamily::Text),
            ("scene.glb", FileFormat::Glb, FormatFamily::Model),
            ("bracket.stp", FileFormat::Step, FormatFamily::Text),
            ("building.ifc", FileFormat::Step, FormatFamily::Text),
            ("old.iges", FileFormat::Iges, FormatFamily::Text),
            ("print.3mf", FileFormat::ThreeMf, FormatFamily::Container),
            ("pendulum.fmu", FileFormat::Fmu, FormatFamily::Container),
        ] {
            assert_eq!(FileFormat::of_path(path), Some(format.clone()), "{path}");
            assert_eq!(format.family(), family, "{path}");
            let extension = format.extension().expect("an extension");
            assert_eq!(FileFormat::of_extension(extension), Some(format));
        }

        assert_eq!(
            FileFormat::of_magic(b"ply\nformat ascii 1.0\n"),
            Some(FileFormat::Ply)
        );
        assert_eq!(
            FileFormat::of_magic(b"glTF\x02\0\0\0"),
            Some(FileFormat::Glb)
        );
        assert_eq!(
            FileFormat::of_magic(b"ISO-10303-21;\nHEADER;"),
            Some(FileFormat::Step)
        );
        let mut iges = vec![b' '; 80];
        iges[72..80].copy_from_slice(b"S      1");
        assert_eq!(FileFormat::of_magic(&iges), Some(FileFormat::Iges));
        // ASCII STL's `solid` also opens many binary STL headers, so it is not a
        // signature, and neither is anything in an OBJ or OFF file.
        assert_eq!(FileFormat::of_magic(b"solid cube\n"), None);
        // An FMU and a 3MF package open as the zip they are.
        assert_eq!(FileFormat::of_magic(b"PK\x03\x04"), Some(FileFormat::Zip));
        // A binary payload may hold a boot record's 55 AA at byte 510; the
        // model's own signature at the front still names it.
        for (head, format) in [
            (&b"glTF\x02\0\0\0"[..], FileFormat::Glb),
            (
                &b"ply\nformat binary_little_endian 1.0\n"[..],
                FileFormat::Ply,
            ),
        ] {
            let mut bytes = head.to_vec();
            bytes.resize(512, 0);
            bytes[510] = 0x55;
            bytes[511] = 0xAA;
            assert_eq!(FileFormat::of_magic(&bytes), Some(format));
        }
    }
}

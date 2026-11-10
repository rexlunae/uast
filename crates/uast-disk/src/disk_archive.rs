//! What every filesystem's `archive()` shares: the limits, how a file's bytes become content,
//! how a Unix inode's facts become entry metadata, and the order entries are kept in.

use std::time::{Duration, SystemTime};

use uast_core::{
    ArchiveEntry, Directory, EntryMetadata, FileContent, FileSystemKind, Link, LinkKind, Ownership,
    Permissions, Special, SpecialKind, Timestamps, Uast,
};

use crate::{DiskError, FileKind};

/// The largest file an archive loads; a larger one is refused, and the caller reads it itself.
pub(crate) const MAX_FILE_BYTES: u64 = 16 << 20;
/// The most file bytes one archive loads.
pub(crate) const MAX_ARCHIVE_BYTES: u64 = 256 << 20;
/// The deepest directory an archive descends into.
pub(crate) const MAX_DEPTH: usize = 64;
/// The most entries one archive holds.
pub(crate) const MAX_ENTRIES: usize = 1 << 20;

/// Charges a file of `length` bytes against the archive's running `total`, refusing a file or
/// an archive past its limit before the bytes are read.
pub(crate) fn charge(total: &mut u64, length: u64) -> Result<(), DiskError> {
    if length > MAX_FILE_BYTES {
        return Err(DiskError::Oversized {
            what: "file",
            declared: length,
            limit: MAX_FILE_BYTES,
        });
    }
    *total += length;
    if *total > MAX_ARCHIVE_BYTES {
        return Err(DiskError::Oversized {
            what: "archive",
            declared: *total,
            limit: MAX_ARCHIVE_BYTES,
        });
    }
    Ok(())
}

/// Counts one more entry against the archive's limit.
pub(crate) fn count(entries: &mut usize) -> Result<(), DiskError> {
    *entries += 1;
    if *entries > MAX_ENTRIES {
        return Err(DiskError::Oversized {
            what: "archive entries",
            declared: *entries as u64,
            limit: MAX_ENTRIES as u64,
        });
    }
    Ok(())
}

/// A file's bytes as text when they are text, and as bytes otherwise.
pub(crate) fn content_of(bytes: Vec<u8>) -> FileContent {
    if bytes.contains(&0) {
        return FileContent::Binary(bytes);
    }
    match String::from_utf8(bytes) {
        Ok(text) => FileContent::Text(Uast::from_text(text)),
        Err(error) => FileContent::Binary(error.into_bytes()),
    }
}

/// Puts every directory's children in name order, all the way down.
pub(crate) fn sort(directory: &mut Directory) {
    directory
        .children
        .sort_by(|left, right| left.name().cmp(right.name()));
    for child in &mut directory.children {
        if let ArchiveEntry::Directory(child) = child {
            sort(child);
        }
    }
}

/// The metadata a Unix inode records: its permission bits, owner, and modification time.
pub(crate) fn unix_metadata(
    file_system: FileSystemKind,
    permissions: u16,
    uid: u32,
    gid: u32,
    modified: u32,
) -> EntryMetadata {
    EntryMetadata {
        permissions: Permissions::unix(u32::from(permissions) & 0o7777),
        ownership: Some(Ownership {
            uid: Some(uid),
            gid: Some(gid),
            ..Ownership::default()
        }),
        timestamps: Timestamps {
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(u64::from(modified))),
            ..Timestamps::default()
        },
        file_system: Some(file_system),
        ..EntryMetadata::default()
    }
}

/// The entry for an inode that is neither a file nor a directory: a symbolic link to `target`,
/// or a device or IPC endpoint. `None` for a file or a directory, which the caller reads.
pub(crate) fn other_entry(
    name: String,
    kind: FileKind,
    target: Option<String>,
    metadata: EntryMetadata,
) -> Option<ArchiveEntry> {
    let special = match kind {
        FileKind::File | FileKind::Directory => return None,
        FileKind::Symlink => {
            return Some(ArchiveEntry::Link(Box::new(Link {
                name,
                metadata,
                kind: LinkKind::Symbolic,
                target: target.unwrap_or_default(),
            })));
        }
        FileKind::BlockDevice => SpecialKind::BlockDevice,
        FileKind::CharacterDevice => SpecialKind::CharacterDevice,
        FileKind::Fifo => SpecialKind::Fifo,
        FileKind::Socket => SpecialKind::Socket,
    };
    Some(ArchiveEntry::Special(Box::new(Special {
        name,
        metadata,
        kind: special,
    })))
}

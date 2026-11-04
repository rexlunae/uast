mod acl_access;
mod acl_entry;
mod acl_right;
mod acl_subject;
// The main type lives in a file beside its siblings, so the module name matches
// its parent by design (`archive/archive.rs` beside `archive/acl_entry.rs`).
#[allow(clippy::module_inception)]
mod archive;
mod directory;
mod entry;
mod entry_metadata;
mod extended_attribute;
mod file_attribute;
mod file_content;
mod file_entry;
mod file_format;
mod file_system_kind;
mod format_bearing;
mod format_family;
mod link;
mod link_kind;
mod ownership;
mod permission_bits;
mod permissions;
mod signature;
mod special;
mod special_kind;
mod system_time;
mod timestamps;
mod unix_permissions;

pub use acl_access::AclAccess;
pub use acl_entry::AclEntry;
pub use acl_right::AclRight;
pub use acl_subject::AclSubject;
pub use archive::Archive;
pub use directory::Directory;
pub use entry::ArchiveEntry;
pub use entry_metadata::EntryMetadata;
pub use extended_attribute::ExtendedAttribute;
pub use file_attribute::FileAttribute;
pub use file_content::FileContent;
pub use file_entry::FileEntry;
pub use file_format::FileFormat;
pub use file_system_kind::FileSystemKind;
pub use format_bearing::FormatBearing;
pub use format_family::FormatFamily;
pub use link::Link;
pub use link_kind::LinkKind;
pub use ownership::Ownership;
pub use permission_bits::PermissionBits;
pub use permissions::Permissions;
pub use signature::Signature;
pub use special::Special;
pub use special_kind::SpecialKind;
pub use timestamps::Timestamps;
pub use unix_permissions::UnixPermissions;

#[cfg(test)]
mod tests {
    use crate::Uast;
    use crate::archive::{
        AclEntry, AclRight, AclSubject, Archive, ArchiveEntry, Directory, EntryMetadata,
        ExtendedAttribute, FileAttribute, FileEntry, FileSystemKind, Link, LinkKind, Ownership,
        Permissions, Special, SpecialKind, Timestamps, UnixPermissions,
    };
    use std::time::{Duration, SystemTime};

    fn sample_archive() -> Archive {
        let mut nested = Directory::new("nested");
        nested
            .children
            .push(FileEntry::text("deep.txt", "deep").into());

        let mut root = Directory::new("");
        root.metadata = EntryMetadata {
            size: Some(4096),
            permissions: Permissions {
                unix: Some(UnixPermissions::from(0o755)),
                attributes: vec![FileAttribute::Hidden],
                acl: vec![AclEntry::allow(
                    AclSubject::NamedUser("alice".to_string()),
                    vec![AclRight::Read],
                )],
            },
            ownership: Some(Ownership {
                uid: Some(501),
                gid: Some(20),
                user: Some("tserica".to_string()),
                group: Some("staff".to_string()),
            }),
            timestamps: Timestamps {
                modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
                ..Timestamps::default()
            },
            file_system: Some(FileSystemKind::Apfs),
            extended_attributes: vec![ExtendedAttribute {
                name: "com.apple.quarantine".to_string(),
                value: b"yes".to_vec(),
            }],
        };
        root.children.push(nested.into());
        root.children
            .push(FileEntry::binary("blob.bin", vec![0u8, 255]).into());
        root.children.push(
            Link {
                name: "alias".to_string(),
                metadata: Default::default(),
                kind: LinkKind::Symbolic,
                target: "nested/deep.txt".to_string(),
            }
            .into(),
        );
        root.children.push(
            Special {
                name: "pipe".to_string(),
                metadata: Default::default(),
                kind: SpecialKind::Fifo,
            }
            .into(),
        );

        Archive {
            name: "bundle.tar".to_string(),
            root,
        }
    }

    #[test]
    fn serde_roundtrips_full_archive_trees() {
        let archive = sample_archive();

        let json = serde_json::to_string(&archive).expect("expected serialization");
        let decoded: Archive = serde_json::from_str(&json).expect("expected deserialization");

        assert_eq!(decoded, archive);
        assert_eq!(
            decoded.entry("nested/deep.txt").map(ArchiveEntry::name),
            Some("deep.txt")
        );
        assert_eq!(
            decoded.entry("alias").map(ArchiveEntry::name),
            Some("alias")
        );
        assert_eq!(decoded.entry("pipe").map(ArchiveEntry::name), Some("pipe"));
    }

    #[test]
    fn serde_roundtrips_the_uast_archive_variant() {
        let ast = Uast::Archive(sample_archive());

        let json = serde_json::to_string(&ast).expect("expected serialization");
        assert!(json.starts_with(r#"{"Archive""#));

        let decoded = serde_json::from_str::<Uast>(&json).expect("expected deserialization");
        assert_eq!(decoded, ast);
    }
}

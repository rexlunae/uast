use crate::archive::{ExtendedAttribute, FileSystemKind, Ownership, Permissions, Timestamps};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EntryMetadata {
    pub size: Option<u64>,
    pub permissions: Permissions,
    pub ownership: Option<Ownership>,
    pub timestamps: Timestamps,
    pub file_system: Option<FileSystemKind>,
    pub extended_attributes: Vec<ExtendedAttribute>,
}

#[cfg(test)]
mod tests {
    use super::EntryMetadata;
    use crate::archive::{ExtendedAttribute, FileSystemKind, Ownership, Permissions};

    #[test]
    fn default_metadata_is_empty() {
        let metadata = EntryMetadata::default();

        assert_eq!(metadata.size, None);
        assert_eq!(metadata.permissions, Permissions::default());
        assert_eq!(metadata.ownership, None);
        assert_eq!(metadata.timestamps, Default::default());
        assert_eq!(metadata.file_system, None);
        assert!(metadata.extended_attributes.is_empty());
    }

    #[test]
    fn metadata_records_file_system_provenance() {
        let metadata = EntryMetadata {
            size: Some(1024),
            file_system: Some(FileSystemKind::Ntfs),
            ownership: Some(Ownership {
                user: Some("Administrators".to_string()),
                ..Ownership::default()
            }),
            extended_attributes: vec![ExtendedAttribute {
                name: "user.comment".to_string(),
                value: b"hello".to_vec(),
            }],
            ..EntryMetadata::default()
        };

        assert_eq!(metadata.size, Some(1024));
        assert_eq!(metadata.file_system, Some(FileSystemKind::Ntfs));
        assert_eq!(
            metadata.ownership.map(|o| o.user),
            Some(Some("Administrators".to_string()))
        );
        assert_eq!(metadata.extended_attributes.len(), 1);
    }
}

use crate::archive::{AclEntry, FileAttribute, UnixPermissions};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Permissions {
    pub unix: Option<UnixPermissions>,
    pub attributes: Vec<FileAttribute>,
    pub acl: Vec<AclEntry>,
}

impl Permissions {
    pub fn unix(mode: u32) -> Self {
        Self {
            unix: Some(UnixPermissions::from(mode)),
            attributes: Vec::new(),
            acl: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Permissions;
    use crate::archive::{AclEntry, AclRight, AclSubject, FileAttribute, UnixPermissions};

    #[test]
    fn default_permissions_are_empty() {
        let permissions = Permissions::default();

        assert_eq!(permissions.unix, None);
        assert!(permissions.attributes.is_empty());
        assert!(permissions.acl.is_empty());
    }

    #[test]
    fn unix_constructor_records_a_posix_mode() {
        let permissions = Permissions::unix(0o644);

        assert_eq!(permissions.unix, Some(UnixPermissions::from(0o644)));
    }

    #[test]
    fn permissions_mix_models_from_different_file_systems() {
        let permissions = Permissions {
            unix: Some(UnixPermissions::from(0o755)),
            attributes: vec![FileAttribute::ReadOnly, FileAttribute::Hidden],
            acl: vec![AclEntry::allow(
                AclSubject::Everyone,
                vec![AclRight::Read, AclRight::Execute],
            )],
        };

        assert_eq!(permissions.attributes.len(), 2);
        assert_eq!(permissions.acl.len(), 1);
        assert_eq!(
            permissions.acl[0].rights,
            vec![AclRight::Read, AclRight::Execute]
        );
    }
}

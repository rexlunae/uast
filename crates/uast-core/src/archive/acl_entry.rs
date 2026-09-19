use crate::archive::{AclAccess, AclRight, AclSubject};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AclEntry {
    pub subject: AclSubject,
    pub rights: Vec<AclRight>,
    pub access: AclAccess,
}

impl AclEntry {
    pub fn allow(subject: AclSubject, rights: impl Into<Vec<AclRight>>) -> Self {
        Self {
            subject,
            rights: rights.into(),
            access: AclAccess::Allow,
        }
    }

    pub fn deny(subject: AclSubject, rights: impl Into<Vec<AclRight>>) -> Self {
        Self {
            subject,
            rights: rights.into(),
            access: AclAccess::Deny,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AclEntry;
    use crate::archive::{AclAccess, AclRight, AclSubject};

    #[test]
    fn allow_and_deny_set_the_access_kind() {
        let entry = AclEntry::allow(
            AclSubject::NamedUser("alice".to_string()),
            vec![AclRight::Read, AclRight::Execute],
        );

        assert_eq!(entry.access, AclAccess::Allow);
        assert_eq!(entry.rights, vec![AclRight::Read, AclRight::Execute]);

        let denied = AclEntry::deny(AclSubject::Others, vec![AclRight::Write]);
        assert_eq!(denied.access, AclAccess::Deny);
        assert_eq!(denied.rights, vec![AclRight::Write]);
    }
}

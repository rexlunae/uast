use crate::archive::PermissionBits;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UnixPermissions {
    pub user: PermissionBits,
    pub group: PermissionBits,
    pub other: PermissionBits,
    pub setuid: bool,
    pub setgid: bool,
    pub sticky: bool,
}

impl UnixPermissions {
    pub fn to_mode(self) -> u32 {
        let mut mode = (u32::from(self.user.to_octal()) << 6)
            | (u32::from(self.group.to_octal()) << 3)
            | u32::from(self.other.to_octal());

        if self.setuid {
            mode |= 0o4000;
        }
        if self.setgid {
            mode |= 0o2000;
        }
        if self.sticky {
            mode |= 0o1000;
        }

        mode
    }

    pub fn from_mode(mode: u32) -> Self {
        Self {
            user: PermissionBits::from(((mode >> 6) & 0b111) as u8),
            group: PermissionBits::from(((mode >> 3) & 0b111) as u8),
            other: PermissionBits::from((mode & 0b111) as u8),
            setuid: mode & 0o4000 != 0,
            setgid: mode & 0o2000 != 0,
            sticky: mode & 0o1000 != 0,
        }
    }
}

impl From<u32> for UnixPermissions {
    fn from(mode: u32) -> Self {
        Self::from_mode(mode)
    }
}

impl From<UnixPermissions> for u32 {
    fn from(permissions: UnixPermissions) -> Self {
        permissions.to_mode()
    }
}

impl std::fmt::Display for UnixPermissions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut rendered = String::with_capacity(9);

        rendered.push(if self.user.read { 'r' } else { '-' });
        rendered.push(if self.user.write { 'w' } else { '-' });
        rendered.push(if self.setuid {
            if self.user.execute { 's' } else { 'S' }
        } else if self.user.execute {
            'x'
        } else {
            '-'
        });

        rendered.push(if self.group.read { 'r' } else { '-' });
        rendered.push(if self.group.write { 'w' } else { '-' });
        rendered.push(if self.setgid {
            if self.group.execute { 's' } else { 'S' }
        } else if self.group.execute {
            'x'
        } else {
            '-'
        });

        rendered.push(if self.other.read { 'r' } else { '-' });
        rendered.push(if self.other.write { 'w' } else { '-' });
        rendered.push(if self.sticky {
            if self.other.execute { 't' } else { 'T' }
        } else if self.other.execute {
            'x'
        } else {
            '-'
        });

        f.write_str(&rendered)
    }
}

#[cfg(test)]
mod tests {
    use super::UnixPermissions;
    use crate::archive::PermissionBits;

    #[test]
    fn mode_roundtrips_through_the_permission_model() {
        let permissions = UnixPermissions::from(0o755);

        assert_eq!(
            permissions.user,
            PermissionBits {
                read: true,
                write: true,
                execute: true
            }
        );
        assert_eq!(
            permissions.group,
            PermissionBits {
                read: true,
                write: false,
                execute: true
            }
        );
        assert_eq!(
            permissions.other,
            PermissionBits {
                read: true,
                write: false,
                execute: true
            }
        );
        assert_eq!(permissions.to_mode(), 0o755);
        assert_eq!(u32::from(permissions), 0o755);
    }

    #[test]
    fn special_bits_survive_the_roundtrip() {
        let setuid = UnixPermissions::from(0o4755);
        assert!(setuid.setuid);
        assert!(!setuid.setgid);
        assert!(!setuid.sticky);
        assert_eq!(setuid.to_mode(), 0o4755);

        let sticky = UnixPermissions::from(0o1777);
        assert!(sticky.sticky);
        assert_eq!(sticky.to_mode(), 0o1777);
    }

    #[test]
    fn display_renders_the_symbolic_notation() {
        assert_eq!(UnixPermissions::from(0o755).to_string(), "rwxr-xr-x");
        assert_eq!(UnixPermissions::from(0o644).to_string(), "rw-r--r--");
        assert_eq!(UnixPermissions::from(0o000).to_string(), "---------");
        assert_eq!(UnixPermissions::from(0o4755).to_string(), "rwsr-xr-x");
        assert_eq!(UnixPermissions::from(0o2755).to_string(), "rwxr-sr-x");
        assert_eq!(UnixPermissions::from(0o1777).to_string(), "rwxrwxrwt");
        assert_eq!(UnixPermissions::from(0o1000).to_string(), "--------T");
    }
}

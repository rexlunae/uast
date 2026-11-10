/// Which namespace an ASN.1 tag number is in (X.690 §8.1.2.2): the universal
/// types every encoding shares, or numbers an application, a context or a
/// private agreement gives meaning to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TagClass {
    /// Types X.680 defines: INTEGER, SEQUENCE, the string types.
    Universal,
    /// Numbers one protocol gives its types: LDAP's operations, Kerberos's
    /// messages, SNMP's counters.
    Application,
    /// Numbers that tell apart the components of one SEQUENCE or CHOICE.
    Context,
    /// Numbers private to an organization.
    Private,
}

impl TagClass {
    /// The class the top two bits of an identifier octet name.
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 3 {
            0 => Self::Universal,
            1 => Self::Application,
            2 => Self::Context,
            _ => Self::Private,
        }
    }

    /// The class's name, as X.680 spells it in lower case.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Universal => "universal",
            Self::Application => "application",
            Self::Context => "context",
            Self::Private => "private",
        }
    }
}

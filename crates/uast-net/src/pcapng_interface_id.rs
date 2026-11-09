use serde::{Deserialize, Serialize};
use std::fmt;

/// Which interface a pcapng packet or statistics block is about: the position
/// of an interface description block among those of its section, counting
/// from 0. It means nothing outside its section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PcapngInterfaceId(pub u32);

impl PcapngInterfaceId {
    /// The interface's index in [`PcapngSection::interfaces`](crate::PcapngSection::interfaces).
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for PcapngInterfaceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

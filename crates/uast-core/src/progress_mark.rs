use serde::{Deserialize, Serialize};
use std::fmt;

/// How one piece of work ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProgressMark {
    /// Finished as it should.
    Done,
    /// Failed; the run may go on without it.
    Failed,
    /// Not run, or not needed.
    Skipped,
    /// Finished, with something to read.
    Attention,
}

impl ProgressMark {
    /// Every mark, in declaration order.
    pub const ALL: [Self; 4] = [Self::Done, Self::Failed, Self::Skipped, Self::Attention];

    /// The mark's name, as progress output prints it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
            Self::Attention => "attention",
        }
    }

    /// The mark named `name`, as [`ProgressMark::as_str`] prints it.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mark| mark.as_str() == name)
    }
}

impl fmt::Display for ProgressMark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::ProgressMark;

    #[test]
    fn names_round_trip() {
        for mark in ProgressMark::ALL {
            assert_eq!(ProgressMark::from_name(mark.as_str()), Some(mark));
            assert_eq!(mark.to_string(), mark.as_str());
        }
        assert_eq!(ProgressMark::from_name("unknown"), None);
    }

    #[test]
    fn serialized_names_match_printed_names() {
        for mark in ProgressMark::ALL {
            let json = serde_json::to_string(&mark).unwrap();
            assert_eq!(json, format!("\"{}\"", mark.as_str()));
            assert_eq!(serde_json::from_str::<ProgressMark>(&json).unwrap(), mark);
        }
    }
}

//! What a STEP header says about its file.

use serde::{Deserialize, Serialize};

/// The values of a STEP header's three required entities. A string the
/// header omits or writes empty is `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepHeader {
    /// `FILE_DESCRIPTION`'s description.
    pub description: Vec<String>,
    /// `FILE_DESCRIPTION`'s implementation level, such as `2;1`.
    pub implementation_level: Option<String>,
    /// `FILE_NAME`'s name.
    pub name: Option<String>,
    /// `FILE_NAME`'s time stamp, as written (ISO 8601).
    pub time_stamp: Option<String>,
    /// `FILE_NAME`'s authors.
    pub authors: Vec<String>,
    /// `FILE_NAME`'s organisations.
    pub organizations: Vec<String>,
    /// `FILE_NAME`'s preprocessor version: the system that wrote the file.
    pub preprocessor: Option<String>,
    /// `FILE_NAME`'s originating system: the system the data came from.
    pub originating_system: Option<String>,
    /// `FILE_NAME`'s authorisation.
    pub authorization: Option<String>,
    /// `FILE_SCHEMA`'s schemas, as written.
    pub schemas: Vec<String>,
}

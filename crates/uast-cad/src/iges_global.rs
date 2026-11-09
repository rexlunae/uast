//! What an IGES global section says about its file.

use serde::{Deserialize, Serialize};
use uast_core::{Decimal, Unit};

use crate::IgesVersion;

/// The parameters of an IGES global section, numbered as IGES 5.3 numbers
/// them. A string the file leaves empty is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgesGlobal {
    /// 1: the parameter delimiter, `,` unless the file says otherwise.
    pub parameter_delimiter: char,
    /// 2: the record delimiter, `;` unless the file says otherwise.
    pub record_delimiter: char,
    /// 3: the product's name in the sending system.
    pub sender_product: Option<String>,
    /// 4: the file's name.
    pub file_name: Option<String>,
    /// 5: the system that made the file.
    pub native_system: Option<String>,
    /// 6: the preprocessor that wrote it.
    pub preprocessor: Option<String>,
    /// 12: the product's name for the receiving system.
    pub receiver_product: Option<String>,
    /// 13: model units per real-world unit.
    pub model_scale: Option<Decimal>,
    /// 14 and 15: the unit of model space, from the units flag or, for flag
    /// 3, the units name.
    pub unit: Option<Unit>,
    /// 15: the units name as written, such as `MM` or `INCH`.
    pub unit_name: Option<String>,
    /// 18: when the file was written, as written.
    pub created: Option<String>,
    /// 19: the smallest distance the model distinguishes, in model units.
    pub resolution: Option<Decimal>,
    /// 20: the largest coordinate value, in model units.
    pub max_coordinate: Option<Decimal>,
    /// 21: the author.
    pub author: Option<String>,
    /// 22: the author's organisation.
    pub organization: Option<String>,
    /// 23: the version of IGES the file follows.
    pub version: Option<IgesVersion>,
    /// 25: when the model was last changed, as written.
    pub modified: Option<String>,
    /// 26: the application protocol or subset the file follows.
    pub application_protocol: Option<String>,
}

impl Default for IgesGlobal {
    fn default() -> Self {
        Self {
            parameter_delimiter: ',',
            record_delimiter: ';',
            sender_product: None,
            file_name: None,
            native_system: None,
            preprocessor: None,
            receiver_product: None,
            model_scale: None,
            unit: None,
            unit_name: None,
            created: None,
            resolution: None,
            max_coordinate: None,
            author: None,
            organization: None,
            version: None,
            modified: None,
            application_protocol: None,
        }
    }
}

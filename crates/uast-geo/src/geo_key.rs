//! One key of a GeoTIFF key directory.

use crate::GeoKeyValue;
use serde::{Deserialize, Serialize};

/// A key: its id, where its value is, and the value found there.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GeoKey {
    pub id: u16,
    /// The tag that holds the value, or 0 for the entry itself.
    pub location: u16,
    pub count: u16,
    pub value: GeoKeyValue,
}

impl GeoKey {
    /// The name GeoTIFF 1.1 (OGC 19-008) gives a key id.
    pub const fn name_of(id: u16) -> Option<&'static str> {
        Some(match id {
            1024 => "GTModelTypeGeoKey",
            1025 => "GTRasterTypeGeoKey",
            1026 => "GTCitationGeoKey",
            2048 => "GeodeticCRSGeoKey",
            2049 => "GeodeticCitationGeoKey",
            2050 => "GeodeticDatumGeoKey",
            2051 => "PrimeMeridianGeoKey",
            2052 => "GeogLinearUnitsGeoKey",
            2054 => "GeogAngularUnitsGeoKey",
            2056 => "EllipsoidGeoKey",
            2057 => "EllipsoidSemiMajorAxisGeoKey",
            2058 => "EllipsoidSemiMinorAxisGeoKey",
            2059 => "EllipsoidInvFlatteningGeoKey",
            3072 => "ProjectedCRSGeoKey",
            3073 => "ProjectedCitationGeoKey",
            3074 => "ProjectionGeoKey",
            3075 => "ProjMethodGeoKey",
            3076 => "ProjLinearUnitsGeoKey",
            4096 => "VerticalGeoKey",
            4097 => "VerticalCitationGeoKey",
            4098 => "VerticalDatumGeoKey",
            4099 => "VerticalUnitsGeoKey",
            _ => return None,
        })
    }

    /// The key's value as one short, when it is one.
    pub fn short(&self) -> Option<u16> {
        match &self.value {
            GeoKeyValue::Short(value) => Some(*value),
            GeoKeyValue::Shorts(values) if values.len() == 1 => Some(values[0]),
            _ => None,
        }
    }
}

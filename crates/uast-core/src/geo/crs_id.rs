//! A reference to a coordinate reference system by register and code.

use super::{AxisOrder, CrsAuthority, CrsInfo, CrsKind};
use crate::LanguageError;
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

/// A coordinate reference system named by a register and a code: `EPSG:4326`.
///
/// Files name the same system in several spellings, and they are one value here:
///
/// - `EPSG:4326`, the short form, in any case;
/// - `urn:ogc:def:crs:EPSG::4326`, the OGC URN, with or without a register version;
/// - `http://www.opengis.net/def/crs/EPSG/0/4326`, the OGC URL, over http or https;
/// - `CRS:84`, the WMS spelling of `OGC:CRS84`.
///
/// The code is open data — registers grow — so it is kept as written, upper-cased
/// so that `ogc:crs84` and `OGC:CRS84` compare equal. An EPSG code must be a number.
/// `Display` writes the short form, and [`CrsId::urn`] and [`CrsId::url`] the others.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CrsId {
    authority: CrsAuthority,
    code: String,
}

impl CrsId {
    /// A reference from a register and a code, checked as parsing checks it.
    pub fn new(authority: CrsAuthority, code: &str) -> Result<Self, LanguageError> {
        // A register given by name is the variant the name covers, so a value
        // written out and read back is the value it was.
        let authority = match authority {
            CrsAuthority::Other(name) => CrsAuthority::of_name(&name)
                .ok_or_else(|| LanguageError(format!("{name:?} is not a CRS register")))?,
            known => known,
        };
        let mut code = code.trim().to_ascii_uppercase();
        let well_formed = !code.is_empty()
            && code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
        if !well_formed || (authority == CrsAuthority::Epsg && code.parse::<u32>().is_err()) {
            return Err(LanguageError(format!(
                "{code:?} is not a {authority} CRS code"
            )));
        }
        // An EPSG code is a number: `04326` is `4326`.
        if let (CrsAuthority::Epsg, Ok(number)) = (&authority, code.parse::<u32>()) {
            code = number.to_string();
        }
        Ok(Self { authority, code })
    }

    /// An EPSG code.
    pub fn epsg(code: u32) -> Self {
        Self {
            authority: CrsAuthority::Epsg,
            code: code.to_string(),
        }
    }

    /// `OGC:CRS84`: WGS 84 with longitude first, the system RFC 7946 fixes for
    /// every GeoJSON file.
    pub fn crs84() -> Self {
        Self {
            authority: CrsAuthority::Ogc,
            code: "CRS84".to_string(),
        }
    }

    /// The register.
    pub fn authority(&self) -> &CrsAuthority {
        &self.authority
    }

    /// The code, upper-cased.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The EPSG number, when this is an EPSG code.
    pub fn epsg_code(&self) -> Option<u32> {
        (self.authority == CrsAuthority::Epsg)
            .then(|| self.code.parse().ok())
            .flatten()
    }

    /// The OGC URN: `urn:ogc:def:crs:EPSG::4326`.
    pub fn urn(&self) -> String {
        format!("urn:ogc:def:crs:{}::{}", self.authority, self.code)
    }

    /// The OGC URL: `http://www.opengis.net/def/crs/EPSG/0/4326`. OGC's own codes
    /// are versioned `1.3` in the register, and every other register `0`.
    pub fn url(&self) -> String {
        let version = if self.authority == CrsAuthority::Ogc {
            "1.3"
        } else {
            "0"
        };
        format!(
            "http://www.opengis.net/def/crs/{}/{version}/{}",
            self.authority, self.code
        )
    }

    /// What the built-in table knows about this system: the common geographic,
    /// projected and geocentric systems, and every UTM zone on WGS 84 and ETRS89.
    pub fn info(&self) -> Option<CrsInfo> {
        let info = |name: &str, kind, axis_order| {
            Some(CrsInfo {
                name: name.to_string(),
                kind,
                axis_order,
            })
        };
        use AxisOrder::{EastNorth, NorthEast, Up};
        use CrsKind::{Geographic2D, Geographic3D, Projected, Vertical};
        match &self.authority {
            CrsAuthority::Ogc => match self.code.as_str() {
                "CRS84" => info("WGS 84 (CRS84)", Geographic2D, EastNorth),
                "CRS84H" => info("WGS 84 (CRS84h)", Geographic3D, EastNorth),
                "CRS83" => info("NAD83 (CRS83)", Geographic2D, EastNorth),
                "CRS27" => info("NAD27 (CRS27)", Geographic2D, EastNorth),
                _ => None,
            },
            CrsAuthority::Epsg => {
                let code = self.epsg_code()?;
                match code {
                    4326 => info("WGS 84", Geographic2D, NorthEast),
                    4979 => info("WGS 84", Geographic3D, NorthEast),
                    4978 => info("WGS 84", CrsKind::Geocentric, AxisOrder::Geocentric),
                    3857 => info("WGS 84 / Pseudo-Mercator", Projected, EastNorth),
                    3395 => info("WGS 84 / World Mercator", Projected, EastNorth),
                    4258 => info("ETRS89", Geographic2D, NorthEast),
                    4937 => info("ETRS89", Geographic3D, NorthEast),
                    4936 => info("ETRS89", CrsKind::Geocentric, AxisOrder::Geocentric),
                    3035 => info("ETRS89-extended / LAEA Europe", Projected, NorthEast),
                    3034 => info("ETRS89-extended / LCC Europe", Projected, NorthEast),
                    4269 => info("NAD83", Geographic2D, NorthEast),
                    4267 => info("NAD27", Geographic2D, NorthEast),
                    5070 => info("NAD83 / Conus Albers", Projected, EastNorth),
                    4283 => info("GDA94", Geographic2D, NorthEast),
                    7844 => info("GDA2020", Geographic2D, NorthEast),
                    4612 => info("JGD2000", Geographic2D, NorthEast),
                    6668 => info("JGD2011", Geographic2D, NorthEast),
                    4490 => info(
                        "China Geodetic Coordinate System 2000",
                        Geographic2D,
                        NorthEast,
                    ),
                    4674 => info("SIRGAS 2000", Geographic2D, NorthEast),
                    27700 => info("OSGB36 / British National Grid", Projected, EastNorth),
                    2154 => info("RGF93 v1 / Lambert-93", Projected, EastNorth),
                    5773 => info("EGM96 height", Vertical, Up),
                    3855 => info("EGM2008 height", Vertical, Up),
                    5703 => info("NAVD88 height", Vertical, Up),
                    32601..=32660 => Some(CrsInfo {
                        name: format!("WGS 84 / UTM zone {}N", code - 32600),
                        kind: Projected,
                        axis_order: EastNorth,
                    }),
                    32701..=32760 => Some(CrsInfo {
                        name: format!("WGS 84 / UTM zone {}S", code - 32700),
                        kind: Projected,
                        axis_order: EastNorth,
                    }),
                    25828..=25838 => Some(CrsInfo {
                        name: format!("ETRS89 / UTM zone {}N", code - 25800),
                        kind: Projected,
                        axis_order: EastNorth,
                    }),
                    26901..=26923 => Some(CrsInfo {
                        name: format!("NAD83 / UTM zone {}N", code - 26900),
                        kind: Projected,
                        axis_order: EastNorth,
                    }),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

impl FromStr for CrsId {
    type Err = LanguageError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let refused = || LanguageError(format!("{value:?} is not a CRS reference"));
        let trimmed = value.trim();
        let lower = trimmed.to_ascii_lowercase();

        // The OGC URN: urn:ogc:def:crs:AUTHORITY:[VERSION]:CODE.
        if lower.starts_with("urn:ogc:def:crs:") {
            let rest = &trimmed["urn:ogc:def:crs:".len()..];
            let mut parts = rest.split(':');
            let (Some(authority), Some(_version), Some(code), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return Err(refused());
            };
            return Self::new(CrsAuthority::of_name(authority).ok_or_else(refused)?, code);
        }

        // The OGC URL: http(s)://www.opengis.net/def/crs/AUTHORITY/VERSION/CODE.
        for prefix in [
            "http://www.opengis.net/def/crs/",
            "https://www.opengis.net/def/crs/",
        ] {
            if lower.starts_with(prefix) {
                let rest = trimmed[prefix.len()..].trim_end_matches('/');
                let mut parts = rest.split('/');
                let (Some(authority), Some(_version), Some(code), None) =
                    (parts.next(), parts.next(), parts.next(), parts.next())
                else {
                    return Err(refused());
                };
                return Self::new(CrsAuthority::of_name(authority).ok_or_else(refused)?, code);
            }
        }

        // WMS 1.3's `CRS:84`, `CRS:83` and `CRS:27` are the OGC codes by another name.
        if let Some(number) = lower.strip_prefix("crs:")
            && matches!(number, "84" | "83" | "27")
        {
            return Self::new(CrsAuthority::Ogc, &format!("CRS{number}"));
        }

        // OGC's codes alone, as some files write them: `CRS84`.
        if matches!(lower.as_str(), "crs84" | "crs84h" | "crs83" | "crs27") {
            return Self::new(CrsAuthority::Ogc, trimmed);
        }

        // The short form: AUTHORITY:CODE.
        let (authority, code) = trimmed.split_once(':').ok_or_else(refused)?;
        Self::new(CrsAuthority::of_name(authority).ok_or_else(refused)?, code)
    }
}

impl TryFrom<String> for CrsId {
    type Error = LanguageError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<CrsId> for String {
    fn from(value: CrsId) -> Self {
        value.to_string()
    }
}

impl fmt::Display for CrsId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.authority, self.code)
    }
}

#[cfg(test)]
mod tests {
    use super::CrsId;
    use crate::geo::{AxisOrder, CrsAuthority, CrsKind};

    #[test]
    fn a_register_given_by_name_round_trips() {
        let named = CrsId::new(CrsAuthority::Other("epsg".to_string()), "4326").unwrap();
        assert_eq!(named, CrsId::epsg(4326));
        assert!(named.info().is_some());
        assert!(CrsId::new(CrsAuthority::Other("bad name".to_string()), "1").is_err());

        // The IAU's two registers stay apart.
        let mars_2015: CrsId = "IAU_2015:49900".parse().unwrap();
        let mars_2000: CrsId = "IAU2000:49900".parse().unwrap();
        assert_eq!(mars_2015.authority(), &CrsAuthority::Iau);
        assert_ne!(mars_2015, mars_2000);
        for id in [mars_2015, mars_2000] {
            assert_eq!(id.to_string().parse::<CrsId>().unwrap(), id);
        }
    }

    #[test]
    fn every_spelling_is_one_value() {
        let wgs84 = CrsId::epsg(4326);
        for spelling in [
            "EPSG:4326",
            "epsg:4326",
            "EPSG:04326",
            "urn:ogc:def:crs:EPSG::4326",
            "urn:ogc:def:crs:EPSG:9.8.15:4326",
            "http://www.opengis.net/def/crs/EPSG/0/4326",
            "https://www.opengis.net/def/crs/EPSG/0/4326/",
        ] {
            assert_eq!(spelling.parse::<CrsId>().unwrap(), wgs84, "{spelling}");
        }
        for spelling in [
            "OGC:CRS84",
            "ogc:crs84",
            "CRS:84",
            "CRS84",
            "urn:ogc:def:crs:OGC:1.3:CRS84",
            "http://www.opengis.net/def/crs/OGC/1.3/CRS84",
        ] {
            assert_eq!(
                spelling.parse::<CrsId>().unwrap(),
                CrsId::crs84(),
                "{spelling}"
            );
        }
    }

    #[test]
    fn the_other_spellings_are_written_back() {
        let wgs84 = CrsId::epsg(4326);
        assert_eq!(wgs84.to_string(), "EPSG:4326");
        assert_eq!(wgs84.urn(), "urn:ogc:def:crs:EPSG::4326");
        assert_eq!(wgs84.url(), "http://www.opengis.net/def/crs/EPSG/0/4326");
        assert_eq!(
            CrsId::crs84().url(),
            "http://www.opengis.net/def/crs/OGC/1.3/CRS84"
        );
        for id in [wgs84.clone(), CrsId::crs84()] {
            assert_eq!(id.urn().parse::<CrsId>().unwrap(), id);
            assert_eq!(id.url().parse::<CrsId>().unwrap(), id);
            let json = serde_json::to_string(&id).unwrap();
            assert_eq!(serde_json::from_str::<CrsId>(&json).unwrap(), id);
        }
    }

    #[test]
    fn malformed_references_are_refused() {
        for bad in [
            "",
            "4326",
            "EPSG:",
            "EPSG:abc",
            "EPSG:43 26",
            "urn:ogc:def:crs:EPSG:4326",
            "http://www.opengis.net/def/crs/EPSG/4326",
            ":4326",
        ] {
            assert!(bad.parse::<CrsId>().is_err(), "{bad:?}");
        }
        let esri: CrsId = "ESRI:54009".parse().unwrap();
        assert_eq!(esri.authority(), &CrsAuthority::Esri);
        let local: CrsId = "IGNF:LAMB93".parse().unwrap();
        assert_eq!(local.authority(), &CrsAuthority::Other("IGNF".into()));
    }

    #[test]
    fn the_same_datum_has_two_axis_orders() {
        let epsg = CrsId::epsg(4326).info().unwrap();
        let ogc = CrsId::crs84().info().unwrap();
        assert_eq!(epsg.kind, CrsKind::Geographic2D);
        assert_eq!(epsg.axis_order, AxisOrder::NorthEast);
        assert_eq!(ogc.axis_order, AxisOrder::EastNorth);
        assert!(ogc.kind.is_geographic());
    }

    #[test]
    fn utm_zones_and_projections_are_known() {
        let zone = CrsId::epsg(32633).info().unwrap();
        assert_eq!(zone.name, "WGS 84 / UTM zone 33N");
        assert_eq!(zone.kind, CrsKind::Projected);
        assert_eq!(zone.axis_order, AxisOrder::EastNorth);
        assert_eq!(
            CrsId::epsg(32760).info().unwrap().name,
            "WGS 84 / UTM zone 60S"
        );
        assert_eq!(
            CrsId::epsg(3035).info().unwrap().axis_order,
            AxisOrder::NorthEast
        );
        assert_eq!(
            CrsId::epsg(4978).info().unwrap().axis_order,
            AxisOrder::Geocentric
        );
        assert_eq!(CrsId::epsg(5773).info().unwrap().kind, CrsKind::Vertical);
        assert_eq!(CrsId::epsg(1).info(), None, "unknown, still well formed");
    }
}

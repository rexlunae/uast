use crate::wkt_crs_reader::Reader;
use crate::{WktCrs, WktCrsError};
use serde::{Deserialize, Serialize};

/// A reader for coordinate reference systems in well-known text: WKT 1 (OGC
/// 01-009), its ESRI flavour, and WKT 2 (ISO 19162).
///
/// The text is read losslessly into a tree of elements, then the facts a reader
/// of coordinates needs are taken from it: what the system measures, its
/// register code, its axis order, its datum, ellipsoid and projection. The
/// register code is checked against what the built-in table knows of it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WktCrsParser;

impl WktCrsParser {
    /// Reads one CRS definition.
    pub fn parse(source: &str) -> Result<WktCrs, WktCrsError> {
        Reader::new(source).read()
    }
}

#[cfg(test)]
mod tests {
    use super::WktCrsParser;
    use crate::{WktCrsError, WktCrsVersion};
    use uast_core::{AttributeValue, AxisOrder, CrsId, CrsKind, GeoNode, NodeType};

    /// What GDAL writes for EPSG:4326 in WKT 1.
    const WGS84_WKT1: &str = r#"GEOGCS["WGS 84",
    DATUM["WGS_1984",
        SPHEROID["WGS 84",6378137,298.257223563,
            AUTHORITY["EPSG","7030"]],
        AUTHORITY["EPSG","6326"]],
    PRIMEM["Greenwich",0,
        AUTHORITY["EPSG","8901"]],
    UNIT["degree",0.0174532925199433,
        AUTHORITY["EPSG","9122"]],
    AXIS["Latitude",NORTH],
    AXIS["Longitude",EAST],
    AUTHORITY["EPSG","4326"]]"#;

    /// What ArcGIS writes into a shapefile's `.prj`.
    const WGS84_ESRI: &str = r#"GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#;

    /// What PROJ writes for EPSG:32633 in WKT 2.
    const UTM_WKT2: &str = r#"PROJCRS["WGS 84 / UTM zone 33N",
    BASEGEOGCRS["WGS 84",
        DATUM["World Geodetic System 1984",
            ELLIPSOID["WGS 84",6378137,298.257223563,
                LENGTHUNIT["metre",1]]],
        PRIMEM["Greenwich",0,
            ANGLEUNIT["degree",0.0174532925199433]],
        ID["EPSG",4326]],
    CONVERSION["UTM zone 33N",
        METHOD["Transverse Mercator",
            ID["EPSG",9807]],
        PARAMETER["Latitude of natural origin",0,
            ANGLEUNIT["degree",0.0174532925199433],
            ID["EPSG",8801]]],
    CS[Cartesian,2],
        AXIS["(E)",east,
            ORDER[1],
            LENGTHUNIT["metre",1]],
        AXIS["(N)",north,
            ORDER[2],
            LENGTHUNIT["metre",1]],
    ID["EPSG",32633]]"#;

    #[test]
    fn gdal_wkt1_states_its_code_and_axes() {
        let crs = WktCrsParser::parse(WGS84_WKT1).expect("the CRS reads");
        assert_eq!(crs.version, WktCrsVersion::Wkt1);
        assert_eq!(crs.keyword, "GEOGCS");
        assert_eq!(crs.name.as_deref(), Some("WGS 84"));
        assert_eq!(crs.kind, Some(CrsKind::Geographic2D));
        assert_eq!(crs.id, Some(CrsId::epsg(4326)));
        assert_eq!(crs.axis_order, Some(AxisOrder::NorthEast));
        assert!(crs.axis_order_stated);
        assert_eq!(crs.kind_ok, Some(true));
        assert_eq!(crs.axis_order_ok, Some(true));
        assert_eq!(crs.datum.as_deref(), Some("WGS_1984"));
        let (ellipsoid, a, f) = crs.ellipsoid.clone().expect("a spheroid");
        assert_eq!(ellipsoid, "WGS 84");
        assert_eq!((a.value(), f.value()), (6_378_137.0, 298.257223563));

        let top = crs.tree.body().expect("a body");
        assert_eq!(crs.tree.node(top).node_type, GeoNode::Crs.node_type());
    }

    #[test]
    fn esri_wkt_takes_the_wkt1_defaults() {
        let crs = WktCrsParser::parse(WGS84_ESRI).expect("the CRS reads");
        assert_eq!(crs.version, WktCrsVersion::Wkt1Esri);
        assert_eq!(crs.id, None);
        assert_eq!(crs.axis_order, Some(AxisOrder::EastNorth));
        assert!(!crs.axis_order_stated);
        assert_eq!(crs.axis_order_ok, None);
    }

    #[test]
    fn wkt2_orders_its_axes_and_names_its_method() {
        let crs = WktCrsParser::parse(UTM_WKT2).expect("the CRS reads");
        assert_eq!(crs.version, WktCrsVersion::Wkt2);
        assert_eq!(crs.kind, Some(CrsKind::Projected));
        assert_eq!(crs.id, Some(CrsId::epsg(32633)));
        assert_eq!(crs.axis_order, Some(AxisOrder::EastNorth));
        assert_eq!(crs.projection.as_deref(), Some("Transverse Mercator"));
        assert_eq!(crs.datum.as_deref(), Some("World Geodetic System 1984"));
        assert_eq!(crs.kind_ok, Some(true));
        assert_eq!(crs.axis_order_ok, Some(true));
    }

    #[test]
    fn the_root_states_the_version() {
        for (text, name) in [(WGS84_WKT1, "1"), (WGS84_ESRI, "1-esri"), (UTM_WKT2, "2")] {
            let crs = WktCrsParser::parse(text).expect("the CRS reads");
            assert_eq!(crs.version.name(), name);
            assert_eq!(
                crs.tree.node(crs.tree.root()).attribute("version"),
                Some(&AttributeValue::Text(name.to_string()))
            );
        }
    }

    #[test]
    fn an_ensemble_names_the_datum() {
        let crs = WktCrsParser::parse(
            r#"GEOGCRS["WGS 84",ENSEMBLE["World Geodetic System 1984 ensemble",MEMBER["WGS 84 (G1762)"],ELLIPSOID["WGS 84",6378137,298.257223563]],CS[ellipsoidal,2],AXIS["Lat",north],AXIS["Lon",east],ID["EPSG",4326]]"#,
        )
        .expect("the CRS reads");
        assert_eq!(
            crs.datum.as_deref(),
            Some("World Geodetic System 1984 ensemble")
        );
        assert_eq!(crs.axis_order, Some(AxisOrder::NorthEast));
    }

    #[test]
    fn oblique_axes_are_stated_but_unordered() {
        let crs = WktCrsParser::parse(
            r#"DERIVEDPROJCRS["Oblique",CS[Cartesian,2],AXIS["I",northEast],AXIS["J",northWest]]"#,
        )
        .expect("the CRS reads");
        assert_eq!(crs.kind, Some(CrsKind::Projected));
        assert!(crs.axis_order_stated);
        assert_eq!(crs.axis_order, None);
    }

    #[test]
    fn a_wrong_axis_claim_is_kept_and_judged() {
        let swapped = WGS84_WKT1.replace(
            "AXIS[\"Latitude\",NORTH],\n    AXIS[\"Longitude\",EAST]",
            "AXIS[\"Longitude\",EAST],\n    AXIS[\"Latitude\",NORTH]",
        );
        assert_ne!(swapped, WGS84_WKT1);
        let crs = WktCrsParser::parse(&swapped).expect("the CRS reads");
        assert_eq!(crs.axis_order, Some(AxisOrder::EastNorth));
        assert_eq!(crs.axis_order_ok, Some(false));
    }

    #[test]
    fn the_text_is_kept_whole() {
        let crs = WktCrsParser::parse(WGS84_WKT1).unwrap();
        // Every byte is under some leaf, so the leaves write the text back.
        let mut covered = vec![false; WGS84_WKT1.len()];
        crs.tree.check().expect("the tree is well formed");
        for id in crs.tree.pre_order_ids() {
            let node = crs.tree.node(id);
            if node.children.is_empty() {
                for byte in node.span.start..node.span.end {
                    covered[byte as usize] = true;
                }
            }
        }
        assert!(covered.iter().all(|&c| c));
        let quoted = crs
            .tree
            .pre_order_ids()
            .into_iter()
            .filter(|&id| crs.tree.node(id).node_type == NodeType::STRING)
            .count();
        assert!(quoted > 10);
    }

    #[test]
    fn quotes_inside_text_are_doubled() {
        let crs = WktCrsParser::parse(r#"LOCAL_CS["the ""local"" one",UNIT["m",1]]"#).unwrap();
        assert_eq!(crs.name.as_deref(), Some(r#"the "local" one"#));
        assert_eq!(crs.kind, None);
    }

    #[test]
    fn broken_text_is_refused_with_its_offset() {
        assert_eq!(
            WktCrsParser::parse(r#"GEOGCS["x"#),
            Err(WktCrsError::UnterminatedString { offset: 7 })
        );
        assert_eq!(
            WktCrsParser::parse(r#"GEOGCS["x")"#),
            Err(WktCrsError::Unexpected {
                offset: 10,
                expected: "]"
            })
        );
        assert_eq!(
            WktCrsParser::parse(r#"GEOGCS["x"] x"#),
            Err(WktCrsError::TrailingContent { offset: 12 })
        );
        let deep = format!("{}1{}", "A[".repeat(100), "]".repeat(100));
        assert_eq!(
            WktCrsParser::parse(&deep),
            Err(WktCrsError::DepthLimit { depth: 64 })
        );
    }
}

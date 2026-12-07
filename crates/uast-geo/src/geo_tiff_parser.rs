use crate::tiff_reader::Reader;
use crate::{GeoKey, GeoKeyValue, GeoTiff, RasterType, TiffDirectory, TiffError};
use serde::{Deserialize, Serialize};
use uast_core::{CrsId, CrsKind};

const PIXEL_SCALE: u16 = 33550;
const TIEPOINT: u16 = 33922;
const TRANSFORMATION: u16 = 34264;
const KEY_DIRECTORY: u16 = 34735;
const DOUBLE_PARAMS: u16 = 34736;
const ASCII_PARAMS: u16 = 34737;
/// The code GeoTIFF uses for "described by other keys".
const USER_DEFINED: u16 = 32767;

/// A reader for GeoTIFF: a TIFF's structure, then the georeferencing of its
/// first image — the key directory with each key's value resolved from where
/// its location says, the model type, raster type and CRS, and the tie points,
/// scale or transformation. The model type is checked against the register's
/// kind for the CRS (`kind_ok`). A TIFF without georeferencing reads as one with
/// none of it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoTiffParser;

impl GeoTiffParser {
    pub fn parse(bytes: &[u8]) -> Result<GeoTiff, TiffError> {
        let tiff = Reader::read(bytes, true)?;
        let empty = TiffDirectory {
            node: tiff.tree.root(),
            offset: 0,
            entries: Vec::new(),
        };
        let first = tiff.directories.first().unwrap_or(&empty).clone();
        let numbers = |tag| first.entry(tag).map(|entry| entry.numbers.clone());

        let directory: Vec<u16> = numbers(KEY_DIRECTORY)
            .unwrap_or_default()
            .iter()
            .map(|n| n.value() as u16)
            .collect();
        let doubles = numbers(DOUBLE_PARAMS).unwrap_or_default();
        let ascii = first
            .entry(ASCII_PARAMS)
            .and_then(|entry| entry.text.clone())
            .unwrap_or_default();

        let version = (directory.len() >= 4).then(|| (directory[0], directory[1], directory[2]));
        let declared = directory.get(3).copied().unwrap_or(0) as usize;
        let keys: Vec<GeoKey> = directory
            .get(4..)
            .unwrap_or_default()
            .as_chunks::<4>()
            .0
            .iter()
            .take(declared)
            .map(|&[id, location, count, offset]| {
                let range = usize::from(offset)..usize::from(offset) + usize::from(count);
                let value = match location {
                    0 => GeoKeyValue::Short(offset),
                    KEY_DIRECTORY => directory
                        .get(range)
                        .map_or(GeoKeyValue::Missing, |s| GeoKeyValue::Shorts(s.to_vec())),
                    DOUBLE_PARAMS => doubles
                        .get(range)
                        .map_or(GeoKeyValue::Missing, |d| GeoKeyValue::Doubles(d.to_vec())),
                    ASCII_PARAMS => ascii.get(range).map_or(GeoKeyValue::Missing, |t| {
                        GeoKeyValue::Text(t.trim_end_matches('|').to_string())
                    }),
                    _ => GeoKeyValue::Missing,
                };
                GeoKey {
                    id,
                    location,
                    count,
                    value,
                }
            })
            .collect();
        let key = |id: u16| keys.iter().find(|key| key.id == id);
        let short = |id: u16| key(id).and_then(GeoKey::short);

        let model_type = short(1024).and_then(|code| match code {
            1 => Some(CrsKind::Projected),
            2 => Some(CrsKind::Geographic2D),
            3 => Some(CrsKind::Geocentric),
            _ => None,
        });
        let code_key = match model_type {
            Some(CrsKind::Projected) => 3072,
            _ => 2048,
        };
        let crs = short(code_key)
            .filter(|&code| code != 0 && code != USER_DEFINED)
            .map(|code| CrsId::epsg(code.into()));
        let kind_ok = crs
            .as_ref()
            .and_then(CrsId::info)
            .zip(model_type)
            .map(|(info, model)| match model {
                CrsKind::Geographic2D => info.kind.is_geographic(),
                other => info.kind == other,
            });
        let citation = key(1026).and_then(|key| match &key.value {
            GeoKeyValue::Text(text) => Some(text.clone()),
            _ => None,
        });

        Ok(GeoTiff {
            width: first.number(256),
            height: first.number(257),
            version,
            raster_type: short(1025).and_then(RasterType::of_code),
            model_type,
            crs,
            kind_ok,
            citation,
            pixel_scale: numbers(PIXEL_SCALE),
            tiepoints: numbers(TIEPOINT)
                .unwrap_or_default()
                .as_chunks::<6>()
                .0
                .iter()
                .map(|tiepoint| tiepoint.to_vec())
                .collect(),
            transformation: numbers(TRANSFORMATION),
            keys,
            tiff,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::GeoTiffParser;
    use crate::{GeoKeyValue, RasterType, TiffError, TiffFieldType, TiffParser};
    use uast_core::{AttributeValue, ByteOrder, CrsId, CrsKind};

    /// One tag of a test file: its id, type, and values as bytes in the file's order.
    struct Tag {
        id: u16,
        field_type: u16,
        count: u32,
        data: Vec<u8>,
    }

    fn shorts(order: ByteOrder, id: u16, values: &[u16]) -> Tag {
        Tag {
            id,
            field_type: 3,
            count: values.len() as u32,
            data: values.iter().flat_map(|v| order.write_u16(*v)).collect(),
        }
    }

    fn doubles(order: ByteOrder, id: u16, values: &[f64]) -> Tag {
        Tag {
            id,
            field_type: 12,
            count: values.len() as u32,
            data: values
                .iter()
                .flat_map(|v| order.write_u64(v.to_bits()))
                .collect(),
        }
    }

    fn ascii(id: u16, text: &str) -> Tag {
        let mut data = text.as_bytes().to_vec();
        data.push(0);
        Tag {
            id,
            field_type: 2,
            count: data.len() as u32,
            data,
        }
    }

    /// A classic TIFF with one directory of these tags, values after it.
    fn tiff(order: ByteOrder, mut tags: Vec<Tag>) -> Vec<u8> {
        tags.sort_by_key(|tag| tag.id);
        let mut bytes = match order {
            ByteOrder::Little => b"II".to_vec(),
            ByteOrder::Big => b"MM".to_vec(),
        };
        bytes.extend(order.write_u16(42));
        bytes.extend(order.write_u32(8));
        let directory_length = 2 + 12 * tags.len() + 4;
        let mut values: Vec<u8> = Vec::new();
        let mut entries = order.write_u16(tags.len() as u16).to_vec();
        for tag in &tags {
            entries.extend(order.write_u16(tag.id));
            entries.extend(order.write_u16(tag.field_type));
            entries.extend(order.write_u32(tag.count));
            if tag.data.len() <= 4 {
                let mut field = tag.data.clone();
                field.resize(4, 0);
                entries.extend(field);
            } else {
                let offset = 8 + directory_length + values.len();
                entries.extend(order.write_u32(offset as u32));
                values.extend(&tag.data);
            }
        }
        entries.extend(order.write_u32(0));
        bytes.extend(entries);
        bytes.extend(values);
        bytes
    }

    /// A 100×100 UTM zone 33N image with 30 m pixels, as GDAL writes one.
    fn utm(order: ByteOrder) -> Vec<u8> {
        tiff(
            order,
            vec![
                shorts(order, 256, &[100]),
                shorts(order, 257, &[100]),
                doubles(order, 33550, &[30.0, 30.0, 0.0]),
                doubles(order, 33922, &[0.0, 0.0, 0.0, 500_000.0, 4_200_000.0, 0.0]),
                shorts(
                    order,
                    34735,
                    &[
                        1, 1, 0, 4, //
                        1024, 0, 1, 1, //
                        1025, 0, 1, 1, //
                        1026, 34737, 22, 0, //
                        3072, 0, 1, 32633,
                    ],
                ),
                ascii(34737, "WGS 84 / UTM zone 33N|"),
            ],
        )
    }

    #[test]
    fn a_geotiff_names_its_crs_and_its_pixels() {
        for order in [ByteOrder::Little, ByteOrder::Big] {
            let geo = GeoTiffParser::parse(&utm(order)).expect("the file reads");
            geo.tiff.tree.check().expect("the tree is well formed");
            assert_eq!(geo.tiff.byte_order, order);
            assert_eq!((geo.width, geo.height), (Some(100), Some(100)));
            assert_eq!(geo.version, Some((1, 1, 0)));
            assert_eq!(geo.model_type, Some(CrsKind::Projected));
            assert_eq!(geo.raster_type, Some(RasterType::PixelIsArea));
            assert_eq!(geo.crs, Some(CrsId::epsg(32633)));
            assert_eq!(geo.kind_ok, Some(true));
            assert_eq!(geo.citation.as_deref(), Some("WGS 84 / UTM zone 33N"));
            assert_eq!(geo.keys.len(), 4);

            // The world file is centred on the first pixel.
            let world = geo.world_file().expect("scale and a tie point");
            assert_eq!(world.pixel_to_world(0.0, 0.0), (500_015.0, 4_199_985.0));
        }
    }

    #[test]
    fn a_geographic_model_with_a_projected_code_is_judged() {
        let order = ByteOrder::Little;
        let bytes = tiff(
            order,
            vec![shorts(
                order,
                34735,
                &[1, 1, 0, 2, 1024, 0, 1, 2, 2048, 0, 1, 3857],
            )],
        );
        let geo = GeoTiffParser::parse(&bytes).unwrap();
        assert_eq!(geo.crs, Some(CrsId::epsg(3857)));
        assert_eq!(geo.kind_ok, Some(false));
    }

    #[test]
    fn a_user_defined_code_names_no_crs() {
        let order = ByteOrder::Little;
        let bytes = tiff(
            order,
            vec![shorts(
                order,
                34735,
                &[1, 1, 0, 2, 1024, 0, 1, 1, 3072, 0, 1, 32767],
            )],
        );
        let geo = GeoTiffParser::parse(&bytes).unwrap();
        assert_eq!(geo.model_type, Some(CrsKind::Projected));
        assert_eq!(geo.crs, None);
        assert_eq!(geo.kind_ok, None);
    }

    #[test]
    fn bigtiff_reads_eight_byte_offsets() {
        // "II", 43, offset size 8, 0, the first directory at 16.
        let mut bytes = b"II".to_vec();
        bytes.extend(43u16.to_le_bytes());
        bytes.extend(8u16.to_le_bytes());
        bytes.extend(0u16.to_le_bytes());
        bytes.extend(16u64.to_le_bytes());
        // One entry: ImageWidth, SHORT, one value, 100 inline; no next directory.
        bytes.extend(1u64.to_le_bytes());
        bytes.extend(256u16.to_le_bytes());
        bytes.extend(3u16.to_le_bytes());
        bytes.extend(1u64.to_le_bytes());
        bytes.extend([100, 0, 0, 0, 0, 0, 0, 0]);
        bytes.extend(0u64.to_le_bytes());
        let tiff = TiffParser::parse(&bytes).expect("the file reads");
        tiff.tree.check().expect("the tree is well formed");
        assert!(tiff.big);
        assert_eq!(tiff.directories.len(), 1);
        assert_eq!(tiff.directories[0].number(256), Some(100));
    }

    #[test]
    fn plain_tiff_reads_typed_values() {
        let order = ByteOrder::Little;
        let raw = |id, field_type, count, data: Vec<u8>| Tag {
            id,
            field_type,
            count,
            data,
        };
        let bytes = tiff(
            order,
            vec![
                raw(50000, 1, 2, vec![1, 2]),
                raw(50001, 6, 1, vec![0xFF]),
                raw(50002, 14, 1, vec![0; 4]),
            ],
        );
        let tiff = TiffParser::parse(&bytes).expect("the file reads");
        tiff.tree.check().expect("the tree is well formed");
        assert_eq!(
            tiff.tree
                .node(tiff.tree.root())
                .attribute(uast_core::AttributeKey::Language),
            Some(&AttributeValue::Text("code:tiff".to_string()))
        );
        let directory = &tiff.directories[0];
        let numbers = |tag| {
            directory
                .entry(tag)
                .unwrap()
                .numbers
                .iter()
                .map(|n| n.value())
                .collect::<Vec<_>>()
        };
        assert_eq!(numbers(50000), vec![1.0, 2.0], "BYTE values are numbers");
        assert_eq!(numbers(50001), vec![-1.0], "SBYTE is signed");
        let unknown = directory.entry(50002).unwrap();
        assert_eq!(unknown.field_type, None);
        assert_eq!(
            directory.entry(50000).unwrap().field_type,
            Some(TiffFieldType::Byte)
        );
    }

    #[test]
    fn an_overflowing_bigtiff_count_is_refused() {
        let mut bytes = b"II".to_vec();
        bytes.extend(43u16.to_le_bytes());
        bytes.extend(8u16.to_le_bytes());
        bytes.extend(0u16.to_le_bytes());
        bytes.extend(16u64.to_le_bytes());
        bytes.extend(1u64.to_le_bytes());
        bytes.extend(33550u16.to_le_bytes());
        bytes.extend(12u16.to_le_bytes()); // DOUBLE
        bytes.extend(u64::MAX.to_le_bytes());
        bytes.extend(0u64.to_le_bytes());
        bytes.extend(0u64.to_le_bytes());
        assert!(matches!(
            TiffParser::parse(&bytes),
            Err(TiffError::Truncated { .. })
        ));
    }

    #[test]
    fn non_finite_tags_have_no_world_file() {
        let order = ByteOrder::Little;
        let bytes = tiff(
            order,
            vec![
                doubles(order, 33550, &[f64::NAN, 30.0, 0.0]),
                doubles(order, 33922, &[0.0, 0.0, 0.0, 500_000.0, 4_200_000.0, 0.0]),
            ],
        );
        let geo = GeoTiffParser::parse(&bytes).unwrap();
        assert_eq!(geo.world_file(), None);
    }

    #[test]
    fn a_key_pointing_past_its_params_is_missing() {
        let order = ByteOrder::Little;
        let bytes = tiff(
            order,
            vec![shorts(order, 34735, &[1, 1, 0, 1, 2057, 34736, 1, 5])],
        );
        let geo = GeoTiffParser::parse(&bytes).unwrap();
        assert_eq!(geo.keys[0].value, GeoKeyValue::Missing);
    }

    #[test]
    fn values_out_of_line_say_whose_they_are() {
        let tiff = TiffParser::parse(&utm(ByteOrder::Little)).unwrap();
        let body = tiff.tree.body().unwrap();
        let values: Vec<_> = tiff
            .tree
            .node(body)
            .children
            .iter()
            .filter(|&&id| {
                tiff.tree.node(id).attribute("role")
                    == Some(&AttributeValue::Text("values".to_string()))
            })
            .collect();
        assert_eq!(
            values.len(),
            4,
            "scale, tie point, keys and text lie outside"
        );
        for &&id in &values {
            assert!(matches!(
                tiff.tree.node(id).attribute("entry"),
                Some(AttributeValue::NodeRef(_))
            ));
        }
    }

    #[test]
    fn broken_structure_is_refused() {
        assert!(matches!(
            TiffParser::parse(b"XX*\0\x08\0\0\0"),
            Err(TiffError::BadHeader { offset: 0, .. })
        ));
        assert!(matches!(
            TiffParser::parse(b"II\x2b\0\x04\0\0\0"),
            Err(TiffError::Truncated { .. })
        ));
        // A directory that points back at itself.
        let mut looped = tiff(
            ByteOrder::Little,
            vec![shorts(ByteOrder::Little, 256, &[1])],
        );
        let next = looped.len() - 4;
        looped[next..].copy_from_slice(&8u32.to_le_bytes());
        assert_eq!(
            TiffParser::parse(&looped),
            Err(TiffError::DirectoryLoop { offset: 8 })
        );
        // An entry whose values run past the end.
        let mut short = utm(ByteOrder::Little);
        short.truncate(short.len() - 10);
        assert!(matches!(
            TiffParser::parse(&short),
            Err(TiffError::Truncated { .. })
        ));
    }
}

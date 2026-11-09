//! A TIFF's georeferencing.

use crate::{GeoKey, RasterType, Tiff, WorldFile};
use serde::{Deserialize, Serialize};
use uast_core::{CrsId, CrsKind, Ordinate};

/// What a GeoTIFF says about where its pixels are: the key directory, the
/// tie points, scale or transformation, and the CRS they name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoTiff {
    /// The file's structure.
    pub tiff: Tiff,
    /// The first image's width and height in pixels.
    pub width: Option<u64>,
    pub height: Option<u64>,
    /// The key directory's version, revision and minor revision: 1.1.0 is
    /// GeoTIFF 1.0, 1.1.1 is GeoTIFF 1.1.
    pub version: Option<(u16, u16, u16)>,
    pub keys: Vec<GeoKey>,
    /// `GTModelTypeGeoKey`: projected, geographic or geocentric.
    pub model_type: Option<CrsKind>,
    pub raster_type: Option<RasterType>,
    /// The CRS the projected or geodetic CRS key names, as an EPSG code.
    /// 32767 is "user-defined", described by other keys, and names no code.
    pub crs: Option<CrsId>,
    /// `GTCitationGeoKey`.
    pub citation: Option<String>,
    /// `ModelPixelScaleTag`: the x, y and z size of a pixel.
    pub pixel_scale: Option<Vec<Ordinate>>,
    /// `ModelTiepointTag`, in sixes: raster I, J, K, then model X, Y, Z.
    pub tiepoints: Vec<Vec<Ordinate>>,
    /// `ModelTransformationTag`: a 4×4 matrix, row by row.
    pub transformation: Option<Vec<Ordinate>>,
    /// Whether the model type agrees with the register's kind for `crs`, when
    /// the built-in table knows the code.
    pub kind_ok: Option<bool>,
}

impl GeoTiff {
    /// The world file the tags imply, when they give an affine map: the
    /// transformation, or one tie point with a scale. A `PixelIsArea` raster's
    /// tags place the corner of the first pixel, and a world file its centre,
    /// so the origin moves half a pixel.
    pub fn world_file(&self) -> Option<WorldFile> {
        let (a, b, d, e, f, h) = if let Some(m) = &self.transformation {
            if m.len() < 8 {
                return None;
            }
            let v = |i: usize| m[i].value();
            (v(0), v(1), v(3), v(4), v(5), v(7))
        } else {
            let scale = self.pixel_scale.as_ref()?;
            let tie = self.tiepoints.first()?;
            if scale.len() < 2 || tie.len() < 6 {
                return None;
            }
            let (sx, sy) = (scale[0].value(), scale[1].value());
            let (i, j, x, y) = (
                tie[0].value(),
                tie[1].value(),
                tie[3].value(),
                tie[4].value(),
            );
            (sx, 0.0, x - i * sx, 0.0, -sy, y + j * sy)
        };
        let half = if self.raster_type == Some(RasterType::PixelIsPoint) {
            0.0
        } else {
            0.5
        };
        let coefficients = [a, e, b, f, d + (a + b) * half, h + (e + f) * half];
        // A world file holds six finite numbers; NaN or an overflowed origin
        // has no world file.
        if !coefficients.iter().all(|value| value.is_finite()) {
            return None;
        }
        let [a, d, b, e, c, f] = coefficients.map(Ordinate::new);
        Some(WorldFile { a, d, b, e, c, f })
    }
}

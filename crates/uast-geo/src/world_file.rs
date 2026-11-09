//! The six numbers of a world file.

use serde::{Deserialize, Serialize};
use uast_core::Ordinate;

/// An affine map from a pixel's column and row to map x and y: a `.tfw`,
/// `.jgw`, `.pgw` beside an image, or what a GeoTIFF's tags imply.
///
/// The file writes the coefficients one per line in the order A, D, B, E, C, F,
/// and (C, F) is the centre of the top-left pixel, not its corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorldFile {
    /// The x size of a pixel.
    pub a: Ordinate,
    /// The rotation term for y by column.
    pub d: Ordinate,
    /// The rotation term for x by row.
    pub b: Ordinate,
    /// The y size of a pixel, negative for a north-up image.
    pub e: Ordinate,
    /// The x of the top-left pixel's centre.
    pub c: Ordinate,
    /// The y of the top-left pixel's centre.
    pub f: Ordinate,
}

impl WorldFile {
    /// Where a pixel position lands, in the image's map coordinates. Whole
    /// numbers are pixel centres.
    pub fn pixel_to_world(&self, column: f64, row: f64) -> (f64, f64) {
        (
            self.a.value() * column + self.b.value() * row + self.c.value(),
            self.d.value() * column + self.e.value() * row + self.f.value(),
        )
    }

    /// The text of a world file, one coefficient per line.
    pub fn to_text(&self) -> String {
        [self.a, self.d, self.b, self.e, self.c, self.f]
            .iter()
            .map(|value| format!("{value}\n"))
            .collect()
    }
}

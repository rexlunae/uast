//! A value of the Simple Features model.

use super::{CoordinateDimension, Envelope, GeometryIssue, GeometryKind, Position};
use serde::{Deserialize, Serialize};

/// One geometry, as every geospatial reader builds it.
///
/// The shape of each variant follows the model: a polygon is a list of rings
/// (the exterior first, then holes), a ring a list of positions. Kinds whose parts
/// are themselves of several kinds — a compound curve's line strings and circular
/// strings, a curve polygon's rings — hold `Geometry` values, and the model's
/// rules say which kinds may appear there.
///
/// An empty geometry is a variant with no parts, except the point, whose empty
/// form is `Point(None)`: `POINT EMPTY` in WKT, a point of NaNs in WKB.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Geometry {
    Point(Option<Position>),
    LineString(Vec<Position>),
    Polygon(Vec<Vec<Position>>),
    MultiPoint(Vec<Position>),
    MultiLineString(Vec<Vec<Position>>),
    MultiPolygon(Vec<Vec<Vec<Position>>>),
    GeometryCollection(Vec<Geometry>),
    CircularString(Vec<Position>),
    /// Line strings and circular strings joined end to end.
    CompoundCurve(Vec<Geometry>),
    /// Rings that are line strings, circular strings or compound curves.
    CurvePolygon(Vec<Geometry>),
    MultiCurve(Vec<Geometry>),
    MultiSurface(Vec<Geometry>),
    /// Polygons sharing edges.
    PolyhedralSurface(Vec<Vec<Vec<Position>>>),
    /// Triangles, each one ring of four positions.
    Tin(Vec<Vec<Vec<Position>>>),
    Triangle(Vec<Vec<Position>>),
}

impl Geometry {
    /// The kind.
    pub const fn kind(&self) -> GeometryKind {
        match self {
            Self::Point(_) => GeometryKind::Point,
            Self::LineString(_) => GeometryKind::LineString,
            Self::Polygon(_) => GeometryKind::Polygon,
            Self::MultiPoint(_) => GeometryKind::MultiPoint,
            Self::MultiLineString(_) => GeometryKind::MultiLineString,
            Self::MultiPolygon(_) => GeometryKind::MultiPolygon,
            Self::GeometryCollection(_) => GeometryKind::GeometryCollection,
            Self::CircularString(_) => GeometryKind::CircularString,
            Self::CompoundCurve(_) => GeometryKind::CompoundCurve,
            Self::CurvePolygon(_) => GeometryKind::CurvePolygon,
            Self::MultiCurve(_) => GeometryKind::MultiCurve,
            Self::MultiSurface(_) => GeometryKind::MultiSurface,
            Self::PolyhedralSurface(_) => GeometryKind::PolyhedralSurface,
            Self::Tin(_) => GeometryKind::Tin,
            Self::Triangle(_) => GeometryKind::Triangle,
        }
    }

    /// Every position, in the order the geometry lists them.
    pub fn positions(&self) -> Vec<&Position> {
        let mut out = Vec::new();
        self.collect_positions(&mut out);
        out
    }

    fn collect_positions<'a>(&'a self, out: &mut Vec<&'a Position>) {
        match self {
            Self::Point(point) => out.extend(point.iter()),
            Self::LineString(line) | Self::CircularString(line) | Self::MultiPoint(line) => {
                out.extend(line)
            }
            Self::Polygon(rings) | Self::MultiLineString(rings) | Self::Triangle(rings) => {
                out.extend(rings.iter().flatten())
            }
            Self::MultiPolygon(polygons)
            | Self::PolyhedralSurface(polygons)
            | Self::Tin(polygons) => out.extend(polygons.iter().flatten().flatten()),
            Self::GeometryCollection(parts)
            | Self::CompoundCurve(parts)
            | Self::CurvePolygon(parts)
            | Self::MultiCurve(parts)
            | Self::MultiSurface(parts) => {
                for part in parts {
                    part.collect_positions(out);
                }
            }
        }
    }

    /// Whether the geometry has no positions.
    pub fn is_empty(&self) -> bool {
        self.positions().is_empty()
    }

    /// The dimension of the first position, which every other must share; `None`
    /// for an empty geometry, whose dimension only its encoding can say.
    pub fn dimension(&self) -> Option<CoordinateDimension> {
        self.positions()
            .first()
            .map(|position| position.dimension())
    }

    /// The smallest box around the positions, when there are any and they share a
    /// dimension.
    pub fn envelope(&self) -> Option<Envelope> {
        Envelope::of_positions(self.positions())
    }

    /// The structural rules the geometry breaks, in the order a walk finds them.
    ///
    /// Orientation is not checked here, because the rule belongs to the format:
    /// RFC 7946 and a shapefile ask for opposite windings.
    pub fn issues(&self) -> Vec<GeometryIssue> {
        let mut issues = Vec::new();
        if let Some(expected) = self.dimension() {
            self.check_dimensions(expected, &mut Vec::new(), &mut issues);
        }
        self.check_parts(&mut Vec::new(), &mut issues);
        issues
    }

    fn check_dimensions(
        &self,
        expected: CoordinateDimension,
        path: &mut Vec<usize>,
        issues: &mut Vec<GeometryIssue>,
    ) {
        let mut check = |path: &[usize], position: &Position| {
            if position.dimension() != expected {
                issues.push(GeometryIssue::MixedDimensions {
                    path: path.to_vec(),
                    expected,
                    found: position.dimension(),
                });
            }
        };
        match self {
            Self::Point(point) => point.iter().for_each(|p| check(path, p)),
            Self::LineString(line) | Self::CircularString(line) | Self::MultiPoint(line) => {
                for (index, position) in line.iter().enumerate() {
                    path.push(index);
                    check(path, position);
                    path.pop();
                }
            }
            Self::Polygon(rings) | Self::MultiLineString(rings) | Self::Triangle(rings) => {
                for (r, ring) in rings.iter().enumerate() {
                    for (index, position) in ring.iter().enumerate() {
                        check(&[path.as_slice(), &[r, index]].concat(), position);
                    }
                }
            }
            Self::MultiPolygon(polygons)
            | Self::PolyhedralSurface(polygons)
            | Self::Tin(polygons) => {
                for (p, polygon) in polygons.iter().enumerate() {
                    for (r, ring) in polygon.iter().enumerate() {
                        for (index, position) in ring.iter().enumerate() {
                            check(&[path.as_slice(), &[p, r, index]].concat(), position);
                        }
                    }
                }
            }
            Self::GeometryCollection(parts)
            | Self::CompoundCurve(parts)
            | Self::CurvePolygon(parts)
            | Self::MultiCurve(parts)
            | Self::MultiSurface(parts) => {
                for (index, part) in parts.iter().enumerate() {
                    path.push(index);
                    part.check_dimensions(expected, path, issues);
                    path.pop();
                }
            }
        }
    }

    fn check_parts(&self, path: &mut Vec<usize>, issues: &mut Vec<GeometryIssue>) {
        let at = |path: &[usize], tail: &[usize]| [path, tail].concat();
        match self {
            Self::Point(_) | Self::MultiPoint(_) => {}
            Self::LineString(line) => check_line(path, line, issues),
            Self::CircularString(arcs) => check_arcs(path, arcs, issues),
            Self::MultiLineString(lines) => {
                for (index, line) in lines.iter().enumerate() {
                    check_line(&at(path, &[index]), line, issues);
                }
            }
            Self::Polygon(rings) => {
                for (index, ring) in rings.iter().enumerate() {
                    check_ring(&at(path, &[index]), ring, issues);
                }
            }
            Self::Triangle(rings) => check_triangle(path, rings, issues),
            Self::MultiPolygon(polygons) | Self::PolyhedralSurface(polygons) => {
                for (p, polygon) in polygons.iter().enumerate() {
                    for (r, ring) in polygon.iter().enumerate() {
                        check_ring(&at(path, &[p, r]), ring, issues);
                    }
                }
            }
            Self::Tin(triangles) => {
                for (index, triangle) in triangles.iter().enumerate() {
                    check_triangle(&at(path, &[index]), triangle, issues);
                }
            }
            Self::CurvePolygon(rings) => {
                for (index, ring) in rings.iter().enumerate() {
                    path.push(index);
                    self.check_part_kind(ring, path, issues);
                    ring.check_parts(path, issues);
                    match ring {
                        // A linear boundary is a ring, which needs four positions;
                        // fewer than two were already reported as a short line.
                        Self::LineString(line)
                            if line.is_empty() || (2..4).contains(&line.len()) =>
                        {
                            issues.push(GeometryIssue::TooFewPositions {
                                path: path.clone(),
                                kind: GeometryKind::Polygon,
                                found: line.len(),
                                needed: 4,
                            });
                        }
                        // A curved boundary that is present but empty bounds nothing.
                        Self::CircularString(arcs) if arcs.is_empty() => {
                            issues.push(GeometryIssue::TooFewPositions {
                                path: path.clone(),
                                kind: GeometryKind::CircularString,
                                found: 0,
                                needed: 3,
                            });
                        }
                        Self::CompoundCurve(segments) if segments.is_empty() => {
                            issues.push(GeometryIssue::TooFewPositions {
                                path: path.clone(),
                                kind: GeometryKind::CompoundCurve,
                                found: 0,
                                needed: 3,
                            });
                        }
                        _ => {}
                    }
                    // A curve ring closes as a whole: its first and last positions meet.
                    let positions = ring.positions();
                    if let (Some(first), Some(last)) = (positions.first(), positions.last())
                        && !first.same_place(last)
                    {
                        issues.push(GeometryIssue::RingNotClosed { path: path.clone() });
                    }
                    path.pop();
                }
            }
            Self::CompoundCurve(segments) => {
                let mut end: Option<Position> = None;
                for (index, segment) in segments.iter().enumerate() {
                    path.push(index);
                    self.check_part_kind(segment, path, issues);
                    segment.check_parts(path, issues);
                    let positions = segment.positions();
                    if let (Some(previous), Some(first)) = (end, positions.first())
                        && !previous.same_place(first)
                    {
                        issues.push(GeometryIssue::SegmentsNotJoined { path: path.clone() });
                    }
                    if let Some(last) = positions.last() {
                        end = Some(**last);
                    }
                    path.pop();
                }
            }
            Self::GeometryCollection(parts)
            | Self::MultiCurve(parts)
            | Self::MultiSurface(parts) => {
                for (index, part) in parts.iter().enumerate() {
                    path.push(index);
                    self.check_part_kind(part, path, issues);
                    part.check_parts(path, issues);
                    path.pop();
                }
            }
        }
    }

    /// Whether a part's kind is one this geometry may hold, by the model's rules:
    /// a compound curve joins line strings and circular strings, a curve polygon's
    /// rings and a multicurve's curves add compound curves, and a multisurface
    /// holds polygons and curve polygons. A collection holds anything.
    fn check_part_kind(&self, part: &Geometry, path: &[usize], issues: &mut Vec<GeometryIssue>) {
        use GeometryKind as K;
        let found = part.kind();
        let allowed = match self.kind() {
            K::CompoundCurve => matches!(found, K::LineString | K::CircularString),
            K::CurvePolygon | K::MultiCurve => {
                matches!(found, K::LineString | K::CircularString | K::CompoundCurve)
            }
            K::MultiSurface => matches!(found, K::Polygon | K::CurvePolygon),
            _ => true,
        };
        if !allowed {
            issues.push(GeometryIssue::WrongPartKind {
                path: path.to_vec(),
                parent: self.kind(),
                found,
            });
        }
    }
}

fn check_line(path: &[usize], line: &[Position], issues: &mut Vec<GeometryIssue>) {
    // An empty line string is a legal empty geometry; one position is not a line.
    if line.len() == 1 {
        issues.push(GeometryIssue::TooFewPositions {
            path: path.to_vec(),
            kind: GeometryKind::LineString,
            found: 1,
            needed: 2,
        });
    }
}

fn check_arcs(path: &[usize], arcs: &[Position], issues: &mut Vec<GeometryIssue>) {
    match arcs.len() {
        0 => {}
        found @ (1 | 2) => issues.push(GeometryIssue::TooFewPositions {
            path: path.to_vec(),
            kind: GeometryKind::CircularString,
            found,
            needed: 3,
        }),
        found if found % 2 == 0 => issues.push(GeometryIssue::BrokenArcs {
            path: path.to_vec(),
            found,
        }),
        _ => {}
    }
}

fn check_ring(path: &[usize], ring: &[Position], issues: &mut Vec<GeometryIssue>) {
    // An empty polygon has no rings; a ring that is present but empty is short.
    if ring.len() < 4 {
        issues.push(GeometryIssue::TooFewPositions {
            path: path.to_vec(),
            kind: GeometryKind::Polygon,
            found: ring.len(),
            needed: 4,
        });
    }
    if let (Some(first), Some(last)) = (ring.first(), ring.last())
        && !first.same_place(last)
    {
        issues.push(GeometryIssue::RingNotClosed {
            path: path.to_vec(),
        });
    }
}

fn check_triangle(path: &[usize], rings: &[Vec<Position>], issues: &mut Vec<GeometryIssue>) {
    if rings.len() > 1 {
        issues.push(GeometryIssue::TriangleWithHoles {
            path: path.to_vec(),
            rings: rings.len(),
        });
    }
    for (index, ring) in rings.iter().enumerate() {
        let ring_path = [path, &[index]].concat();
        if ring.len() != 4 {
            issues.push(GeometryIssue::NotATriangle {
                path: ring_path.clone(),
                found: ring.len(),
            });
        }
        if let (Some(first), Some(last)) = (ring.first(), ring.last())
            && !first.same_place(last)
        {
            issues.push(GeometryIssue::RingNotClosed { path: ring_path });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Geometry;
    use crate::geo::{CoordinateDimension, GeometryIssue, GeometryKind, Position};

    fn ring(points: &[(f64, f64)]) -> Vec<Position> {
        points.iter().map(|&(x, y)| Position::xy(x, y)).collect()
    }

    fn square() -> Vec<Position> {
        ring(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0), (0.0, 0.0)])
    }

    #[test]
    fn a_sound_polygon_has_no_issues_and_a_box() {
        let hole = ring(&[(1.0, 1.0), (1.0, 2.0), (2.0, 2.0), (1.0, 1.0)]);
        let polygon = Geometry::Polygon(vec![square(), hole]);
        assert_eq!(polygon.kind(), GeometryKind::Polygon);
        assert_eq!(polygon.issues(), vec![]);
        assert_eq!(polygon.dimension(), Some(CoordinateDimension::Xy));
        let envelope = polygon.envelope().unwrap();
        assert_eq!(envelope.min, Position::xy(0.0, 0.0));
        assert_eq!(envelope.max, Position::xy(4.0, 4.0));
        assert_eq!(polygon.positions().len(), 9);
    }

    #[test]
    fn an_open_ring_is_reported_where_it_is() {
        let open = ring(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
        let multi = Geometry::MultiPolygon(vec![vec![square()], vec![square(), open]]);
        assert_eq!(
            multi.issues(),
            vec![GeometryIssue::RingNotClosed { path: vec![1, 1] }]
        );
    }

    #[test]
    fn short_parts_are_reported() {
        let line = Geometry::LineString(ring(&[(0.0, 0.0)]));
        assert!(matches!(
            line.issues()[..],
            [GeometryIssue::TooFewPositions {
                needed: 2,
                found: 1,
                ..
            }]
        ));
        let arcs =
            Geometry::CircularString(ring(&[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0), (3.0, 1.0)]));
        assert_eq!(
            arcs.issues(),
            vec![GeometryIssue::BrokenArcs {
                path: vec![],
                found: 4
            }]
        );
        let triangle = Geometry::Triangle(vec![square()]);
        assert_eq!(
            triangle.issues(),
            vec![GeometryIssue::NotATriangle {
                path: vec![0],
                found: 5
            }]
        );
    }

    #[test]
    fn a_mixed_dimension_is_reported_at_its_position() {
        let line = Geometry::LineString(vec![Position::xy(0.0, 0.0), Position::xyz(1.0, 1.0, 1.0)]);
        assert_eq!(
            line.issues(),
            vec![GeometryIssue::MixedDimensions {
                path: vec![1],
                expected: CoordinateDimension::Xy,
                found: CoordinateDimension::Xyz,
            }]
        );
    }

    #[test]
    fn a_curve_polygon_closes_across_its_parts() {
        // An arc out and a line back: closed only as a whole.
        let compound = Geometry::CompoundCurve(vec![
            Geometry::CircularString(ring(&[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)])),
            Geometry::LineString(ring(&[(2.0, 0.0), (0.0, 0.0)])),
        ]);
        let polygon = Geometry::CurvePolygon(vec![compound]);
        assert_eq!(polygon.issues(), vec![]);

        let open = Geometry::CurvePolygon(vec![Geometry::CircularString(ring(&[
            (0.0, 0.0),
            (1.0, 1.0),
            (2.0, 0.0),
        ]))]);
        assert_eq!(
            open.issues(),
            vec![GeometryIssue::RingNotClosed { path: vec![0] }]
        );
    }

    #[test]
    fn parts_of_the_wrong_kind_are_reported() {
        let point = Geometry::Point(Some(Position::xy(0.0, 0.0)));
        let compound = Geometry::CompoundCurve(vec![point.clone()]);
        assert_eq!(
            compound.issues(),
            vec![GeometryIssue::WrongPartKind {
                path: vec![0],
                parent: GeometryKind::CompoundCurve,
                found: GeometryKind::Point,
            }]
        );
        let surfaces =
            Geometry::MultiSurface(vec![Geometry::LineString(ring(&[(0.0, 0.0), (1.0, 0.0)]))]);
        assert!(matches!(
            surfaces.issues()[..],
            [GeometryIssue::WrongPartKind {
                found: GeometryKind::LineString,
                ..
            }]
        ));
        let anything = Geometry::GeometryCollection(vec![point]);
        assert_eq!(anything.issues(), vec![]);
    }

    #[test]
    fn a_compound_curve_with_a_gap_is_reported() {
        let broken = Geometry::CompoundCurve(vec![
            Geometry::LineString(ring(&[(0.0, 0.0), (1.0, 0.0)])),
            Geometry::LineString(ring(&[(2.0, 0.0), (3.0, 0.0)])),
        ]);
        assert_eq!(
            broken.issues(),
            vec![GeometryIssue::SegmentsNotJoined { path: vec![1] }]
        );
    }

    #[test]
    fn a_triangle_has_one_ring_of_four() {
        let triangle = ring(&[(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.0, 0.0)]);
        assert_eq!(Geometry::Triangle(vec![triangle.clone()]).issues(), vec![]);
        assert_eq!(
            Geometry::Triangle(vec![triangle.clone(), triangle]).issues(),
            vec![GeometryIssue::TriangleWithHoles {
                path: vec![],
                rings: 2
            }]
        );
    }

    #[test]
    fn short_and_empty_rings_are_reported() {
        let empty_ring = Geometry::Polygon(vec![vec![]]);
        assert!(matches!(
            empty_ring.issues()[..],
            [GeometryIssue::TooFewPositions { found: 0, .. }]
        ));
        let pinched =
            Geometry::CurvePolygon(vec![Geometry::LineString(ring(&[(0.0, 0.0), (0.0, 0.0)]))]);
        assert!(matches!(
            pinched.issues()[..],
            [GeometryIssue::TooFewPositions {
                found: 2,
                needed: 4,
                ..
            }]
        ));
        for empty in [
            Geometry::LineString(vec![]),
            Geometry::CircularString(vec![]),
            Geometry::CompoundCurve(vec![]),
        ] {
            let polygon = Geometry::CurvePolygon(vec![empty]);
            assert!(matches!(
                polygon.issues()[..],
                [GeometryIssue::TooFewPositions { found: 0, .. }]
            ));
        }
    }

    #[test]
    fn a_ring_closed_by_a_signed_zero_is_closed() {
        let ring = vec![
            Position::xy(0.0, 0.0),
            Position::xy(1.0, 0.0),
            Position::xy(1.0, 1.0),
            Position::xy(-0.0, 0.0),
        ];
        assert_eq!(Geometry::Polygon(vec![ring]).issues(), vec![]);
    }

    #[test]
    fn empty_geometries_are_legal_and_have_no_dimension() {
        for empty in [
            Geometry::Point(None),
            Geometry::LineString(vec![]),
            Geometry::Polygon(vec![]),
            Geometry::GeometryCollection(vec![]),
        ] {
            assert!(empty.is_empty());
            assert_eq!(empty.dimension(), None);
            assert_eq!(empty.envelope(), None);
            assert_eq!(empty.issues(), vec![]);
        }
    }
}

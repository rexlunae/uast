//! The cursor well-known text is read with.

use crate::wkt_lexeme::Lexeme;
use crate::{Wkt, WktError};
use uast_core::{
    AttributeValue, CoordinateDimension, CrsId, GeoNode, Geometry, GeometryKind, NodeId, NodeType,
    Ordinate, Position, RingOrientation, Span, TokenKind, TreeBuilder,
};

/// How deep geometries may nest — collections in collections — before the reader
/// gives up rather than overflow its stack.
const DEPTH_LIMIT: usize = 64;

type Attributes = Vec<(String, AttributeValue)>;

/// A cursor over the lexemes and the tree being built from them.
pub(crate) struct Reader<'a> {
    source: &'a str,
    lexemes: Vec<Lexeme>,
    at: usize,
    builder: TreeBuilder,
    /// Whether the text used an EWKT form: an `SRID=` prefix or a tag with the
    /// dimension glued on (`POINTM`).
    extended: bool,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            lexemes: Lexeme::split(source),
            at: 0,
            builder: TreeBuilder::new(),
            extended: false,
        }
    }

    pub(crate) fn read(mut self) -> Result<Wkt, WktError> {
        let mut outside = Vec::new();
        self.whitespace(&mut outside)?;

        // EWKT: `SRID=4326;` before the geometry.
        let mut srid = None;
        if self
            .peek()
            .is_some_and(|l| l.kind == TokenKind::Word && self.text(l).eq_ignore_ascii_case("SRID"))
        {
            self.extended = true;
            self.take(&mut outside)?;
            self.whitespace(&mut outside)?;
            self.symbol(&mut outside, "=")?;
            self.whitespace(&mut outside)?;
            let number = self.expect(TokenKind::Number, "an SRID")?;
            srid = Some(
                self.text(number)
                    .parse::<i64>()
                    .map_err(|_| WktError::BadNumber {
                        offset: number.start,
                    })?,
            );
            outside.push(self.token(number)?);
            self.at += 1;
            self.whitespace(&mut outside)?;
            self.symbol(&mut outside, ";")?;
            self.whitespace(&mut outside)?;
        }

        // SRID 0 is PostGIS's "unknown"; a positive one is an EPSG code.
        let crs = srid
            .and_then(|srid| u32::try_from(srid).ok())
            .filter(|&srid| srid > 0)
            .map(CrsId::epsg);
        // One fact, one attribute: the CRS a positive SRID names, or the SRID
        // itself when it names none (0, or a negative one).
        let mut attributes = Vec::new();
        match (&crs, srid) {
            (Some(crs), _) => {
                attributes.push(("crs".to_string(), AttributeValue::Text(crs.to_string())))
            }
            (None, Some(srid)) => {
                attributes.push(("srid".to_string(), AttributeValue::Integer(srid)))
            }
            (None, None) => {}
        }

        let (body, geometry) = self.labeled(0, None, attributes)?;
        let mut after = Vec::new();
        self.whitespace(&mut after)?;
        if let Some(rest) = self.peek() {
            return Err(WktError::TrailingContent { offset: rest.start });
        }

        let language = if self.extended {
            "code:ewkt"
        } else {
            "code:wkt"
        };
        let mut children = outside;
        children.push(body);
        children.extend(after);
        let root = self.builder.push(
            NodeType::ROOT,
            Span::new(0, self.source.len() as u64).unwrap_or(Span::EMPTY),
            vec![(
                "language".to_string(),
                AttributeValue::Text(language.to_string()),
            )],
            &children,
        )?;
        let tree = self.builder.finish(root)?;
        let issues = geometry.issues();
        Ok(Wkt {
            tree,
            geometry,
            crs,
            issues,
        })
    }

    // ----- lexemes -----

    fn text(&self, lexeme: Lexeme) -> &'a str {
        &self.source[lexeme.start..lexeme.end]
    }

    fn peek(&self) -> Option<Lexeme> {
        self.lexemes.get(self.at).copied()
    }

    /// The next lexeme that is not whitespace, without consuming anything.
    fn peek_significant(&self) -> Option<Lexeme> {
        self.lexemes[self.at..]
            .iter()
            .copied()
            .find(|l| l.kind != TokenKind::Whitespace)
    }

    fn token(&mut self, lexeme: Lexeme) -> Result<NodeId, WktError> {
        Ok(self.builder.push_leaf(
            NodeType::TOKEN,
            Span::new(lexeme.start as u64, lexeme.end as u64).unwrap_or(Span::EMPTY),
            vec![(
                "kind".to_string(),
                AttributeValue::Text(lexeme.kind.as_str().to_string()),
            )],
        )?)
    }

    /// Consumes the current lexeme as a token child.
    fn take(&mut self, children: &mut Vec<NodeId>) -> Result<Lexeme, WktError> {
        let lexeme = self.peek().ok_or(WktError::UnexpectedEnd {
            expected: "more text",
        })?;
        children.push(self.token(lexeme)?);
        self.at += 1;
        Ok(lexeme)
    }

    fn whitespace(&mut self, children: &mut Vec<NodeId>) -> Result<(), WktError> {
        if self.peek().is_some_and(|l| l.kind == TokenKind::Whitespace) {
            self.take(children)?;
        }
        Ok(())
    }

    fn expect(&self, kind: TokenKind, expected: &'static str) -> Result<Lexeme, WktError> {
        match self.peek() {
            None => Err(WktError::UnexpectedEnd { expected }),
            Some(lexeme) if lexeme.kind == kind => Ok(lexeme),
            Some(lexeme) => Err(WktError::Unexpected {
                offset: lexeme.start,
                expected,
            }),
        }
    }

    fn symbol(&mut self, children: &mut Vec<NodeId>, symbol: &'static str) -> Result<(), WktError> {
        let lexeme = self.expect(TokenKind::Symbol, symbol)?;
        if self.text(lexeme) != symbol {
            return Err(WktError::Unexpected {
                offset: lexeme.start,
                expected: symbol,
            });
        }
        self.take(children)?;
        Ok(())
    }

    /// Whether the next significant lexeme is this symbol.
    fn next_is(&self, symbol: &str) -> bool {
        self.peek_significant()
            .is_some_and(|l| l.kind == TokenKind::Symbol && self.text(l) == symbol)
    }

    fn next_is_word(&self, word: &str) -> bool {
        self.peek_significant()
            .is_some_and(|l| l.kind == TokenKind::Word && self.text(l).eq_ignore_ascii_case(word))
    }

    /// The span from the first lexeme a node took to the last.
    fn span_from(&self, first: usize) -> Span {
        let start = self.lexemes[first].start as u64;
        let end = self.lexemes[self.at - 1].end as u64;
        Span::new(start, end).unwrap_or(Span::EMPTY)
    }

    /// `( item, item, … )`, the parentheses and commas becoming tokens of the
    /// enclosing node and each item a child the closure builds.
    fn list(
        &mut self,
        children: &mut Vec<NodeId>,
        mut item: impl FnMut(&mut Self) -> Result<NodeId, WktError>,
    ) -> Result<(), WktError> {
        self.symbol(children, "(")?;
        loop {
            self.whitespace(children)?;
            children.push(item(self)?);
            self.whitespace(children)?;
            if self.next_is(",") {
                self.symbol(children, ",")?;
            } else {
                return self.symbol(children, ")");
            }
        }
    }

    // ----- geometry -----

    /// A tagged geometry: `POLYGON Z ((…))`, `POINTM (…)`, `LINESTRING EMPTY`.
    /// `inherited` is the dimension the enclosing geometry declared, which an
    /// untagged member takes as its own.
    fn labeled(
        &mut self,
        depth: usize,
        inherited: Option<CoordinateDimension>,
        attributes: Attributes,
    ) -> Result<(NodeId, Geometry), WktError> {
        if depth > DEPTH_LIMIT {
            return Err(WktError::DepthLimit { depth: DEPTH_LIMIT });
        }
        let first = self.at;
        let mut children = Vec::new();
        let tag = self.expect(TokenKind::Word, "a geometry tag")?;
        let (kind, glued) = tag_of(self.text(tag)).ok_or(WktError::Unexpected {
            offset: tag.start,
            expected: "a geometry tag",
        })?;
        self.take(&mut children)?;
        let mut dimension = inherited;
        // A member may repeat its collection's declaration but not contradict it.
        let declare = |declared: CoordinateDimension, offset: usize| match inherited {
            Some(inherited) if inherited != declared => Err(WktError::DimensionConflict {
                offset,
                declared: inherited,
                found: declared,
            }),
            _ => Ok(Some(declared)),
        };
        if let Some(glued) = glued {
            self.extended = true;
            dimension = declare(glued, tag.start)?;
        }
        // `Z`, `M` or `ZM` after the tag, as ISO writes it.
        if let Some(word) = self.peek_significant()
            && word.kind == TokenKind::Word
            && let Some(declared) = CoordinateDimension::of_wkt_keyword(self.text(word))
        {
            if glued.is_some_and(|glued| glued != declared) {
                return Err(WktError::DimensionConflict {
                    offset: word.start,
                    declared: glued.expect("checked"),
                    found: declared,
                });
            }
            dimension = declare(declared, word.start)?;
            self.whitespace(&mut children)?;
            self.take(&mut children)?;
        }

        let geometry = if self.next_is_word("EMPTY") {
            self.whitespace(&mut children)?;
            self.take(&mut children)?;
            empty(kind)
        } else {
            self.whitespace(&mut children)?;
            self.body(kind, depth, &mut dimension, &mut children)?
        };

        let node = self.builder.push(
            GeoNode::Geometry(kind).node_type(),
            self.span_from(first),
            attributes,
            &children,
        )?;
        Ok((node, geometry))
    }

    /// The parenthesized body of a geometry of `kind`.
    fn body(
        &mut self,
        kind: GeometryKind,
        depth: usize,
        dimension: &mut Option<CoordinateDimension>,
        children: &mut Vec<NodeId>,
    ) -> Result<Geometry, WktError> {
        Ok(match kind {
            GeometryKind::Point => {
                let mut point = None;
                self.list(children, |reader| {
                    if point.is_some() {
                        return Err(WktError::Unexpected {
                            offset: reader.peek().map_or(0, |l| l.start),
                            expected: ")",
                        });
                    }
                    let (node, position) = reader.position(dimension)?;
                    point = Some(position);
                    Ok(node)
                })?;
                Geometry::Point(point)
            }
            GeometryKind::LineString | GeometryKind::CircularString => {
                let positions = self.positions(children, dimension)?;
                if kind == GeometryKind::LineString {
                    Geometry::LineString(positions)
                } else {
                    Geometry::CircularString(positions)
                }
            }
            GeometryKind::Polygon | GeometryKind::Triangle => {
                let mut rings = Vec::new();
                self.list(children, |reader| {
                    let (node, ring) = reader.ring(dimension)?;
                    rings.push(ring);
                    Ok(node)
                })?;
                if kind == GeometryKind::Polygon {
                    Geometry::Polygon(rings)
                } else {
                    Geometry::Triangle(rings)
                }
            }
            GeometryKind::MultiPoint => {
                let mut points = Vec::new();
                self.list(children, |reader| {
                    // Both `MULTIPOINT (1 2, 3 4)` and `MULTIPOINT ((1 2), (3 4))`.
                    if reader.next_is("(") {
                        let first = reader.at;
                        let mut inner = Vec::new();
                        let mut point = None;
                        reader.list(&mut inner, |reader| {
                            if point.is_some() {
                                return Err(WktError::Unexpected {
                                    offset: reader.peek().map_or(0, |l| l.start),
                                    expected: ")",
                                });
                            }
                            let (node, position) = reader.position(dimension)?;
                            point = Some(position);
                            Ok(node)
                        })?;
                        points.push(point.expect("a list has one item"));
                        Ok(reader.builder.push(
                            GeoNode::Geometry(GeometryKind::Point).node_type(),
                            reader.span_from(first),
                            Vec::new(),
                            &inner,
                        )?)
                    } else {
                        let (node, position) = reader.position(dimension)?;
                        points.push(position);
                        Ok(node)
                    }
                })?;
                Geometry::MultiPoint(points)
            }
            GeometryKind::MultiLineString => {
                let mut lines = Vec::new();
                self.list(children, |reader| {
                    let (node, line) = reader
                        .member_line(GeoNode::Geometry(GeometryKind::LineString), dimension)?;
                    lines.push(line);
                    Ok(node)
                })?;
                Geometry::MultiLineString(lines)
            }
            GeometryKind::MultiPolygon | GeometryKind::PolyhedralSurface | GeometryKind::Tin => {
                let member = if kind == GeometryKind::Tin {
                    GeometryKind::Triangle
                } else {
                    GeometryKind::Polygon
                };
                let mut polygons = Vec::new();
                self.list(children, |reader| {
                    let (node, rings) = reader.member_rings(member, dimension)?;
                    polygons.push(rings);
                    Ok(node)
                })?;
                match kind {
                    GeometryKind::MultiPolygon => Geometry::MultiPolygon(polygons),
                    GeometryKind::PolyhedralSurface => Geometry::PolyhedralSurface(polygons),
                    _ => Geometry::Tin(polygons),
                }
            }
            GeometryKind::GeometryCollection => {
                let mut parts = Vec::new();
                let declared = *dimension;
                self.list(children, |reader| {
                    let (node, part) = reader.labeled(depth + 1, declared, Vec::new())?;
                    parts.push(part);
                    Ok(node)
                })?;
                Geometry::GeometryCollection(parts)
            }
            GeometryKind::CompoundCurve | GeometryKind::MultiCurve | GeometryKind::CurvePolygon => {
                let allowed: &[GeometryKind] = match kind {
                    GeometryKind::CompoundCurve => {
                        &[GeometryKind::LineString, GeometryKind::CircularString]
                    }
                    _ => &[
                        GeometryKind::LineString,
                        GeometryKind::CircularString,
                        GeometryKind::CompoundCurve,
                    ],
                };
                // A curve polygon's untagged member is a ring; the others' a line string.
                let untagged = if kind == GeometryKind::CurvePolygon {
                    GeoNode::Ring
                } else {
                    GeoNode::Geometry(GeometryKind::LineString)
                };
                // Only what the collection declared binds a tagged member; what an
                // untagged member's ordinates imply does not.
                let declared = *dimension;
                let mut parts = Vec::new();
                self.list(children, |reader| {
                    if reader.next_is("(") {
                        let (node, line) = reader.member_line(untagged, dimension)?;
                        parts.push(Geometry::LineString(line));
                        Ok(node)
                    } else {
                        let (node, part) = reader.tagged_member(depth, declared, allowed)?;
                        parts.push(part);
                        Ok(node)
                    }
                })?;
                match kind {
                    GeometryKind::CompoundCurve => Geometry::CompoundCurve(parts),
                    GeometryKind::MultiCurve => Geometry::MultiCurve(parts),
                    _ => Geometry::CurvePolygon(parts),
                }
            }
            GeometryKind::MultiSurface => {
                let declared = *dimension;
                let mut parts = Vec::new();
                self.list(children, |reader| {
                    if reader.next_is("(") {
                        let (node, rings) =
                            reader.member_rings(GeometryKind::Polygon, dimension)?;
                        parts.push(Geometry::Polygon(rings));
                        Ok(node)
                    } else {
                        let (node, part) = reader.tagged_member(
                            depth,
                            declared,
                            &[GeometryKind::Polygon, GeometryKind::CurvePolygon],
                        )?;
                        parts.push(part);
                        Ok(node)
                    }
                })?;
                Geometry::MultiSurface(parts)
            }
        })
    }

    /// A tagged member of a curve or surface collection, which must be one of
    /// the kinds `allowed`.
    fn tagged_member(
        &mut self,
        depth: usize,
        dimension: Option<CoordinateDimension>,
        allowed: &[GeometryKind],
    ) -> Result<(NodeId, Geometry), WktError> {
        let offset = self.peek().map_or(0, |l| l.start);
        let (node, part) = self.labeled(depth + 1, dimension, Vec::new())?;
        if !allowed.contains(&part.kind()) {
            return Err(WktError::Unexpected {
                offset,
                expected: "a member this collection allows",
            });
        }
        Ok((node, part))
    }

    /// `(x y, x y, …)` as the enclosing node's own children.
    fn positions(
        &mut self,
        children: &mut Vec<NodeId>,
        dimension: &mut Option<CoordinateDimension>,
    ) -> Result<Vec<Position>, WktError> {
        let mut positions = Vec::new();
        self.list(children, |reader| {
            let (node, position) = reader.position(dimension)?;
            positions.push(position);
            Ok(node)
        })?;
        Ok(positions)
    }

    /// An untagged run of positions as a node of its own: a line string member
    /// of a multi line string, or a ring. `EMPTY` stands for none.
    fn member_line(
        &mut self,
        node: GeoNode,
        dimension: &mut Option<CoordinateDimension>,
    ) -> Result<(NodeId, Vec<Position>), WktError> {
        let first = self.at;
        let mut children = Vec::new();
        let positions = if self.next_is_word("EMPTY") {
            self.take(&mut children)?;
            Vec::new()
        } else {
            self.positions(&mut children, dimension)?
        };
        let mut attributes = Vec::new();
        if node == GeoNode::Ring && !positions.is_empty() {
            // WKT asks no winding of a ring, so the orientation is a fact, not a verdict.
            attributes.push((
                "closed".to_string(),
                AttributeValue::Flag(positions[0].same_place(&positions[positions.len() - 1])),
            ));
            attributes.push((
                "orientation".to_string(),
                AttributeValue::Text(RingOrientation::of(&positions).name().to_string()),
            ));
        }
        let built = self.builder.push(
            node.node_type(),
            self.span_from(first),
            attributes,
            &children,
        )?;
        Ok((built, positions))
    }

    fn ring(
        &mut self,
        dimension: &mut Option<CoordinateDimension>,
    ) -> Result<(NodeId, Vec<Position>), WktError> {
        self.member_line(GeoNode::Ring, dimension)
    }

    /// An untagged polygon or triangle member: `((…), (…))`, or `EMPTY`.
    fn member_rings(
        &mut self,
        kind: GeometryKind,
        dimension: &mut Option<CoordinateDimension>,
    ) -> Result<(NodeId, Vec<Vec<Position>>), WktError> {
        let first = self.at;
        let mut children = Vec::new();
        let mut rings = Vec::new();
        if self.next_is_word("EMPTY") {
            self.take(&mut children)?;
        } else {
            self.list(&mut children, |reader| {
                let (node, ring) = reader.ring(dimension)?;
                rings.push(ring);
                Ok(node)
            })?;
        }
        let node = self.builder.push(
            GeoNode::Geometry(kind).node_type(),
            self.span_from(first),
            Vec::new(),
            &children,
        )?;
        Ok((node, rings))
    }

    /// One position: two to four numbers separated by whitespace. The first
    /// position of a geometry with no dimension keyword decides its dimension.
    fn position(
        &mut self,
        dimension: &mut Option<CoordinateDimension>,
    ) -> Result<(NodeId, Position), WktError> {
        let first = self.at;
        let mut children = Vec::new();
        let mut ordinates = Vec::new();
        loop {
            let number = self.expect(TokenKind::Number, "a number")?;
            let value = self
                .text(number)
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or(WktError::BadNumber {
                    offset: number.start,
                })?;
            ordinates.push(Ordinate::new(value));
            children.push(self.builder.push_leaf(
                NodeType::NUMBER,
                Span::new(number.start as u64, number.end as u64).unwrap_or(Span::EMPTY),
                Vec::new(),
            )?);
            self.at += 1;
            let more = self.peek().is_some_and(|l| l.kind == TokenKind::Whitespace)
                && self
                    .lexemes
                    .get(self.at + 1)
                    .is_some_and(|l| l.kind == TokenKind::Number);
            if !more {
                break;
            }
            self.take(&mut children)?;
        }
        let offset = self.lexemes[first].start;
        let resolved = match *dimension {
            Some(declared) => declared,
            None => {
                let decided = match ordinates.len() {
                    2 => CoordinateDimension::Xy,
                    3 => CoordinateDimension::Xyz,
                    4 => CoordinateDimension::Xyzm,
                    found => {
                        return Err(WktError::DimensionMismatch {
                            offset,
                            expected: 2,
                            found,
                        });
                    }
                };
                *dimension = Some(decided);
                decided
            }
        };
        let position =
            Position::of_ordinates(resolved, &ordinates).ok_or(WktError::DimensionMismatch {
                offset,
                expected: resolved.ordinates(),
                found: ordinates.len(),
            })?;
        let node = self.builder.push(
            GeoNode::Position.node_type(),
            self.span_from(first),
            Vec::new(),
            &children,
        )?;
        Ok((node, position))
    }
}

/// The kind a tag names, and the dimension EWKT glues onto it (`POINTM`,
/// `LINESTRINGZ`), ignoring case.
fn tag_of(tag: &str) -> Option<(GeometryKind, Option<CoordinateDimension>)> {
    if let Some(kind) = GeometryKind::of_wkt_tag(tag) {
        return Some((kind, None));
    }
    let upper = tag.to_ascii_uppercase();
    for suffix in ["ZM", "Z", "M"] {
        if let Some(stem) = upper.strip_suffix(suffix)
            && let Some(kind) = GeometryKind::of_wkt_tag(stem)
        {
            return Some((kind, CoordinateDimension::of_wkt_keyword(suffix)));
        }
    }
    None
}

/// The empty geometry of a kind.
fn empty(kind: GeometryKind) -> Geometry {
    match kind {
        GeometryKind::Point => Geometry::Point(None),
        GeometryKind::LineString => Geometry::LineString(Vec::new()),
        GeometryKind::Polygon => Geometry::Polygon(Vec::new()),
        GeometryKind::MultiPoint => Geometry::MultiPoint(Vec::new()),
        GeometryKind::MultiLineString => Geometry::MultiLineString(Vec::new()),
        GeometryKind::MultiPolygon => Geometry::MultiPolygon(Vec::new()),
        GeometryKind::GeometryCollection => Geometry::GeometryCollection(Vec::new()),
        GeometryKind::CircularString => Geometry::CircularString(Vec::new()),
        GeometryKind::CompoundCurve => Geometry::CompoundCurve(Vec::new()),
        GeometryKind::CurvePolygon => Geometry::CurvePolygon(Vec::new()),
        GeometryKind::MultiCurve => Geometry::MultiCurve(Vec::new()),
        GeometryKind::MultiSurface => Geometry::MultiSurface(Vec::new()),
        GeometryKind::PolyhedralSurface => Geometry::PolyhedralSurface(Vec::new()),
        GeometryKind::Tin => Geometry::Tin(Vec::new()),
        GeometryKind::Triangle => Geometry::Triangle(Vec::new()),
    }
}

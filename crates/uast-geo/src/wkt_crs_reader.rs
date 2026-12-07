//! The reader for CRS well-known text: a tree first, then the facts from it.

use crate::wkt_axis_direction::WktAxisDirection;
use crate::wkt_cs_kind::WktCsKind;
use crate::{WktCrs, WktCrsError, WktCrsVersion};
use uast_core::{
    AttributeValue, AxisOrder, CrsAuthority, CrsId, CrsKind, GeoNode, NodeId, NodeType, Ordinate,
    Span, TokenKind, Tree, TreeBuilder,
};

/// How deep elements may nest before the reader gives up. Real definitions nest
/// five or six deep; a bound CRS with a derived base, a dozen.
const DEPTH_LIMIT: usize = 64;

/// The keywords only WKT 2 uses for a CRS.
const WKT2_CRS: [&str; 16] = [
    "GEOGCRS",
    "GEOGRAPHICCRS",
    "GEODCRS",
    "GEODETICCRS",
    "PROJCRS",
    "PROJECTEDCRS",
    "VERTCRS",
    "VERTICALCRS",
    "COMPOUNDCRS",
    "ENGCRS",
    "ENGINEERINGCRS",
    "BOUNDCRS",
    "PARAMETRICCRS",
    "TIMECRS",
    "DERIVEDPROJCRS",
    "IMAGECRS",
];

/// A cursor over the text and the tree being built from it.
pub(crate) struct Reader<'a> {
    source: &'a str,
    bytes: &'a [u8],
    at: usize,
    builder: TreeBuilder,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            at: 0,
            builder: TreeBuilder::new(),
        }
    }

    pub(crate) fn read(mut self) -> Result<WktCrs, WktCrsError> {
        let mut root_children = Vec::new();
        self.whitespace(&mut root_children)?;
        let top = self.element(0, true)?;
        root_children.push(top);
        self.whitespace(&mut root_children)?;
        if self.at < self.bytes.len() {
            return Err(WktCrsError::TrailingContent { offset: self.at });
        }
        // The version is read from the finished elements, then stated on the
        // root, so a reader of the tree alone knows which WKT it holds.
        let language = (
            "language".to_string(),
            AttributeValue::Text("code:wkt-crs".to_string()),
        );
        let mut probe = self.builder.clone();
        let probe_root = probe.push(
            NodeType::ROOT,
            span(0, self.bytes.len()),
            vec![language.clone()],
            &root_children,
        )?;
        let version = version_of(&probe.finish(probe_root)?, top);
        let root = self.builder.push(
            NodeType::ROOT,
            span(0, self.bytes.len()),
            vec![
                language,
                (
                    "version".to_string(),
                    AttributeValue::Text(version.name().to_string()),
                ),
            ],
            &root_children,
        )?;
        let tree = self.builder.finish(root)?;
        Ok(interpret(tree, top))
    }

    // ----- text -----

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn token(&mut self, start: usize, kind: TokenKind) -> Result<NodeId, WktCrsError> {
        Ok(self.builder.push_leaf(
            NodeType::TOKEN,
            span(start, self.at),
            vec![(
                "kind".to_string(),
                AttributeValue::Text(kind.as_str().to_string()),
            )],
        )?)
    }

    fn whitespace(&mut self, children: &mut Vec<NodeId>) -> Result<(), WktCrsError> {
        let start = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_whitespace()) {
            self.at += 1;
        }
        if self.at > start {
            children.push(self.token(start, TokenKind::Whitespace)?);
        }
        Ok(())
    }

    /// A keyword or an enumeration: letters, digits and underscores.
    fn word(&mut self) -> Option<(usize, &'a str)> {
        let start = self.at;
        if !self
            .peek()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        {
            return None;
        }
        while self
            .peek()
            .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            self.at += 1;
        }
        Some((start, &self.source[start..self.at]))
    }

    fn symbol(&mut self, children: &mut Vec<NodeId>, symbol: u8) -> Result<(), WktCrsError> {
        match self.peek() {
            Some(found) if found == symbol => {
                let start = self.at;
                self.at += 1;
                children.push(self.token(start, TokenKind::Symbol)?);
                Ok(())
            }
            Some(_) => Err(WktCrsError::Unexpected {
                offset: self.at,
                expected: match symbol {
                    b']' => "]",
                    b')' => ")",
                    _ => "a bracket",
                },
            }),
            None => Err(WktCrsError::UnexpectedEnd {
                expected: "a closing bracket",
            }),
        }
    }

    // ----- grammar -----

    /// `KEYWORD[arg, arg, …]`, with round brackets allowed for square, as WKT 1
    /// allows them, so long as each pair matches.
    fn element(&mut self, depth: usize, top: bool) -> Result<NodeId, WktCrsError> {
        if depth > DEPTH_LIMIT {
            return Err(WktCrsError::DepthLimit { depth: DEPTH_LIMIT });
        }
        let start = self.at;
        let (_, keyword) = self.word().ok_or(match self.peek() {
            Some(_) => WktCrsError::Unexpected {
                offset: start,
                expected: "a keyword",
            },
            None => WktCrsError::UnexpectedEnd {
                expected: "a keyword",
            },
        })?;
        let mut children = vec![self.token(start, TokenKind::Word)?];
        self.whitespace(&mut children)?;
        let close = match self.peek() {
            Some(b'[') => b']',
            Some(b'(') => b')',
            Some(_) => {
                return Err(WktCrsError::Unexpected {
                    offset: self.at,
                    expected: "[ after a keyword",
                });
            }
            None => {
                return Err(WktCrsError::UnexpectedEnd {
                    expected: "[ after a keyword",
                });
            }
        };
        let open = self.peek().expect("just seen");
        self.symbol(&mut children, open)?;
        loop {
            self.whitespace(&mut children)?;
            children.push(self.argument(depth)?);
            self.whitespace(&mut children)?;
            if self.peek() == Some(b',') {
                self.symbol(&mut children, b',')?;
            } else {
                self.symbol(&mut children, close)?;
                break;
            }
        }
        let node_type = if top {
            GeoNode::Crs.node_type()
        } else {
            NodeType::GROUP
        };
        Ok(self.builder.push(
            node_type,
            span(start, self.at),
            vec![(
                "keyword".to_string(),
                AttributeValue::Text(keyword.to_ascii_uppercase()),
            )],
            &children,
        )?)
    }

    /// A quoted text, a number, a nested element, or a bare enumeration.
    fn argument(&mut self, depth: usize) -> Result<NodeId, WktCrsError> {
        let start = self.at;
        match self.peek() {
            None => Err(WktCrsError::UnexpectedEnd {
                expected: "a value",
            }),
            Some(b'"') => self.quoted(),
            Some(b) if b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.') => self.number(),
            Some(b) if b.is_ascii_alphabetic() || b == b'_' => {
                // A word followed by a bracket is an element; alone, an enumeration.
                let (_, word) = self.word().expect("a letter starts a word");
                let mut after = self.at;
                while self.bytes.get(after).is_some_and(u8::is_ascii_whitespace) {
                    after += 1;
                }
                if matches!(self.bytes.get(after), Some(b'[' | b'(')) {
                    self.at = start;
                    return self.element(depth + 1, false);
                }
                Ok(self.builder.push_leaf(
                    NodeType::STRING,
                    span(start, self.at),
                    vec![
                        ("value".to_string(), AttributeValue::Text(word.to_string())),
                        ("enumeration".to_string(), AttributeValue::Flag(true)),
                    ],
                )?)
            }
            Some(_) => Err(WktCrsError::Unexpected {
                offset: start,
                expected: "a value",
            }),
        }
    }

    /// `"…"`, with `""` for a quote inside.
    fn quoted(&mut self) -> Result<NodeId, WktCrsError> {
        let start = self.at;
        self.at += 1;
        let mut value = String::new();
        loop {
            let rest = &self.source[self.at..];
            let Some(quote) = rest.find('"') else {
                return Err(WktCrsError::UnterminatedString { offset: start });
            };
            value.push_str(&rest[..quote]);
            self.at += quote + 1;
            if self.peek() == Some(b'"') {
                value.push('"');
                self.at += 1;
            } else {
                break;
            }
        }
        Ok(self.builder.push_leaf(
            NodeType::STRING,
            span(start, self.at),
            vec![("value".to_string(), AttributeValue::Text(value))],
        )?)
    }

    /// A number: sign, digits, fraction, exponent.
    fn number(&mut self) -> Result<NodeId, WktCrsError> {
        let start = self.at;
        if matches!(self.peek(), Some(b'-' | b'+')) {
            self.at += 1;
        }
        let digits_from = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit() || b == b'.') {
            self.at += 1;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'-' | b'+')) {
                self.at += 1;
            }
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                self.at += 1;
            }
        }
        let text = &self.source[start..self.at];
        if self.at == digits_from || text.parse::<f64>().is_err() {
            return Err(WktCrsError::Unexpected {
                offset: start,
                expected: "a number",
            });
        }
        Ok(self.builder.push_leaf(
            NodeType::NUMBER,
            span(start, self.at),
            vec![("value".to_string(), AttributeValue::Text(text.to_string()))],
        )?)
    }
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

// ----- interpretation -----

/// An element's keyword, upper-cased, when the node is an element.
fn keyword(tree: &Tree, id: NodeId) -> Option<&str> {
    tree.node(id).attribute("keyword")?.as_text()
}

/// An element's arguments: every child that is not a token.
fn arguments(tree: &Tree, id: NodeId) -> Vec<NodeId> {
    tree.node(id)
        .children
        .iter()
        .copied()
        .filter(|&child| tree.node(child).node_type != NodeType::TOKEN)
        .collect()
}

/// The text of a string, enumeration or number argument.
fn text(tree: &Tree, id: NodeId) -> Option<&str> {
    tree.node(id).attribute("value")?.as_text()
}

fn number(tree: &Tree, id: NodeId) -> Option<Ordinate> {
    (tree.node(id).node_type == NodeType::NUMBER)
        .then(|| text(tree, id)?.parse::<f64>().ok().map(Ordinate::new))
        .flatten()
}

/// The element's direct sub-elements with one of these keywords.
fn children_named<'t>(
    tree: &'t Tree,
    id: NodeId,
    names: &'t [&str],
) -> impl Iterator<Item = NodeId> + 't {
    arguments(tree, id)
        .into_iter()
        .filter(move |&child| keyword(tree, child).is_some_and(|k| names.contains(&k)))
}

/// The first element with one of these keywords, searching depth first.
fn find(tree: &Tree, id: NodeId, names: &[&str]) -> Option<NodeId> {
    for child in arguments(tree, id) {
        if keyword(tree, child).is_some_and(|k| names.contains(&k)) {
            return Some(child);
        }
        if let Some(found) = find(tree, child, names) {
            return Some(found);
        }
    }
    None
}

/// The first text argument of an element: its name.
fn name_of(tree: &Tree, id: NodeId) -> Option<String> {
    arguments(tree, id)
        .first()
        .filter(|&&first| tree.node(first).node_type == NodeType::STRING)
        .and_then(|&first| text(tree, first))
        .map(str::to_string)
}

fn any(tree: &Tree, id: NodeId, test: &dyn Fn(&str) -> bool) -> bool {
    keyword(tree, id).is_some_and(test)
        || arguments(tree, id).into_iter().any(|c| any(tree, c, test))
}

/// The name of the system's datum, reference frame or datum ensemble.
fn datum_of(tree: &Tree, top: NodeId) -> Option<String> {
    find(
        tree,
        top,
        &[
            "DATUM",
            "ENSEMBLE",
            "TRF",
            "GEODETICDATUM",
            "VDATUM",
            "VERT_DATUM",
            "VRF",
            "VERTICALDATUM",
        ],
    )
    .and_then(|datum| name_of(tree, datum))
}

/// Which WKT the text is: WKT 2 by its keyword, ESRI's WKT 1 by its `D_`
/// datum without an authority, else WKT 1.
fn version_of(tree: &Tree, top: NodeId) -> WktCrsVersion {
    let top_keyword = keyword(tree, top).unwrap_or_default();
    let has_authority = any(tree, top, &|k| k == "AUTHORITY" || k == "ID");
    if WKT2_CRS.contains(&top_keyword) {
        WktCrsVersion::Wkt2
    } else if !has_authority && datum_of(tree, top).is_some_and(|d| d.starts_with("D_")) {
        WktCrsVersion::Wkt1Esri
    } else {
        WktCrsVersion::Wkt1
    }
}

fn interpret(tree: Tree, top: NodeId) -> WktCrs {
    let top_keyword = keyword(&tree, top).unwrap_or_default().to_string();
    let datum = datum_of(&tree, top);
    let version = version_of(&tree, top);

    let id = children_named(&tree, top, &["AUTHORITY", "ID"])
        .next()
        .and_then(|element| {
            let arguments = arguments(&tree, element);
            let authority = CrsAuthority::of_name(text(&tree, *arguments.first()?)?)?;
            CrsId::new(authority, text(&tree, *arguments.get(1)?)?).ok()
        });

    let cs = children_named(&tree, top, &["CS"]).next().map(|cs| {
        let arguments = arguments(&tree, cs);
        let kind = WktCsKind::from_name(
            arguments
                .first()
                .and_then(|&a| text(&tree, a))
                .unwrap_or_default(),
        );
        let dimension = arguments
            .get(1)
            .and_then(|&a| number(&tree, a))
            .map(|n| n.value());
        (kind, dimension)
    });
    let axes = axes(&tree, top);
    let kind = match top_keyword.as_str() {
        "GEOGCS" => Some(if axes.len() == 3 {
            CrsKind::Geographic3D
        } else {
            CrsKind::Geographic2D
        }),
        "GEOGCRS" | "GEOGRAPHICCRS" | "GEODCRS" | "GEODETICCRS" => match &cs {
            Some((WktCsKind::Cartesian, _)) => Some(CrsKind::Geocentric),
            Some((_, Some(dimension))) if *dimension == 3.0 => Some(CrsKind::Geographic3D),
            _ => Some(CrsKind::Geographic2D),
        },
        "GEOCCS" => Some(CrsKind::Geocentric),
        "PROJCS" | "PROJCRS" | "PROJECTEDCRS" | "DERIVEDPROJCRS" => Some(CrsKind::Projected),
        "VERT_CS" | "VERTCRS" | "VERTICALCRS" => Some(CrsKind::Vertical),
        "COMPD_CS" | "COMPOUNDCRS" => Some(CrsKind::Compound),
        _ => None,
    };

    let stated = order_of(&axes);
    // Axes that are written are stated, even in directions `AxisOrder` cannot
    // name; then the order is unknown rather than WKT 1's default.
    let axis_order_stated = !axes.is_empty();
    // WKT 1's defaults, which ESRI's flavour always relies on.
    let axis_order = if axis_order_stated {
        stated
    } else {
        match (version, kind) {
            (WktCrsVersion::Wkt2, _) => None,
            (_, Some(CrsKind::Geocentric)) => Some(AxisOrder::Geocentric),
            (_, Some(CrsKind::Vertical)) => Some(AxisOrder::Up),
            (_, Some(CrsKind::Geographic2D | CrsKind::Geographic3D | CrsKind::Projected)) => {
                Some(AxisOrder::EastNorth)
            }
            _ => None,
        }
    };

    let ellipsoid = find(&tree, top, &["SPHEROID", "ELLIPSOID"]).and_then(|element| {
        let arguments = arguments(&tree, element);
        Some((
            text(&tree, *arguments.first()?)?.to_string(),
            number(&tree, *arguments.get(1)?)?,
            number(&tree, *arguments.get(2)?)?,
        ))
    });
    let projection =
        find(&tree, top, &["PROJECTION", "METHOD"]).and_then(|element| name_of(&tree, element));

    // The register's facts, where the table knows the code, against the text's.
    let known = id.as_ref().and_then(CrsId::info);
    let kind_ok = known
        .as_ref()
        .zip(kind)
        .map(|(known, kind)| known.kind == kind);
    let axis_order_ok = known
        .as_ref()
        .zip(stated)
        .map(|(known, stated)| known.axis_order == stated);

    WktCrs {
        name: name_of(&tree, top),
        kind_ok,
        axis_order_ok,
        tree,
        version,
        keyword: top_keyword,
        kind,
        id,
        axis_order,
        axis_order_stated,
        datum,
        ellipsoid,
        projection,
    }
}

/// The directions of the outermost system's axes, in order: WKT 2's `ORDER`
/// when it is given, else the order they are written in.
fn axes(tree: &Tree, top: NodeId) -> Vec<WktAxisDirection> {
    let mut axes: Vec<(f64, usize, WktAxisDirection)> = children_named(tree, top, &["AXIS"])
        .enumerate()
        .filter_map(|(index, axis)| {
            let values = arguments(tree, axis);
            let direction = WktAxisDirection::from_name(text(tree, *values.get(1)?)?);
            let order = children_named(tree, axis, &["ORDER"])
                .next()
                .and_then(|order| number(tree, *arguments(tree, order).first()?))
                .map_or(index as f64, |n| n.value());
            Some((order, index, direction))
        })
        .collect();
    axes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    axes.into_iter()
        .map(|(_, _, direction)| direction)
        .collect()
}

/// The order the first axes' directions make.
fn order_of(axes: &[WktAxisDirection]) -> Option<AxisOrder> {
    match axes {
        [] => None,
        [only] if only.is_vertical() => Some(AxisOrder::Up),
        [first, second, ..] if first.is_east_west() && second.is_north_south() => {
            Some(AxisOrder::EastNorth)
        }
        [first, second, ..] if first.is_north_south() && second.is_east_west() => {
            Some(AxisOrder::NorthEast)
        }
        [first, ..] if first.is_geocentric() => Some(AxisOrder::Geocentric),
        _ => None,
    }
}

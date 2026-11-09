//! Reads an SDFormat document's XML tree into the model dialect.

use std::collections::HashMap;

use uast_core::{Decimal, JointKind, ModelNode, NodeId, ShapeKind};
use uast_xml::XmlParser;

use crate::robot_support::{check_tree, decimals, fixed, negative, quantity, scoped};
use crate::sdf_name_kind::SdfNameKind;
use crate::xml_model::{Attributes, XmlModel, flag, text};
use crate::{
    BodyShape, InertiaTensor, ModelIssue, RigidBody, RigidJoint, RobotDocument, RobotError,
    RobotFormat, ShapeRole,
};

/// Frame names every scope can use.
const BUILT_IN: [&str; 2] = ["world", "__model__"];

struct Reader<'a> {
    model: XmlModel<'a>,
    /// Every link, joint, frame and model, by its full `::` path.
    names: HashMap<String, SdfNameKind>,
    /// The models each scope includes from other files, by name; `None`
    /// for one whose name only its file knows.
    included: HashMap<String, Vec<Option<String>>>,
    first_model: Option<String>,
    bodies: Vec<RigidBody>,
    joints: Vec<RigidJoint>,
    issues: Vec<ModelIssue>,
}

pub(crate) fn read(source: &str) -> Result<RobotDocument, RobotError> {
    let xml = XmlParser::read(source)?;
    let root = xml.root_element();
    let offset = xml.tree().node(root).span.start;
    if xml.local_name(root) != Some("sdf") {
        return Err(RobotError::WrongRoot {
            offset,
            format: RobotFormat::Sdformat,
        });
    }
    let namespace = xml.namespace(root).map(str::to_string);
    let mut reader = Reader {
        model: XmlModel::new(xml, namespace.as_deref()),
        names: HashMap::new(),
        included: HashMap::new(),
        first_model: None,
        bodies: Vec::new(),
        joints: Vec::new(),
        issues: Vec::new(),
    };
    let version = reader.model.value(root, "version");
    for child in reader.model.native_children(root) {
        match reader.model.local(child) {
            "world" => {
                reader.declare("", child);
                reader.read_scope("", child);
            }
            "model" => {
                reader.declare("", child);
                reader.read_model("", child);
            }
            _ => {}
        }
    }
    check_tree(&reader.bodies, &reader.joints, false, &mut reader.issues);
    reader.issues.sort_by_key(ModelIssue::offset);
    let language = match &version {
        Some(version) => format!("code:sdformat@{version}"),
        None => "code:sdformat".to_string(),
    };
    let tree = reader.model.build(&language)?;
    Ok(RobotDocument {
        tree,
        format: RobotFormat::Sdformat,
        version,
        name: reader.first_model,
        bodies: reader.bodies,
        joints: reader.joints,
        issues: reader.issues,
    })
}

impl Reader<'_> {
    fn value(&self, element: NodeId, name: &str) -> Option<String> {
        self.model.value(element, name)
    }

    /// An element's text, trimmed.
    fn content(&self, element: NodeId) -> String {
        self.model.xml.text(element).trim().to_string()
    }

    fn invalid_element(&mut self, element: NodeId) {
        self.issues.push(ModelIssue::InvalidValue {
            offset: self.model.offset(element),
        });
    }

    /// The text of the child `local` as one number, when it is there.
    fn number(&mut self, element: NodeId, local: &str) -> Option<Decimal> {
        let child = self.model.element(element, local)?;
        let parsed = self.content(child).parse().ok();
        if parsed.is_none() {
            self.invalid_element(child);
        }
        parsed
    }

    /// Records the names a model (or world, or the document's top-level
    /// model) declares, under `scope`. `container` is the model itself
    /// when it is a top-level model, so that its own name is declared.
    fn declare(&mut self, scope: &str, container: NodeId) {
        let is_model = self.model.local(container) == "model";
        if is_model && scope.is_empty() {
            // The top-level model: its name, then its contents inside it.
            let name = self.value(container, "name").unwrap_or_default();
            self.insert(scope, container, &name, SdfNameKind::Model);
            self.declare_contents(&name, container);
        } else {
            self.declare_contents(scope, container);
        }
    }

    fn declare_contents(&mut self, scope: &str, container: NodeId) {
        for child in self.model.native_children(container) {
            let kind = match self.model.local(child) {
                "link" => SdfNameKind::Link,
                "joint" => SdfNameKind::Joint,
                "frame" => SdfNameKind::Frame,
                "model" => SdfNameKind::Model,
                "include" => {
                    let name = self
                        .model
                        .element(child, "name")
                        .map(|name| self.content(name));
                    if let Some(name) = &name {
                        self.insert(scope, child, name, SdfNameKind::Model);
                    }
                    self.included
                        .entry(scope.to_string())
                        .or_default()
                        .push(name);
                    continue;
                }
                _ => continue,
            };
            let Some(name) = self.value(child, "name") else {
                self.issues.push(ModelIssue::InvalidValue {
                    offset: self.model.at(child, "name"),
                });
                continue;
            };
            self.insert(scope, child, &name, kind);
            if kind == SdfNameKind::Model {
                self.declare_contents(&scoped(Some(scope), &name), child);
            }
        }
    }

    fn insert(&mut self, scope: &str, element: NodeId, name: &str, kind: SdfNameKind) {
        if self.names.insert(scoped(Some(scope), name), kind).is_some() {
            self.issues.push(ModelIssue::DuplicateId {
                offset: self.model.offset(element),
                id: name.to_string(),
            });
        }
    }

    /// Whether `name`, seen from `scope`, names something that `accept`
    /// takes. A `::` path into a model included from another file names
    /// something this document cannot see, and is taken as known.
    fn resolves(&self, scope: &str, name: &str, accept: impl Fn(SdfNameKind) -> bool) -> bool {
        if let Some(&kind) = self.names.get(&scoped(Some(scope), name)) {
            return accept(kind);
        }
        let Some((first, _)) = name.split_once("::") else {
            return false;
        };
        self.included.get(scope).is_some_and(|models| {
            models
                .iter()
                .any(|model| model.as_deref().is_none_or(|model| model == first))
        })
    }

    /// Checks a reference and reports it when it names nothing.
    fn reference(&mut self, scope: &str, at: u64, name: &str) -> bool {
        if name.is_empty() || BUILT_IN.contains(&name) || self.resolves(scope, name, |_| true) {
            return true;
        }
        self.issues.push(ModelIssue::DanglingReference {
            offset: at,
            reference: name.to_string(),
        });
        false
    }

    /// A `pose` child: six numbers, or seven as a quaternion, placed
    /// relative to a frame in scope.
    fn pose(&mut self, scope: &str, element: NodeId) {
        let Some(pose) = self.model.element(element, "pose") else {
            return;
        };
        let count = match self.value(pose, "rotation_format").as_deref() {
            Some("quat_xyzw") => 7,
            _ => 6,
        };
        let content = self.content(pose);
        let numbers = decimals(&content);
        // An empty pose is the identity.
        if !content.is_empty() && numbers.is_none_or(|numbers| numbers.len() != count) {
            self.invalid_element(pose);
        }
        if let Some(frame) = self.value(pose, "relative_to") {
            let at = self.model.at(pose, "relative_to");
            self.reference(scope, at, &frame);
        }
        self.model.mark(pose, ModelNode::Frame, Vec::new());
    }

    fn read_model(&mut self, parent: &str, model: NodeId) {
        let name = self.value(model, "name").unwrap_or_default();
        if self.first_model.is_none() {
            self.first_model = Some(name.clone());
        }
        let scope = scoped(Some(parent), &name);
        self.model
            .mark(model, ModelNode::Model, vec![text("name", name.clone())]);
        if let Some(link) = self.value(model, "canonical_link")
            && !self.resolves(&scope, &link, |kind| kind == SdfNameKind::Link)
        {
            self.issues.push(ModelIssue::DanglingReference {
                offset: self.model.at(model, "canonical_link"),
                reference: link,
            });
        }
        if let Some(frame) = self.value(model, "placement_frame") {
            let at = self.model.at(model, "placement_frame");
            self.reference(&scope, at, &frame);
        }
        self.pose(parent, model);
        self.read_scope(&scope, model);
    }

    /// Reads what a world or model holds.
    fn read_scope(&mut self, scope: &str, container: NodeId) {
        for child in self.model.native_children(container) {
            match self.model.local(child) {
                "link" => self.read_link(scope, child),
                "joint" => self.read_joint(scope, child),
                "frame" => self.read_frame(scope, child),
                "model" => self.read_model(scope, child),
                _ => {}
            }
        }
    }

    fn read_frame(&mut self, scope: &str, frame: NodeId) {
        let mut attributes = Vec::new();
        if let Some(name) = self.value(frame, "name") {
            attributes.push(text("name", name));
        }
        if let Some(target) = self.value(frame, "attached_to") {
            let at = self.model.at(frame, "attached_to");
            self.reference(scope, at, &target);
        }
        self.pose(scope, frame);
        self.model.mark(frame, ModelNode::Frame, attributes);
    }

    fn read_link(&mut self, scope: &str, link: NodeId) {
        let name = self.value(link, "name");
        let mut attributes = Vec::new();
        if let Some(name) = &name {
            attributes.push(text("name", name.clone()));
        }
        self.model.mark(link, ModelNode::Body, attributes);
        self.pose(scope, link);

        let (mut mass, mut inertia) = (None, None);
        if let Some(inertial) = self.model.element(link, "inertial") {
            self.pose(scope, inertial);
            let mut attributes = Vec::new();
            if let Some(value) = self.number(inertial, "mass") {
                if negative(value) {
                    let element = self.model.element(inertial, "mass").expect("read above");
                    self.invalid_element(element);
                }
                attributes.push(text("mass", value.to_string()));
                mass = Some(quantity(value, "kg"));
            }
            if let Some(element) = self.model.element(inertial, "inertia") {
                // SDFormat's defaults: a unit diagonal.
                let one = Decimal::from_integer(1);
                let zero = Decimal::from_integer(0);
                let moment = |reader: &mut Self, key: &str, default| {
                    reader.number(element, key).unwrap_or(default)
                };
                let tensor = InertiaTensor {
                    ixx: moment(self, "ixx", one),
                    ixy: moment(self, "ixy", zero),
                    ixz: moment(self, "ixz", zero),
                    iyy: moment(self, "iyy", one),
                    iyz: moment(self, "iyz", zero),
                    izz: moment(self, "izz", one),
                };
                if !tensor.is_plausible() {
                    self.invalid_element(element);
                }
                inertia = Some(tensor);
            }
            self.model.mark(inertial, ModelNode::Inertia, attributes);
        }

        let mut shapes = Vec::new();
        for element in self.model.native_children(link) {
            let role = match self.model.local(element) {
                "visual" => ShapeRole::Visual,
                "collision" => ShapeRole::Collision,
                _ => continue,
            };
            self.pose(scope, element);
            if let Some(geometry) = self.model.element(element, "geometry") {
                shapes.extend(self.geometry(geometry, role));
            }
        }
        self.bodies.push(RigidBody {
            offset: self.model.offset(link),
            name,
            scope: Some(scope.to_string()),
            mass,
            inertia,
            shapes,
        });
    }

    fn geometry(&mut self, geometry: NodeId, role: ShapeRole) -> Option<BodyShape> {
        let shape = self.model.native_children(geometry).into_iter().next()?;
        let kind = match self.model.local(shape) {
            "box" => Some(ShapeKind::Box),
            "capsule" => Some(ShapeKind::Capsule),
            "cone" => Some(ShapeKind::Cone),
            "cylinder" => Some(ShapeKind::Cylinder),
            "ellipsoid" => Some(ShapeKind::Ellipsoid),
            "heightmap" => Some(ShapeKind::Heightfield),
            "image" => Some(ShapeKind::Image),
            "mesh" => Some(ShapeKind::Mesh),
            "plane" => Some(ShapeKind::Plane),
            "polyline" => Some(ShapeKind::Polyline),
            "sphere" => Some(ShapeKind::Sphere),
            "empty" => Some(ShapeKind::Empty),
            _ => None,
        };
        if kind.is_none() {
            self.invalid_element(shape);
        }
        // The sizes a shape states are numbers.
        for part in self.model.native_children(shape) {
            let expected = match self.model.local(part) {
                "radius" | "length" | "height" => 1,
                "scale" if kind == Some(ShapeKind::Image) => 1,
                "size" if kind == Some(ShapeKind::Plane) => 2,
                "size" | "normal" | "scale" | "radii" => 3,
                _ => continue,
            };
            let content = self.content(part);
            if decimals(&content).is_none_or(|numbers| numbers.len() != expected) {
                self.invalid_element(part);
            }
        }
        let mut attributes = vec![text("role", role.name())];
        if let Some(kind) = kind {
            attributes.insert(0, text("kind", kind.name()));
        }
        self.model.mark(geometry, ModelNode::Geometry, attributes);
        Some(BodyShape {
            offset: self.model.offset(geometry),
            kind,
            role,
        })
    }

    fn read_joint(&mut self, scope: &str, joint: NodeId) {
        let name = self.value(joint, "name");
        let kind = match self.value(joint, "type") {
            Some(kind) => {
                let parsed = JointKind::from_name(&kind)
                    .filter(|kind| !matches!(kind, JointKind::Planar | JointKind::Floating));
                if parsed.is_none() {
                    self.issues.push(ModelIssue::InvalidValue {
                        offset: self.model.at(joint, "type"),
                    });
                }
                parsed
            }
            None => {
                self.issues.push(ModelIssue::InvalidValue {
                    offset: self.model.at(joint, "type"),
                });
                None
            }
        };
        let mut ok = true;
        let mut ends = [None, None];
        for (index, local) in ["parent", "child"].into_iter().enumerate() {
            let Some(element) = self.model.element(joint, local) else {
                ok = false;
                self.invalid_element(joint);
                continue;
            };
            let end = self.content(element);
            // An end is a link, a frame or a model, including the built-in
            // `__model__` frame; the world can only be the parent.
            if end.is_empty() || (local == "child" && end == "world") {
                ok = false;
                self.invalid_element(element);
            } else if !(local == "parent" && end == "world")
                && end != "__model__"
                && !self.resolves(scope, &end, |kind| kind != SdfNameKind::Joint)
            {
                ok = false;
                self.issues.push(ModelIssue::DanglingReference {
                    offset: self.model.offset(element),
                    reference: end.clone(),
                });
            }
            ends[index] = Some(end);
        }
        self.pose(scope, joint);

        let (mut axis, mut lower, mut upper) = (None, None, None);
        if let Some(element) = self.model.element(joint, "axis") {
            if let Some(xyz) = self.model.element(element, "xyz") {
                axis = fixed::<3>(&self.content(xyz));
                if axis.is_none() {
                    self.invalid_element(xyz);
                }
                if let Some(frame) = self.value(xyz, "expressed_in") {
                    let at = self.model.at(xyz, "expressed_in");
                    self.reference(scope, at, &frame);
                }
            }
            if let Some(limit) = self.model.element(element, "limit") {
                let unit = if kind == Some(JointKind::Prismatic) {
                    "m"
                } else {
                    "rad"
                };
                let low = self.number(limit, "lower");
                let high = self.number(limit, "upper");
                if let (Some(low), Some(high)) = (low, high)
                    && low.cmp_value(&high).is_gt()
                {
                    self.invalid_element(limit);
                }
                lower = low.map(|value| quantity(value, unit));
                upper = high.map(|value| quantity(value, unit));
            }
        }

        let mut attributes: Attributes = Vec::new();
        if let Some(name) = &name {
            attributes.push(text("name", name.clone()));
        }
        if let Some(kind) = kind {
            attributes.push(text("kind", kind.name()));
        }
        let [parent, child] = ends;
        for (key, end) in [("parent", &parent), ("child", &child)] {
            if let Some(end) = end {
                attributes.push(text(key, end.clone()));
            }
        }
        attributes.push(flag("reference_ok", ok));
        self.model.mark(joint, ModelNode::Joint, attributes);
        self.joints.push(RigidJoint {
            offset: self.model.offset(joint),
            name,
            scope: Some(scope.to_string()),
            kind,
            parent,
            child,
            axis,
            lower,
            upper,
        });
    }
}

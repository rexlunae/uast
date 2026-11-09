//! Reads an MJCF document's XML tree into the model dialect.

use std::collections::HashSet;

use uast_core::{Decimal, JointKind, ModelNode, NodeId, ShapeKind};
use uast_xml::XmlParser;

use crate::mjcf_angle::MjcfAngle;
use crate::mjcf_defaults::{MAIN, MjcfDefaults};
use crate::mjcf_namespace::MjcfNamespace;
use crate::robot_support::{decimals, fixed, negative, quantity};
use crate::xml_model::{Attributes, XmlModel, flag, text};
use crate::{
    BodyShape, InertiaTensor, ModelIssue, RigidBody, RigidJoint, RobotDocument, RobotError,
    RobotFormat, ShapeRole,
};

/// The sections whose elements refer to bodies, joints and the rest by
/// name.
const REFERRING: [&str; 5] = ["actuator", "sensor", "equality", "contact", "tendon"];

/// Elements that bring in content from elsewhere, so that names this
/// document refers to may be defined where it cannot see.
const COMPOSING: [&str; 3] = ["include", "replicate", "attach"];

/// Where in the body tree an element is read.
#[derive(Clone)]
struct Place {
    /// The body the element belongs to, by index in the table; `None` in
    /// the world body.
    body: Option<usize>,
    /// The body's name, `world` for the world body.
    name: Option<String>,
    /// The name of the body's parent.
    parent: Option<String>,
    /// The class elements take when they name none.
    class: String,
}

struct Reader<'a> {
    model: XmlModel<'a>,
    defaults: MjcfDefaults,
    angle: MjcfAngle,
    autolimits: bool,
    names: HashSet<(MjcfNamespace, String)>,
    /// References to check once every name is known.
    references: Vec<(MjcfNamespace, String, u64)>,
    bodies: Vec<RigidBody>,
    joints: Vec<RigidJoint>,
    issues: Vec<ModelIssue>,
}

pub(crate) fn read(source: &str) -> Result<RobotDocument, RobotError> {
    let xml = XmlParser::read(source)?;
    let root = xml.root_element();
    let offset = xml.tree().node(root).span.start;
    if xml.local_name(root) != Some("mujoco") {
        return Err(RobotError::WrongRoot {
            offset,
            format: RobotFormat::Mjcf,
        });
    }
    let namespace = xml.namespace(root).map(str::to_string);
    let mut reader = Reader {
        model: XmlModel::new(xml, namespace.as_deref()),
        defaults: MjcfDefaults::default(),
        angle: MjcfAngle::Degree,
        autolimits: true,
        names: HashSet::new(),
        references: Vec::new(),
        bodies: Vec::new(),
        joints: Vec::new(),
        issues: Vec::new(),
    };
    let name = reader.model.value(root, "model");
    let mut attributes = Vec::new();
    if let Some(name) = &name {
        attributes.push(text("name", name.clone()));
    }
    reader.model.mark(root, ModelNode::Model, attributes);
    reader.read_model(root);
    let tree = reader.model.build("code:mjcf")?;
    Ok(RobotDocument {
        tree,
        format: RobotFormat::Mjcf,
        version: None,
        name,
        bodies: reader.bodies,
        joints: reader.joints,
        issues: reader.issues,
    })
}

impl Reader<'_> {
    fn invalid(&mut self, element: NodeId, name: &str) {
        self.issues.push(ModelIssue::InvalidValue {
            offset: self.model.at(element, name),
        });
    }

    /// Declares a name, reporting a second one in the same namespace.
    fn declare(&mut self, namespace: MjcfNamespace, name: &str, element: NodeId) {
        if !self.names.insert((namespace, name.to_string())) {
            self.issues.push(ModelIssue::DuplicateId {
                offset: self.model.offset(element),
                id: name.to_string(),
            });
        }
    }

    /// Notes a reference to check at the end.
    fn refer(&mut self, namespace: MjcfNamespace, element: NodeId, attribute: &str) {
        if let Some(name) = self.model.value(element, attribute) {
            let at = self.model.at(element, attribute);
            self.references.push((namespace, name, at));
        }
    }

    /// The class an element takes: its own, or the one its place gives.
    fn class(&mut self, element: NodeId, place: &Place) -> String {
        match self.model.value(element, "class") {
            Some(class) => {
                if !self.defaults.has(&class) {
                    self.issues.push(ModelIssue::DanglingReference {
                        offset: self.model.at(element, "class"),
                        reference: class.clone(),
                    });
                }
                class
            }
            None => place.class.clone(),
        }
    }

    /// The class a body, frame or replicate gives what it holds, checked.
    fn childclass(&mut self, element: NodeId) -> Option<String> {
        let class = self.model.value(element, "childclass")?;
        if !self.defaults.has(&class) {
            self.issues.push(ModelIssue::DanglingReference {
                offset: self.model.at(element, "childclass"),
                reference: class.clone(),
            });
        }
        Some(class)
    }

    /// An attribute as stated, or as the element's class gives it.
    fn attribute(&self, element: NodeId, class: &str, name: &str) -> Option<String> {
        self.model.value(element, name).or_else(|| {
            let tag = self.model.local(element);
            self.defaults.attribute(&self.model, class, tag, name)
        })
    }

    fn read_model(&mut self, root: NodeId) {
        for compiler in self.model.elements(root, "compiler") {
            if let Some(angle) = self.model.value(compiler, "angle") {
                match MjcfAngle::from_name(&angle) {
                    Some(angle) => self.angle = angle,
                    None => self.invalid(compiler, "angle"),
                }
            }
            if let Some(value) = self.model.value(compiler, "autolimits") {
                self.autolimits = value == "true";
            }
        }
        for top in self.model.elements(root, "default") {
            for element in self.defaults.collect(&self.model, top) {
                self.issues.push(ModelIssue::DuplicateId {
                    offset: self.model.offset(element),
                    id: self.model.value(element, "class").unwrap_or_default(),
                });
            }
        }
        for asset in self.model.elements(root, "asset") {
            self.read_assets(asset);
        }
        self.names
            .insert((MjcfNamespace::Body, "world".to_string()));
        let world = Place {
            body: None,
            name: Some("world".to_string()),
            parent: None,
            class: MAIN.to_string(),
        };
        for worldbody in self.model.elements(root, "worldbody") {
            self.read_contents(worldbody, &world);
        }
        for section in REFERRING {
            for element in self.model.elements(root, section) {
                self.read_referring(element);
            }
        }
        let composed = self
            .model
            .descendants(root)
            .into_iter()
            .any(|element| COMPOSING.contains(&self.model.local(element)));
        if !composed {
            for (namespace, name, offset) in std::mem::take(&mut self.references) {
                if !self.names.contains(&(namespace, name.clone())) {
                    self.issues.push(ModelIssue::DanglingReference {
                        offset,
                        reference: name,
                    });
                }
            }
        }
        self.issues.sort_by_key(ModelIssue::offset);
    }

    fn read_assets(&mut self, asset: NodeId) {
        for element in self.model.native_children(asset) {
            let local = self.model.local(element);
            let Some(namespace) = MjcfNamespace::of_asset(local) else {
                continue;
            };
            // A mesh, height field or skin with no name is named after its
            // file.
            let name = self.model.value(element, "name").or_else(|| {
                let file = self.model.value(element, "file")?;
                let base = file.rsplit(['/', '\\']).next().unwrap_or(&file);
                Some(match base.rsplit_once('.') {
                    Some((stem, _)) => stem.to_string(),
                    None => base.to_string(),
                })
            });
            if let Some(name) = name {
                self.declare(namespace, &name, element);
            }
            if namespace == MjcfNamespace::Material {
                self.refer(MjcfNamespace::Texture, element, "texture");
            }
        }
    }

    /// Reads what a body (or the world body, or a frame) holds.
    fn read_contents(&mut self, container: NodeId, place: &Place) {
        for element in self.model.native_children(container) {
            match self.model.local(element) {
                "body" => self.read_body(element, place),
                // A frame places what it holds; a replicate's content is
                // read once, as the template it repeats.
                "frame" | "replicate" => {
                    let mut inner = place.clone();
                    if let Some(class) = self.childclass(element) {
                        inner.class = class;
                    }
                    if self.model.local(element) == "frame" {
                        self.model.mark(element, ModelNode::Frame, Vec::new());
                    }
                    self.read_contents(element, &inner);
                }
                "geom" => self.read_geom(element, place),
                "site" => {
                    let class = self.class(element, place);
                    let mut attributes = Vec::new();
                    if let Some(name) = self.model.value(element, "name") {
                        self.declare(MjcfNamespace::Site, &name, element);
                        attributes.push(text("name", name));
                    }
                    if let Some(material) = self.attribute(element, &class, "material") {
                        let at = self.model.at(element, "material");
                        self.references
                            .push((MjcfNamespace::Material, material, at));
                    }
                    self.model.mark(element, ModelNode::Frame, attributes);
                }
                "camera" | "light" => {
                    let namespace = if self.model.local(element) == "camera" {
                        MjcfNamespace::Camera
                    } else {
                        MjcfNamespace::Light
                    };
                    if let Some(name) = self.model.value(element, "name") {
                        self.declare(namespace, &name, element);
                    }
                }
                "joint" | "freejoint" => self.read_joint(element, place),
                "inertial" => self.read_inertial(element, place),
                _ => {}
            }
        }
    }

    fn read_body(&mut self, body: NodeId, place: &Place) {
        let name = self.model.value(body, "name");
        if let Some(name) = &name {
            self.declare(MjcfNamespace::Body, name, body);
        }
        let class = self.childclass(body).unwrap_or_else(|| place.class.clone());
        let mut attributes = Vec::new();
        if let Some(name) = &name {
            attributes.push(text("name", name.clone()));
        }
        self.model.mark(body, ModelNode::Body, attributes);
        self.bodies.push(RigidBody {
            offset: self.model.offset(body),
            name: name.clone(),
            scope: None,
            mass: None,
            inertia: None,
            shapes: Vec::new(),
        });
        let inner = Place {
            body: Some(self.bodies.len() - 1),
            name,
            parent: place.name.clone(),
            class,
        };
        self.read_contents(body, &inner);
    }

    fn read_inertial(&mut self, inertial: NodeId, place: &Place) {
        let mut attributes = Vec::new();
        let mut mass = None;
        match self.model.value(inertial, "mass") {
            None => self.invalid(inertial, "mass"),
            Some(value) => match value.parse::<Decimal>() {
                Ok(value) if !negative(value) => {
                    attributes.push(text("mass", value.to_string()));
                    mass = Some(quantity(value, "kg"));
                }
                _ => self.invalid(inertial, "mass"),
            },
        }
        let inertia = if let Some(value) = self.model.value(inertial, "diaginertia") {
            let parsed = fixed::<3>(&value).map(|[a, b, c]| InertiaTensor::diagonal(a, b, c));
            if parsed.is_none() {
                self.invalid(inertial, "diaginertia");
            }
            parsed
        } else if let Some(value) = self.model.value(inertial, "fullinertia") {
            let parsed = fixed::<6>(&value).map(|[ixx, iyy, izz, ixy, ixz, iyz]| InertiaTensor {
                ixx,
                ixy,
                ixz,
                iyy,
                iyz,
                izz,
            });
            if parsed.is_none() {
                self.invalid(inertial, "fullinertia");
            }
            parsed
        } else {
            None
        };
        if inertia.is_some_and(|tensor| !tensor.is_plausible()) {
            self.issues.push(ModelIssue::InvalidValue {
                offset: self.model.offset(inertial),
            });
        }
        self.model.mark(inertial, ModelNode::Inertia, attributes);
        if let Some(index) = place.body {
            let body = &mut self.bodies[index];
            body.mass = mass;
            body.inertia = inertia;
        }
    }

    fn read_geom(&mut self, geom: NodeId, place: &Place) {
        let class = self.class(geom, place);
        if let Some(name) = self.model.value(geom, "name") {
            self.declare(MjcfNamespace::Geom, &name, geom);
        }
        let kind = match self.attribute(geom, &class, "type").as_deref() {
            None | Some("sphere") => Some(ShapeKind::Sphere),
            Some("plane") => Some(ShapeKind::Plane),
            Some("hfield") => Some(ShapeKind::Heightfield),
            Some("capsule") => Some(ShapeKind::Capsule),
            Some("ellipsoid") => Some(ShapeKind::Ellipsoid),
            Some("cylinder") => Some(ShapeKind::Cylinder),
            Some("box") => Some(ShapeKind::Box),
            Some("mesh") => Some(ShapeKind::Mesh),
            Some("sdf") => Some(ShapeKind::SignedDistance),
            Some(_) => {
                self.invalid(geom, "type");
                None
            }
        };
        if let Some(size) = self.model.value(geom, "size")
            && decimals(&size).is_none_or(|numbers| numbers.is_empty() || numbers.len() > 3)
        {
            self.invalid(geom, "size");
        }
        for (attribute, namespace, applies) in [
            (
                "mesh",
                MjcfNamespace::Mesh,
                matches!(kind, Some(ShapeKind::Mesh | ShapeKind::SignedDistance)),
            ),
            (
                "hfield",
                MjcfNamespace::Hfield,
                kind == Some(ShapeKind::Heightfield),
            ),
            ("material", MjcfNamespace::Material, true),
        ] {
            if applies && let Some(name) = self.attribute(geom, &class, attribute) {
                let at = self.model.at(geom, attribute);
                self.references.push((namespace, name, at));
            }
        }
        let mut attributes = vec![text("role", ShapeRole::Both.name())];
        if let Some(kind) = kind {
            attributes.insert(0, text("kind", kind.name()));
        }
        self.model.mark(geom, ModelNode::Geometry, attributes);
        if let Some(index) = place.body {
            self.bodies[index].shapes.push(BodyShape {
                offset: self.model.offset(geom),
                kind,
                role: ShapeRole::Both,
            });
        }
    }

    fn read_joint(&mut self, joint: NodeId, place: &Place) {
        let name = self.model.value(joint, "name");
        if let Some(name) = &name {
            self.declare(MjcfNamespace::Joint, name, joint);
        }
        let (kind, axis, range) = if self.model.local(joint) == "freejoint" {
            (Some(JointKind::Floating), None, None)
        } else {
            let class = self.class(joint, place);
            let range = self.attribute(joint, &class, "range");
            let limited = match self.attribute(joint, &class, "limited").as_deref() {
                Some("true") => true,
                Some("false") => false,
                _ => self.autolimits && range.is_some(),
            };
            let kind = match self.attribute(joint, &class, "type").as_deref() {
                None | Some("hinge") if limited => Some(JointKind::Revolute),
                None | Some("hinge") => Some(JointKind::Continuous),
                Some("slide") => Some(JointKind::Prismatic),
                Some("ball") => Some(JointKind::Ball),
                Some("free") => Some(JointKind::Floating),
                Some(_) => {
                    self.invalid(joint, "type");
                    None
                }
            };
            let axis = self.attribute(joint, &class, "axis").and_then(|axis| {
                let parsed = fixed::<3>(&axis);
                if parsed.is_none() {
                    self.invalid(joint, "axis");
                }
                parsed
            });
            let range = range.filter(|_| limited).and_then(|range| {
                let parsed = fixed::<2>(&range);
                if parsed.is_none_or(|[low, high]| low.cmp_value(&high).is_gt()) {
                    self.invalid(joint, "range");
                }
                parsed
            });
            (kind, axis, range)
        };
        let unit = if kind == Some(JointKind::Prismatic) {
            "m"
        } else {
            self.angle.ucum()
        };
        let [lower, upper] = match range {
            Some([low, high]) => [Some(quantity(low, unit)), Some(quantity(high, unit))],
            None => [None, None],
        };

        let mut attributes: Attributes = Vec::new();
        if let Some(name) = &name {
            attributes.push(text("name", name.clone()));
        }
        if let Some(kind) = kind {
            attributes.push(text("kind", kind.name()));
        }
        for (key, end) in [("parent", &place.parent), ("child", &place.name)] {
            if let Some(end) = end {
                attributes.push(text(key, end.clone()));
            }
        }
        attributes.push(flag("reference_ok", true));
        self.model.mark(joint, ModelNode::Joint, attributes);
        self.joints.push(RigidJoint {
            offset: self.model.offset(joint),
            name,
            scope: None,
            kind,
            parent: place.parent.clone(),
            child: place.name.clone(),
            axis,
            lower,
            upper,
        });
    }

    /// Declares the names an actuator, sensor or tendon section defines and
    /// notes every reference in it.
    fn read_referring(&mut self, section: NodeId) {
        let section_namespace = match self.model.local(section) {
            "actuator" => Some(MjcfNamespace::Actuator),
            "sensor" => Some(MjcfNamespace::Sensor),
            "tendon" => Some(MjcfNamespace::Tendon),
            _ => None,
        };
        if let Some(namespace) = section_namespace {
            for element in self.model.native_children(section) {
                if let Some(name) = self.model.value(element, "name") {
                    self.declare(namespace, &name, element);
                }
            }
        }
        for element in self.model.descendants(section) {
            for attribute in [
                "joint",
                "jointinparent",
                "joint1",
                "joint2",
                "body",
                "body1",
                "body2",
                "site",
                "refsite",
                "site1",
                "site2",
                "sidesite",
                "geom",
                "geom1",
                "geom2",
                "tendon",
                "tendon1",
                "tendon2",
                "actuator",
                "camera",
            ] {
                // A tendon's own `joint`, `site` and `geom` children name
                // things with an attribute of the same name; an equality's
                // `joint` and `tendon` elements use `joint1` and `tendon1`.
                if let Some(namespace) = MjcfNamespace::of_reference(attribute) {
                    self.refer(namespace, element, attribute);
                }
            }
            for (kind, name) in [("objtype", "objname"), ("reftype", "refname")] {
                if let Some(namespace) = self
                    .model
                    .value(element, kind)
                    .and_then(|kind| MjcfNamespace::of_object_type(&kind))
                {
                    self.refer(namespace, element, name);
                }
            }
        }
    }
}

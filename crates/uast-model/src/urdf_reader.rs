//! Reads a URDF document's XML tree into the model dialect.

use std::collections::{HashMap, HashSet};

use uast_core::{Decimal, JointKind, ModelNode, NodeId, ShapeKind};
use uast_xml::XmlParser;

use crate::robot_support::{check_tree, fixed, negative, quantity};
use crate::xml_model::{Attributes, XmlModel, flag, text};
use crate::{
    BodyShape, InertiaTensor, ModelIssue, RigidBody, RigidJoint, RobotDocument, RobotError,
    RobotFormat, ShapeRole,
};

struct Reader<'a> {
    model: XmlModel<'a>,
    /// Each link, by name.
    links: HashMap<String, NodeId>,
    materials: HashSet<String>,
    bodies: Vec<RigidBody>,
    joints: Vec<RigidJoint>,
    issues: Vec<ModelIssue>,
}

pub(crate) fn read(source: &str) -> Result<RobotDocument, RobotError> {
    let xml = XmlParser::read(source)?;
    let root = xml.root_element();
    let offset = xml.tree().node(root).span.start;
    if xml.local_name(root) != Some("robot") {
        return Err(RobotError::WrongRoot {
            offset,
            format: RobotFormat::Urdf,
        });
    }
    let namespace = xml.namespace(root).map(str::to_string);
    let mut reader = Reader {
        model: XmlModel::new(xml, namespace.as_deref()),
        links: HashMap::new(),
        materials: HashSet::new(),
        bodies: Vec::new(),
        joints: Vec::new(),
        issues: Vec::new(),
    };
    let name = reader.model.value(root, "name");
    let mut attributes = Vec::new();
    if let Some(name) = &name {
        attributes.push(text("name", name.clone()));
    }
    reader.model.mark(root, ModelNode::Model, attributes);
    reader.read_robot(root);
    let tree = reader.model.build("code:urdf")?;
    Ok(RobotDocument {
        tree,
        format: RobotFormat::Urdf,
        version: None,
        name,
        bodies: reader.bodies,
        joints: reader.joints,
        issues: reader.issues,
    })
}

impl Reader<'_> {
    fn value(&self, element: NodeId, name: &str) -> Option<String> {
        self.model.value(element, name)
    }

    fn invalid(&mut self, element: NodeId, name: &str) {
        self.issues.push(ModelIssue::InvalidValue {
            offset: self.model.at(element, name),
        });
    }

    fn invalid_element(&mut self, element: NodeId) {
        self.issues.push(ModelIssue::InvalidValue {
            offset: self.model.offset(element),
        });
    }

    /// A required number attribute.
    fn number(&mut self, element: NodeId, name: &str) -> Option<Decimal> {
        let Some(value) = self.value(element, name) else {
            self.invalid(element, name);
            return None;
        };
        let parsed = value.parse().ok();
        if parsed.is_none() {
            self.invalid(element, name);
        }
        parsed
    }

    /// An optional attribute of exactly `N` numbers.
    fn numbers<const N: usize>(&mut self, element: NodeId, name: &str) -> Option<[Decimal; N]> {
        let value = self.value(element, name)?;
        let parsed = fixed::<N>(&value);
        if parsed.is_none() {
            self.invalid(element, name);
        }
        parsed
    }

    fn read_robot(&mut self, root: NodeId) {
        // A material is defined on the robot, or in one visual for others
        // to use by name.
        for material in self.model.elements(root, "material") {
            if let Some(name) = self.value(material, "name") {
                self.materials.insert(name);
            }
        }
        for element in self.model.descendants(root) {
            if self.model.local(element) == "material"
                && !self.model.native_children(element).is_empty()
                && let Some(name) = self.value(element, "name")
            {
                self.materials.insert(name);
            }
        }
        let links = self.model.elements(root, "link");
        for &link in &links {
            match self.value(link, "name") {
                None => self.invalid(link, "name"),
                Some(name) => {
                    if self.links.insert(name.clone(), link).is_some() {
                        self.issues.push(ModelIssue::DuplicateId {
                            offset: self.model.offset(link),
                            id: name,
                        });
                    }
                }
            }
        }
        for link in links {
            self.read_link(link);
        }
        let joints = self.model.elements(root, "joint");
        let mut joint_names = HashSet::new();
        for &joint in &joints {
            if let Some(name) = self.value(joint, "name")
                && !joint_names.insert(name.clone())
            {
                self.issues.push(ModelIssue::DuplicateId {
                    offset: self.model.offset(joint),
                    id: name,
                });
            }
        }
        for &joint in &joints {
            self.read_joint(joint);
        }
        // A mimic joint and a transmission's joint name joints.
        for joint in joints {
            if let Some(mimic) = self.model.element(joint, "mimic") {
                self.joint_reference(mimic, &joint_names);
            }
        }
        for transmission in self.model.elements(root, "transmission") {
            for joint in self.model.elements(transmission, "joint") {
                self.joint_reference(joint, &joint_names);
            }
        }
        check_tree(&self.bodies, &self.joints, true, &mut self.issues);
        self.issues.sort_by_key(ModelIssue::offset);
    }

    fn joint_reference(&mut self, element: NodeId, joints: &HashSet<String>) {
        let key = if self.model.local(element) == "mimic" {
            "joint"
        } else {
            "name"
        };
        if let Some(name) = self.value(element, key)
            && !joints.contains(&name)
        {
            self.issues.push(ModelIssue::DanglingReference {
                offset: self.model.at(element, key),
                reference: name,
            });
        }
    }

    /// Marks an `origin` as a frame and checks its numbers.
    fn origin(&mut self, element: NodeId) {
        if let Some(origin) = self.model.element(element, "origin") {
            self.numbers::<3>(origin, "xyz");
            self.numbers::<3>(origin, "rpy");
            self.model.mark(origin, ModelNode::Frame, Vec::new());
        }
    }

    fn read_link(&mut self, link: NodeId) {
        let name = self.value(link, "name");
        let mut attributes = Vec::new();
        if let Some(name) = &name {
            attributes.push(text("name", name.clone()));
        }
        self.model.mark(link, ModelNode::Body, attributes);

        let (mut mass, mut inertia) = (None, None);
        if let Some(inertial) = self.model.element(link, "inertial") {
            self.origin(inertial);
            let mut attributes = Vec::new();
            match self.model.element(inertial, "mass") {
                Some(element) => {
                    if let Some(value) = self.number(element, "value") {
                        if negative(value) {
                            self.invalid(element, "value");
                        }
                        attributes.push(text("mass", value.to_string()));
                        mass = Some(quantity(value, "kg"));
                    }
                }
                None => self.invalid_element(inertial),
            }
            match self.model.element(inertial, "inertia") {
                Some(element) => {
                    let mut moments = Vec::new();
                    for key in ["ixx", "ixy", "ixz", "iyy", "iyz", "izz"] {
                        moments.extend(self.number(element, key));
                    }
                    if let [ixx, ixy, ixz, iyy, iyz, izz] = moments[..] {
                        let tensor = InertiaTensor {
                            ixx,
                            ixy,
                            ixz,
                            iyy,
                            iyz,
                            izz,
                        };
                        if !tensor.is_plausible() {
                            self.invalid_element(element);
                        }
                        inertia = Some(tensor);
                    }
                }
                None => self.invalid_element(inertial),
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
            self.origin(element);
            if role == ShapeRole::Visual
                && let Some(material) = self.model.element(element, "material")
            {
                self.material(material);
            }
            match self.model.element(element, "geometry") {
                Some(geometry) => shapes.extend(self.geometry(geometry, role)),
                None => self.invalid_element(element),
            }
        }
        self.bodies.push(RigidBody {
            offset: self.model.offset(link),
            name,
            scope: None,
            mass,
            inertia,
            shapes,
        });
    }

    /// A visual's material: defined in place, or named and defined on the
    /// robot or in another visual.
    fn material(&mut self, material: NodeId) {
        let defined_here = !self.model.native_children(material).is_empty();
        if let Some(name) = self.value(material, "name")
            && !defined_here
            && !self.materials.contains(&name)
        {
            self.issues.push(ModelIssue::DanglingReference {
                offset: self.model.at(material, "name"),
                reference: name,
            });
        }
    }

    fn geometry(&mut self, geometry: NodeId, role: ShapeRole) -> Option<BodyShape> {
        let Some(shape) = self.model.native_children(geometry).into_iter().next() else {
            self.invalid_element(geometry);
            return None;
        };
        let kind = match self.model.local(shape) {
            "box" => {
                if self.value(shape, "size").is_none() {
                    self.invalid(shape, "size");
                }
                self.numbers::<3>(shape, "size");
                Some(ShapeKind::Box)
            }
            "cylinder" | "capsule" => {
                self.number(shape, "radius");
                self.number(shape, "length");
                Some(if self.model.local(shape) == "cylinder" {
                    ShapeKind::Cylinder
                } else {
                    ShapeKind::Capsule
                })
            }
            "sphere" => {
                self.number(shape, "radius");
                Some(ShapeKind::Sphere)
            }
            "mesh" => {
                if self.value(shape, "filename").is_none() {
                    self.invalid(shape, "filename");
                }
                self.numbers::<3>(shape, "scale");
                Some(ShapeKind::Mesh)
            }
            _ => {
                self.invalid_element(shape);
                None
            }
        };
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

    fn read_joint(&mut self, joint: NodeId) {
        let name = self.value(joint, "name");
        if name.is_none() {
            self.invalid(joint, "name");
        }
        let kind = match self.value(joint, "type") {
            Some(kind) => {
                // URDF's types are a subset of the joint kinds.
                let parsed = JointKind::from_name(&kind).filter(|kind| {
                    matches!(
                        kind,
                        JointKind::Fixed
                            | JointKind::Revolute
                            | JointKind::Continuous
                            | JointKind::Prismatic
                            | JointKind::Planar
                            | JointKind::Floating
                    )
                });
                if parsed.is_none() {
                    self.invalid(joint, "type");
                }
                parsed
            }
            None => {
                self.invalid(joint, "type");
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
            let Some(link) = self.value(element, "link") else {
                ok = false;
                self.invalid(element, "link");
                continue;
            };
            if !self.links.contains_key(&link) {
                ok = false;
                self.issues.push(ModelIssue::DanglingReference {
                    offset: self.model.at(element, "link"),
                    reference: link.clone(),
                });
            }
            ends[index] = Some(link);
        }
        self.origin(joint);
        let axis = self
            .model
            .element(joint, "axis")
            .and_then(|axis| self.numbers::<3>(axis, "xyz"));

        let (mut lower, mut upper) = (None, None);
        let limited = matches!(kind, Some(JointKind::Revolute | JointKind::Prismatic));
        match self.model.element(joint, "limit") {
            Some(limit) => {
                self.number(limit, "effort");
                self.number(limit, "velocity");
                if limited {
                    let zero = Decimal::from_integer(0);
                    let bound = |reader: &mut Self, key| match reader.value(limit, key) {
                        None => Some(zero),
                        Some(_) => reader.number(limit, key),
                    };
                    let (low, high) = (bound(self, "lower"), bound(self, "upper"));
                    if let (Some(low), Some(high)) = (low, high)
                        && low.cmp_value(&high).is_gt()
                    {
                        self.invalid_element(limit);
                    }
                    let unit = if kind == Some(JointKind::Prismatic) {
                        "m"
                    } else {
                        "rad"
                    };
                    lower = low.map(|value| quantity(value, unit));
                    upper = high.map(|value| quantity(value, unit));
                }
            }
            // Revolute and prismatic joints must state their limits.
            None if limited => self.invalid_element(joint),
            None => {}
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
            scope: None,
            kind,
            parent,
            child,
            axis,
            lower,
            upper,
        });
    }
}

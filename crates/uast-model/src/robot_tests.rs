//! Tests of the URDF, SDFormat and MJCF readers.

use crate::test_support::assert_lossless;
use crate::{MjcfParser, RobotDocument, RobotError, SdformatParser, UrdfParser};

/// Reads every file in the folder an environment variable names, and
/// requires each to read losslessly with no issues.
fn reads_fixtures(variable: &str, parse: fn(&str) -> Result<RobotDocument, RobotError>) {
    let folder = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = Vec::new();
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        let document = parse(&source).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_lossless(&source, &document.tree);
        if !document.issues.is_empty() {
            failures.push(format!("{}: {:?}", path.display(), document.issues));
        }
        eprintln!(
            "{}: {} bodies, {} joints",
            path.display(),
            document.bodies.len(),
            document.joints.len()
        );
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
#[ignore = "needs a folder of URDF files named by UAST_URDF_FIXTURES"]
fn reads_urdf_another_tool_wrote() {
    reads_fixtures("UAST_URDF_FIXTURES", UrdfParser::parse);
}

#[test]
#[ignore = "needs a folder of SDFormat files named by UAST_SDFORMAT_FIXTURES"]
fn reads_sdformat_another_tool_wrote() {
    reads_fixtures("UAST_SDFORMAT_FIXTURES", SdformatParser::parse);
}

#[test]
#[ignore = "needs a folder of MJCF files named by UAST_MJCF_FIXTURES"]
fn reads_mjcf_another_tool_wrote() {
    reads_fixtures("UAST_MJCF_FIXTURES", MjcfParser::parse);
}

const URDF: &str = r#"<?xml version="1.0"?>
<robot name="arm">
  <material name="grey"><color rgba="0.5 0.5 0.5 1"/></material>
  <link name="base">
    <inertial>
      <origin xyz="0 0 0.1" rpy="0 0 0"/>
      <mass value="2.5"/>
      <inertia ixx="0.01" ixy="0" ixz="0" iyy="0.01" iyz="0" izz="0.02"/>
    </inertial>
    <visual>
      <geometry><cylinder radius="0.1" length="0.2"/></geometry>
      <material name="grey"/>
    </visual>
    <collision><geometry><box size="0.2 0.2 0.2"/></geometry></collision>
  </link>
  <link name="upper"/>
  <joint name="shoulder" type="revolute">
    <parent link="base"/>
    <child link="upper"/>
    <origin xyz="0 0 0.2"/>
    <axis xyz="0 0 1"/>
    <limit lower="-1.57" upper="1.57" effort="10" velocity="1"/>
  </joint>
  <gazebo reference="upper"><material>Gazebo/Grey</material></gazebo>
</robot>"#;

#[test]
fn a_urdf_robot_is_its_xml_retyped() {
    use uast_core::{Decimal, JointKind, ModelNode, ShapeKind};

    use crate::test_support::{kinds, text};
    use crate::{RobotFormat, ShapeRole};

    let document = UrdfParser::parse(URDF).unwrap();
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    assert_eq!(document.format, RobotFormat::Urdf);
    assert_eq!(document.name.as_deref(), Some("arm"));
    let tree = &document.tree;
    assert_eq!(text(tree, tree.root(), "language"), Some("code:urdf"));
    assert_lossless(URDF, tree);

    let base = &document.bodies[0];
    assert_eq!(base.name.as_deref(), Some("base"));
    assert_eq!(base.mass.as_ref().unwrap().to_string(), "2.5 kg");
    assert_eq!(
        base.inertia.unwrap().izz,
        "0.02".parse::<Decimal>().unwrap()
    );
    let shapes: Vec<_> = base
        .shapes
        .iter()
        .map(|shape| (shape.kind, shape.role))
        .collect();
    assert_eq!(
        shapes,
        [
            (Some(ShapeKind::Cylinder), ShapeRole::Visual),
            (Some(ShapeKind::Box), ShapeRole::Collision)
        ]
    );

    let joint = &document.joints[0];
    assert_eq!(joint.kind, Some(JointKind::Revolute));
    assert_eq!(joint.parent.as_deref(), Some("base"));
    assert_eq!(joint.child.as_deref(), Some("upper"));
    assert_eq!(joint.lower.as_ref().unwrap().to_string(), "-1.57 rad");
    let one = Decimal::from_integer(1);
    let zero = Decimal::from_integer(0);
    assert_eq!(joint.axis, Some([zero, zero, one]));

    assert_eq!(kinds(tree, ModelNode::Body).len(), 2);
    assert_eq!(kinds(tree, ModelNode::Inertia).len(), 1);
    assert_eq!(kinds(tree, ModelNode::Geometry).len(), 2);
    // The inertial's origin and the joint's.
    assert_eq!(kinds(tree, ModelNode::Frame).len(), 2);
    let joints = kinds(tree, ModelNode::Joint);
    assert_eq!(text(tree, joints[0], "kind"), Some("revolute"));
    assert_eq!(
        tree.node(joints[0]).attribute("reference_ok"),
        Some(&uast_core::AttributeValue::Flag(true))
    );
}

#[test]
fn broken_urdf_rules_are_issues_and_the_robot_is_still_read() {
    use crate::ModelIssue;

    let source = r#"<robot name="broken">
  <link name="a"><inertial><mass value="-1"/><inertia ixx="1" ixy="0" ixz="0" iyy="1" iyz="0" izz="5"/></inertial></link>
  <link name="b"><visual><geometry><sphere radius="x"/></geometry><material name="paint"/></visual></link>
  <link name="c"/>
  <link name="a"/>
  <link name="lonely"/>
  <link name="alone"/>
  <joint name="j1" type="revolute"><parent link="a"/><child link="b"/></joint>
  <joint name="j2" type="hinge"><parent link="b"/><child link="c"/></joint>
  <joint name="j3" type="fixed"><parent link="c"/><child link="b"/></joint>
  <joint name="j4" type="prismatic"><parent link="a"/><child link="ghost"/><limit lower="1" upper="0" effort="1" velocity="1"/></joint>
  <joint name="j5" type="continuous"><parent link="c"/><child link="a"/><mimic joint="nobody"/></joint>
</robot>"#;
    let document = UrdfParser::parse(source).unwrap();
    let at = |needle: &str| source.find(needle).unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            ModelIssue::InvalidValue {
                offset: at(r#"value="-1""#)
            },
            ModelIssue::InvalidValue {
                offset: at(r#"<inertia ixx="1""#)
            },
            ModelIssue::InvalidValue {
                offset: at(r#"radius="x""#)
            },
            ModelIssue::DanglingReference {
                offset: at(r#"name="paint""#),
                reference: "paint".into(),
            },
            ModelIssue::DuplicateId {
                offset: at(r#"<link name="a"/>"#),
                id: "a".into(),
            },
            // `lonely` is the first body with no parent, as a, b and c are
            // in a loop.
            ModelIssue::MultipleRoots {
                offset: at(r#"<link name="alone"/>"#),
                body: "alone".into(),
            },
            // j1 is revolute and states no limits.
            ModelIssue::InvalidValue {
                offset: at(r#"<joint name="j1""#)
            },
            ModelIssue::InvalidValue {
                offset: at(r#"type="hinge""#)
            },
            // b is the child of j1 and j3.
            ModelIssue::MultipleParents {
                offset: at(r#"<joint name="j3""#),
                body: "b".into(),
            },
            ModelIssue::DanglingReference {
                offset: at(r#"link="ghost""#),
                reference: "ghost".into(),
            },
            ModelIssue::InvalidValue {
                offset: at(r#"<limit lower="1""#)
            },
            // a → b → c → a.
            ModelIssue::KinematicLoop {
                offset: at(r#"<joint name="j5""#),
                body: "a".into(),
            },
            ModelIssue::DanglingReference {
                offset: at(r#"joint="nobody""#),
                reference: "nobody".into(),
            },
        ]
    );
    assert_eq!(document.joints.len(), 5);
}

const SDFORMAT: &str = r#"<?xml version="1.0"?>
<sdf version="1.9">
  <world name="w">
    <model name="cart">
      <pose>0 0 0.5 0 0 0</pose>
      <link name="chassis">
        <inertial><mass>10</mass><inertia><ixx>1</ixx><iyy>1</iyy><izz>1.5</izz></inertia></inertial>
        <collision name="c"><geometry><box><size>1 0.5 0.2</size></box></geometry></collision>
      </link>
      <link name="wheel">
        <pose relative_to="axle">0 0 0 1.5708 0 0</pose>
        <visual name="v"><geometry><cylinder><radius>0.1</radius><length>0.05</length></cylinder></geometry></visual>
      </link>
      <frame name="mount" attached_to="chassis"><pose>0.4 0 0 0 0 0</pose></frame>
      <joint name="axle" type="revolute">
        <parent>chassis</parent>
        <child>wheel</child>
        <axis><xyz expressed_in="__model__">0 1 0</xyz><limit><lower>-3</lower><upper>3</upper></limit></axis>
      </joint>
      <model name="arm">
        <link name="base"/>
        <joint name="j" type="ball"><parent>base</parent><child>base</child></joint>
      </model>
      <joint name="mount_arm" type="fixed"><parent>mount</parent><child>arm::base</child></joint>
    </model>
    <joint name="pin" type="fixed"><parent>world</parent><child>cart::chassis</child></joint>
  </world>
</sdf>"#;

#[test]
fn an_sdformat_model_is_its_xml_retyped() {
    use uast_core::{JointKind, ModelNode, ShapeKind};

    use crate::ModelIssue;
    use crate::test_support::{kinds, text};

    let document = SdformatParser::parse(SDFORMAT).unwrap();
    // The ball joint joins `base` to itself.
    assert_eq!(
        document.issues,
        [ModelIssue::KinematicLoop {
            offset: SDFORMAT.find(r#"<joint name="j""#).unwrap() as u64,
            body: "cart::arm::base".into(),
        }]
    );
    assert_eq!(document.version.as_deref(), Some("1.9"));
    assert_eq!(document.name.as_deref(), Some("cart"));
    let tree = &document.tree;
    assert_eq!(
        text(tree, tree.root(), "language"),
        Some("code:sdformat@1.9")
    );
    assert_lossless(SDFORMAT, tree);

    let names: Vec<_> = document
        .bodies
        .iter()
        .map(|body| (body.scope.clone().unwrap(), body.name.clone().unwrap()))
        .collect();
    assert_eq!(
        names,
        [
            ("cart".to_string(), "chassis".to_string()),
            ("cart".to_string(), "wheel".to_string()),
            ("cart::arm".to_string(), "base".to_string()),
        ]
    );
    assert_eq!(
        document.bodies[0].mass.as_ref().unwrap().to_string(),
        "10 kg"
    );
    assert_eq!(document.bodies[1].shapes[0].kind, Some(ShapeKind::Cylinder));
    let kinds_of: Vec<_> = document.joints.iter().map(|joint| joint.kind).collect();
    assert_eq!(
        kinds_of,
        [
            Some(JointKind::Revolute),
            Some(JointKind::Ball),
            Some(JointKind::Fixed),
            Some(JointKind::Fixed)
        ]
    );
    assert_eq!(
        document.joints[0].upper.as_ref().unwrap().to_string(),
        "3 rad"
    );
    assert_eq!(kinds(tree, ModelNode::Model).len(), 2);
    // Three poses and the frame.
    assert_eq!(kinds(tree, ModelNode::Frame).len(), 4);
}

#[test]
fn broken_sdformat_rules_are_issues() {
    use crate::ModelIssue;

    let source = r#"<sdf version="1.8">
  <model name="m">
    <link name="a"><pose relative_to="nowhere">0 0 0 0 0</pose></link>
    <link name="b"><inertial><mass>2</mass><inertia><ixx>1</ixx><iyy>1</iyy><izz>3</izz></inertia></inertial></link>
    <frame name="a"/>
    <joint name="j" type="hinge"><parent>a</parent><child>world</child></joint>
    <joint name="k" type="revolute"><parent>ghost</parent><child>b</child></joint>
    <include><uri>model://other</uri><name>other</name></include>
    <joint name="l" type="fixed"><parent>other::thing</parent><child>b</child></joint>
    <joint name="n" type="fixed"><parent>__model__</parent><child>a</child></joint>
  </model>
</sdf>"#;
    let document = SdformatParser::parse(source).unwrap();
    let at = |needle: &str| source.find(needle).unwrap() as u64;
    let inside = |needle: &str, part: &str| at(needle) + needle.find(part).unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            ModelIssue::InvalidValue {
                offset: at("<pose relative_to")
            },
            ModelIssue::DanglingReference {
                offset: inside(r#"<pose relative_to="nowhere""#, "relative_to"),
                reference: "nowhere".into(),
            },
            ModelIssue::InvalidValue {
                offset: at("<inertia><ixx>1</ixx><iyy>1</iyy><izz>3")
            },
            ModelIssue::DuplicateId {
                offset: at(r#"<frame name="a"/>"#),
                id: "a".into(),
            },
            ModelIssue::InvalidValue {
                offset: at(r#"type="hinge""#)
            },
            ModelIssue::InvalidValue {
                offset: at("<child>world")
            },
            ModelIssue::DanglingReference {
                offset: at("<parent>ghost"),
                reference: "ghost".into(),
            },
        ]
    );
    // `other` is included from another file, so `other::thing` may be
    // there and is not reported.
    assert_eq!(document.joints[2].parent.as_deref(), Some("other::thing"));
    // The built-in model frame is a valid joint end.
    assert_eq!(document.joints[3].parent.as_deref(), Some("__model__"));
}

const MJCF: &str = r#"<mujoco model="hopper">
  <compiler angle="degree"/>
  <default>
    <joint type="hinge" axis="0 1 0" limited="true"/>
    <geom type="capsule" material="self"/>
    <default class="foot">
      <geom type="box"/>
      <joint range="-30 30"/>
    </default>
  </default>
  <asset>
    <texture name="grid" type="2d" builtin="checker" width="8" height="8"/>
    <material name="self" texture="grid"/>
    <mesh file="meshes/shin.stl"/>
  </asset>
  <worldbody>
    <geom name="floor" type="plane" size="5 5 0.1"/>
    <body name="torso" pos="0 0 1">
      <freejoint name="root"/>
      <inertial pos="0 0 0" mass="3.5" diaginertia="0.1 0.1 0.05"/>
      <geom name="torso_geom" size="0.05 0.2"/>
      <site name="imu"/>
      <body name="shin" childclass="foot">
        <joint name="knee" range="-150 0"/>
        <geom name="shin_geom" type="mesh" mesh="shin"/>
        <body>
          <joint name="ankle" type="slide" axis="0 0 1" limited="false"/>
          <joint name="toe"/>
          <geom size="0.1 0.05 0.02"/>
        </body>
      </body>
    </body>
  </worldbody>
  <actuator>
    <motor name="knee_motor" joint="knee" gear="100"/>
  </actuator>
  <sensor>
    <framepos name="imu_pos" objtype="site" objname="imu"/>
  </sensor>
  <contact>
    <exclude body1="torso" body2="shin"/>
  </contact>
</mujoco>"#;

#[test]
fn an_mjcf_model_is_its_xml_retyped_with_its_defaults() {
    use uast_core::{Decimal, JointKind, ModelNode, ShapeKind};

    use crate::test_support::{kinds, text};

    let document = MjcfParser::parse(MJCF).unwrap();
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    assert_eq!(document.name.as_deref(), Some("hopper"));
    let tree = &document.tree;
    assert_eq!(text(tree, tree.root(), "language"), Some("code:mjcf"));
    assert_lossless(MJCF, tree);

    let bodies: Vec<_> = document
        .bodies
        .iter()
        .map(|body| body.name.as_deref())
        .collect();
    assert_eq!(bodies, [Some("torso"), Some("shin"), None]);
    let torso = &document.bodies[0];
    assert_eq!(torso.mass.as_ref().unwrap().to_string(), "3.5 kg");
    assert_eq!(torso.shapes[0].kind, Some(ShapeKind::Capsule));
    // `shin`'s child class makes its geoms boxes, unless they say otherwise.
    assert_eq!(document.bodies[1].shapes[0].kind, Some(ShapeKind::Mesh));
    assert_eq!(document.bodies[2].shapes[0].kind, Some(ShapeKind::Box));

    let joints: Vec<_> = document
        .joints
        .iter()
        .map(|joint| {
            (
                joint.name.as_deref(),
                joint.kind,
                joint.parent.as_deref(),
                joint.child.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        joints,
        [
            (
                Some("root"),
                Some(JointKind::Floating),
                Some("world"),
                Some("torso")
            ),
            (
                Some("knee"),
                Some(JointKind::Revolute),
                Some("torso"),
                Some("shin")
            ),
            (
                Some("ankle"),
                Some(JointKind::Prismatic),
                Some("shin"),
                None
            ),
            // Limited by the main class, with the foot class's range.
            (Some("toe"), Some(JointKind::Revolute), Some("shin"), None),
        ]
    );
    let knee = document.joints[1].lower.as_ref().unwrap();
    assert_eq!(knee.value(), Decimal::from_integer(-150));
    assert_eq!(knee.unit().to_ucum().unwrap(), "deg");
    let toe = document.joints[3].upper.as_ref().unwrap();
    assert_eq!(toe.value(), Decimal::from_integer(30));
    assert_eq!(document.joints[2].lower, None);

    assert_eq!(kinds(tree, ModelNode::Body).len(), 3);
    assert_eq!(kinds(tree, ModelNode::Joint).len(), 4);
    assert_eq!(kinds(tree, ModelNode::Geometry).len(), 4);
    assert_eq!(kinds(tree, ModelNode::Frame).len(), 1);
}

#[test]
fn broken_mjcf_rules_are_issues() {
    use crate::ModelIssue;

    let source = r#"<mujoco>
  <compiler angle="radian"/>
  <asset><mesh name="m" file="m.stl"/><mesh name="m" file="n.stl"/></asset>
  <worldbody>
    <body name="b" childclass="missing">
      <inertial pos="0 0 0" mass="-2"/>
      <joint name="j" type="twist"/>
      <joint name="r" range="1 -1"/>
      <geom type="mesh" mesh="nomesh" size="a"/>
    </body>
  </worldbody>
  <actuator><motor joint="nojoint"/></actuator>
  <equality><weld body1="b" body2="nobody"/></equality>
</mujoco>"#;
    let document = MjcfParser::parse(source).unwrap();
    let at = |needle: &str| source.find(needle).unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            ModelIssue::DuplicateId {
                offset: at(r#"<mesh name="m" file="n.stl"/>"#),
                id: "m".into(),
            },
            ModelIssue::DanglingReference {
                offset: at(r#"childclass="missing""#),
                reference: "missing".into(),
            },
            ModelIssue::InvalidValue {
                offset: at(r#"mass="-2""#)
            },
            ModelIssue::InvalidValue {
                offset: at(r#"type="twist""#)
            },
            ModelIssue::InvalidValue {
                offset: at(r#"range="1 -1""#)
            },
            ModelIssue::DanglingReference {
                offset: at(r#"mesh="nomesh""#),
                reference: "nomesh".into(),
            },
            ModelIssue::InvalidValue {
                offset: at(r#"size="a""#)
            },
            ModelIssue::DanglingReference {
                offset: at(r#"joint="nojoint""#),
                reference: "nojoint".into(),
            },
            ModelIssue::DanglingReference {
                offset: at(r#"body2="nobody""#),
                reference: "nobody".into(),
            },
        ]
    );
    assert_eq!(
        document.joints[1].lower.as_ref().unwrap().to_string(),
        "1 rad"
    );
}

#[test]
fn documents_with_another_root_are_errors() {
    use crate::RobotFormat;

    assert!(matches!(
        UrdfParser::parse("<sdf/>"),
        Err(RobotError::WrongRoot {
            offset: 0,
            format: RobotFormat::Urdf
        })
    ));
    assert!(matches!(
        SdformatParser::parse("<robot/>"),
        Err(RobotError::WrongRoot {
            format: RobotFormat::Sdformat,
            ..
        })
    ));
    assert!(matches!(
        MjcfParser::parse("<robot/>"),
        Err(RobotError::WrongRoot {
            format: RobotFormat::Mjcf,
            ..
        })
    ));
    assert!(matches!(
        MjcfParser::parse("<mujoco"),
        Err(RobotError::Xml(_))
    ));
}

#[test]
fn shapes_and_endpoints_follow_the_rules_of_each_format() {
    use uast_core::ShapeKind;

    use crate::{ModelIssue, ShapeRole};

    // URDF lists a link's shapes in document order.
    let urdf = r#"<robot name="r"><link name="a">
  <collision><geometry><sphere radius="1"/></geometry></collision>
  <visual><geometry><box size="1 1 1"/></geometry></visual>
</link></robot>"#;
    let document = UrdfParser::parse(urdf).unwrap();
    let shapes: Vec<_> = document.bodies[0]
        .shapes
        .iter()
        .map(|shape| (shape.kind, shape.role))
        .collect();
    assert_eq!(
        shapes,
        [
            (Some(ShapeKind::Sphere), ShapeRole::Collision),
            (Some(ShapeKind::Box), ShapeRole::Visual)
        ]
    );

    // An SDFormat joint joins links, frames or models, never joints, and
    // an image's scale is one number.
    let sdformat = r#"<sdf version="1.9"><model name="m">
  <link name="a"><visual name="v"><geometry><image><uri>h.png</uri><scale>1</scale><height>2</height></image></geometry></visual></link>
  <joint name="other" type="fixed"><parent>world</parent><child>a</child></joint>
  <joint name="j" type="fixed"><parent>other</parent><child></child></joint>
</model></sdf>"#;
    let document = SdformatParser::parse(sdformat).unwrap();
    let at = |needle: &str| sdformat.find(needle).unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            ModelIssue::DanglingReference {
                offset: at("<parent>other"),
                reference: "other".into(),
            },
            ModelIssue::InvalidValue {
                offset: at("<child></child>")
            },
        ]
    );

    // An MJCF frame's child class must be defined.
    let mjcf =
        r#"<mujoco><worldbody><frame childclass="missing"><geom/></frame></worldbody></mujoco>"#;
    let document = MjcfParser::parse(mjcf).unwrap();
    assert_eq!(
        document.issues,
        [ModelIssue::DanglingReference {
            offset: mjcf.find("childclass").unwrap() as u64,
            reference: "missing".into(),
        }]
    );
}

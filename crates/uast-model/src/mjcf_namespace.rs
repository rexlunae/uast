//! The kinds of thing an MJCF name can name.

/// One of MJCF's namespaces: a name is unique among its kind and is looked
/// up within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MjcfNamespace {
    Body,
    Joint,
    Geom,
    Site,
    Camera,
    Light,
    Mesh,
    Hfield,
    Skin,
    Texture,
    Material,
    Tendon,
    Actuator,
    Sensor,
}

impl MjcfNamespace {
    /// The namespace an asset element's names are in.
    pub(crate) fn of_asset(local: &str) -> Option<Self> {
        Some(match local {
            "mesh" => Self::Mesh,
            "hfield" => Self::Hfield,
            "skin" => Self::Skin,
            "texture" => Self::Texture,
            "material" => Self::Material,
            _ => return None,
        })
    }

    /// The namespace a referring attribute looks in, as actuators, sensors,
    /// equalities, contacts and tendons name things.
    pub(crate) fn of_reference(attribute: &str) -> Option<Self> {
        Some(match attribute {
            "joint" | "jointinparent" | "joint1" | "joint2" => Self::Joint,
            "body" | "body1" | "body2" => Self::Body,
            "site" | "refsite" | "site1" | "site2" | "sidesite" => Self::Site,
            "geom" | "geom1" | "geom2" => Self::Geom,
            "tendon" | "tendon1" | "tendon2" => Self::Tendon,
            "actuator" => Self::Actuator,
            "camera" => Self::Camera,
            _ => return None,
        })
    }

    /// The namespace a sensor's `objtype` or `reftype` names.
    pub(crate) fn of_object_type(kind: &str) -> Option<Self> {
        Some(match kind {
            "body" | "xbody" => Self::Body,
            "joint" => Self::Joint,
            "geom" => Self::Geom,
            "site" => Self::Site,
            "camera" => Self::Camera,
            "tendon" => Self::Tendon,
            "actuator" => Self::Actuator,
            _ => return None,
        })
    }
}

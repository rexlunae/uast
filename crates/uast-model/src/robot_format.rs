//! The robot description formats this crate reads.

use serde::{Deserialize, Serialize};

/// A format of rigid-body model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RobotFormat {
    /// ROS's Unified Robot Description Format.
    Urdf,
    /// Gazebo's Simulation Description Format.
    Sdformat,
    /// MuJoCo's modelling format.
    Mjcf,
}

impl RobotFormat {
    /// Its name in a language tag, `urdf`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Urdf => "urdf",
            Self::Sdformat => "sdformat",
            Self::Mjcf => "mjcf",
        }
    }

    /// The root element a document of this format has.
    pub const fn root(self) -> &'static str {
        match self {
            Self::Urdf => "robot",
            Self::Sdformat => "sdf",
            Self::Mjcf => "mujoco",
        }
    }
}

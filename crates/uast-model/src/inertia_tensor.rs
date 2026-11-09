//! A body's moment of inertia.

use serde::{Deserialize, Serialize};
use uast_core::Decimal;

/// The six numbers of a symmetric moment-of-inertia tensor, in kg·m², about
/// the body's centre of mass, as the document states them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InertiaTensor {
    pub ixx: Decimal,
    pub ixy: Decimal,
    pub ixz: Decimal,
    pub iyy: Decimal,
    pub iyz: Decimal,
    pub izz: Decimal,
}

impl InertiaTensor {
    /// A tensor with only its diagonal.
    pub fn diagonal(ixx: Decimal, iyy: Decimal, izz: Decimal) -> Self {
        let zero = Decimal::from_integer(0);
        Self {
            ixx,
            ixy: zero,
            ixz: zero,
            iyy,
            iyz: zero,
            izz,
        }
    }

    /// Whether the moments are physically possible: none of the principal
    /// moments the diagonal states is negative, and each is at most the sum
    /// of the other two (the triangle inequality every rigid body obeys).
    /// The products of inertia are not checked.
    pub fn is_plausible(&self) -> bool {
        let [a, b, c] = [self.ixx, self.iyy, self.izz].map(Decimal::to_f64);
        let slack = 1e-9 * (a.abs() + b.abs() + c.abs());
        a >= 0.0
            && b >= 0.0
            && c >= 0.0
            && a <= b + c + slack
            && b <= a + c + slack
            && c <= a + b + slack
    }
}

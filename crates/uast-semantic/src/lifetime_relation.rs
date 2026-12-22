use crate::LifetimeId;
use serde::{Deserialize, Serialize};

/// A borrow-lifetime relationship declared on a function signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LifetimeRelation {
    /// The returned reference borrows from parameter `parameter` (0-based index).
    ReturnBorrowsFrom { parameter: usize },
    /// Lifetime `longer` outlives `shorter` (`'longer: 'shorter`).
    Outlives {
        longer: LifetimeId,
        shorter: LifetimeId,
    },
    /// Parameter `parameter` carries lifetime `lifetime`.
    ParameterLifetime {
        parameter: usize,
        lifetime: LifetimeId,
    },
    /// Return value carries lifetime `lifetime`.
    ReturnLifetime { lifetime: LifetimeId },
}

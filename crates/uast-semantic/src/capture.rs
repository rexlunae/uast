use crate::CaptureMode;
use serde::{Deserialize, Serialize};

/// One outer variable captured by an
/// [`ExpressionKind::Closure`](crate::ExpressionKind::Closure).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capture {
    pub name: String,
    #[serde(default)]
    pub mode: CaptureMode,
}

use serde::{Deserialize, Serialize};

/// How a [`Global`](crate::Global) is initialized at program startup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GlobalInit {
    /// Compile-time constant initializer (the default).
    #[default]
    Constant,
    /// Dynamic runtime initializer executed before entry, ordered by ascending `priority`
    /// (C++ dynamic static constructors, Java `static {}`, Go `init()`).
    Runtime { priority: i32 },
}

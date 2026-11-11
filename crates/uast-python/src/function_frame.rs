use crate::loop_frame::LoopFrame;

/// A function (or module, or class) body being lowered.
#[derive(Default)]
pub(crate) struct FunctionFrame {
    /// Whether the body is a generator's, where `yield` may be.
    pub generator: bool,
    /// The first parameter, for `super()` with no arguments.
    pub first_parameter: Option<String>,
    /// The class a method is defined in, for `super()`.
    pub class: Option<String>,
    pub loops: Vec<LoopFrame>,
}

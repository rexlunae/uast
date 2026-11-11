use crate::loop_frame::LoopFrame;

/// A function (or module, or class) body being lowered.
#[derive(Default)]
pub(crate) struct FunctionFrame {
    /// For a generator, the list its `yield`s add to, which it returns.
    pub yields: Option<String>,
    /// The first parameter, for `super()` with no arguments.
    pub first_parameter: Option<String>,
    /// The class a method is defined in, for `super()`.
    pub class: Option<String>,
    pub loops: Vec<LoopFrame>,
}

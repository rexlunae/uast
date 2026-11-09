use super::Destination;

/// Where a branch or call target leads, as control-flow recovery first places it:
/// an instruction of the program, or a destination outside it.
pub(crate) enum Place {
    Instruction(usize),
    Elsewhere(Destination),
}

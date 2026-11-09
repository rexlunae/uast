use super::run_value::RunValue;

/// How running a list of statements ended.
pub enum Signal {
    Normal,
    Break(Option<String>),
    Continue(Option<String>),
    Goto(String),
    Return(RunValue),
}

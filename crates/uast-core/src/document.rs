use crate::Line;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub source: String,
    pub lines: Vec<Line>,
}

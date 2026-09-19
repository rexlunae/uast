use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fragment {
    Word(String),
    Number(String),
    Whitespace(String),
    Symbol(String),
}

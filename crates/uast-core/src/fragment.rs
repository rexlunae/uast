#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fragment {
    Word(String),
    Number(String),
    Whitespace(String),
    Symbol(String),
}

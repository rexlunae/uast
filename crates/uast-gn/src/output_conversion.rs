//! How a `generated_file` puts its value out.

/// How a `generated_file` puts its value out: its `output_conversion`
/// (GN reference, "io_conversion").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum OutputConversion {
    /// `""`, or none given: a list's lines, or the value printed.
    Default,
    /// `"list lines"`: a list's items, one to a line.
    ListLines,
    /// `"string"`: a string as it is, anything else printed in quotes.
    String,
    /// `"value"`: the value as a GN literal would give it.
    Value,
    /// `"json"`.
    Json,
    /// `"scope"`: a scope's members, one to a line.
    Scope,
}

impl OutputConversion {
    /// The conversion GN names `name`, if it is one.
    pub(crate) fn from_name(name: &str) -> Option<OutputConversion> {
        Some(match name {
            "" => OutputConversion::Default,
            "list lines" => OutputConversion::ListLines,
            "string" => OutputConversion::String,
            "value" => OutputConversion::Value,
            "json" => OutputConversion::Json,
            "scope" => OutputConversion::Scope,
            _ => return None,
        })
    }
}

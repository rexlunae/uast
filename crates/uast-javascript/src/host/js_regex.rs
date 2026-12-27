/// A compiled JavaScript `RegExp`.
pub(crate) struct JsRegex {
    pub(crate) regex: regex::Regex,
    pub(crate) source: String,
    pub(crate) flags: String,
}

impl JsRegex {
    pub(crate) fn new(source: &str, flags: &str) -> Result<Self, String> {
        let pattern = source.replace("(?i)", "");
        let mut builder = regex::RegexBuilder::new(&pattern);
        if flags.contains('i') {
            builder.case_insensitive(true);
        }
        if flags.contains('m') {
            builder.multi_line(true);
        }
        if flags.contains('s') {
            builder.dot_matches_new_line(true);
        }
        let regex = builder.build().map_err(|error| error.to_string())?;
        Ok(Self {
            regex,
            source: source.to_string(),
            flags: flags.to_string(),
        })
    }
}

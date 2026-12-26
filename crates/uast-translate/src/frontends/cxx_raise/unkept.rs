use std::path::Path;

/// A class the program defines that is no record or trait of the crate.
#[derive(Debug)]
pub(crate) struct Unkept {
    /// As C++ spells it.
    pub(crate) class: String,
    /// The file it is defined in, as the preprocessor found it, and the
    /// line.
    pub(crate) at: Option<(String, usize)>,
    /// What of it the lowering does not keep as a record's.
    pub(crate) why: String,
}

impl Unkept {
    /// One sentence naming it, where it is (relative to `root` when it is
    /// under it) and why it is bytes.
    pub(crate) fn sentence(&self, root: Option<&Path>) -> String {
        let place = self
            .at
            .as_ref()
            .map(|(file, line)| {
                let file = Path::new(file);
                let file = root
                    .and_then(|root| file.strip_prefix(root).ok())
                    .unwrap_or(file);
                format!(" ({}:{line})", file.display())
            })
            .unwrap_or_default();
        format!(
            "`{}`{place} is no record or trait of the crate: {}. Where the program uses it, its \
             objects are bytes at their Itanium offsets.",
            self.class, self.why
        )
    }
}

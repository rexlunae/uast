use serde::{Deserialize, Serialize};

/// Words a language writes as one token.
///
/// Spanish *del* is *de* and *el* at once, and *dámelo* is three words bearing
/// one token: a realizer that wrote them apart would be writing a text no
/// Spanish reader writes. A fusion names the forms, in order, and the token
/// they become; the realizer matches the longest run first and records the
/// token in [`Realized`](crate::Realized), where the words it holds keep their
/// own identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fusion {
    /// The forms that fuse, in the order they are written.
    pub forms: Vec<String>,
    /// The token they are written as.
    pub token: String,
}

impl Fusion {
    /// A fusion of `forms` into `token`.
    ///
    /// ```
    /// use uast_natural_language::Fusion;
    ///
    /// let del = Fusion::new(&["de", "el"], "del");
    /// assert_eq!(del.forms, ["de", "el"]);
    /// ```
    pub fn new(forms: &[&str], token: &str) -> Self {
        Self {
            forms: forms.iter().map(|form| form.to_string()).collect(),
            token: token.to_string(),
        }
    }

    /// Whether this fusion writes exactly `forms`, in that order.
    pub fn writes(&self, forms: &[String]) -> bool {
        self.forms.len() == forms.len()
            && self
                .forms
                .iter()
                .zip(forms)
                .all(|(written, given)| written == given)
    }
}

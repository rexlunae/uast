use crate::Value;

/// How a block of statements finished, when it did not raise.
pub enum Flow {
    /// It ran to its end.
    Normal,
    /// The function it is in returns this.
    Return(Value),
    /// It leaves the loop with this label, or the nearest loop when it
    /// names none.
    Break(Option<String>),
    /// It goes on to the next round of the loop with this label, or of
    /// the nearest loop when it names none.
    Continue(Option<String>),
}

impl Flow {
    /// Whether it ran to its end.
    pub fn is_normal(&self) -> bool {
        matches!(self, Flow::Normal)
    }

    /// Whether it leaves a loop labelled `label` that it reaches: it names
    /// that label, or none.
    pub fn breaks(&self, label: Option<&str>) -> bool {
        matches!(self, Flow::Break(target) if ours(target, label))
    }

    /// Whether it goes on to the next round of a loop labelled `label`
    /// that it reaches: it names that label, or none.
    pub fn continues(&self, label: Option<&str>) -> bool {
        matches!(self, Flow::Continue(target) if ours(target, label))
    }
}

/// Whether a break or continue with `target` is for the loop labelled `label`.
fn ours(target: &Option<String>, label: Option<&str>) -> bool {
    target.is_none() || target.as_deref() == label
}

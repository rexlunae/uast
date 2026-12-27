use std::fmt;

/// A runtime operation Core ECMAScript needs that the semantic IR's dynamic
/// expressions do not name themselves. The spelling exists only where it is
/// printed and parsed: lowering and [`JsHost`](crate::JsHost) share the enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JsIntrinsic {
    /// Resolves a promise or passes a plain value through (`await`).
    Await,
    /// Sets a property or element of an object, list or host map, giving the
    /// value set.
    Set,
    /// The JavaScript `typeof` of a value.
    TypeOf,
    /// Builds a regular expression from its pattern and flags.
    Regex,
    /// String conversion as JavaScript's `String(value)` does.
    ToString,
    /// Concatenates values as JavaScript's template literals and `+` do.
    Concat,
}

impl JsIntrinsic {
    /// Every intrinsic, in declaration order.
    pub const ALL: [Self; 6] = [
        Self::Await,
        Self::Set,
        Self::TypeOf,
        Self::Regex,
        Self::ToString,
        Self::Concat,
    ];

    /// The name the lowering calls it by.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Await => "__uast_js_await",
            Self::Set => "__uast_js_set",
            Self::TypeOf => "__uast_js_typeof",
            Self::Regex => "__uast_js_regex",
            Self::ToString => "__uast_js_to_string",
            Self::Concat => "__uast_js_concat",
        }
    }

    /// The intrinsic named `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|intrinsic| intrinsic.name() == name)
    }
}

impl fmt::Display for JsIntrinsic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::JsIntrinsic;

    #[test]
    fn names_round_trip() {
        for intrinsic in JsIntrinsic::ALL {
            assert_eq!(JsIntrinsic::from_name(intrinsic.name()), Some(intrinsic));
            assert_eq!(intrinsic.to_string(), intrinsic.name());
        }
        assert_eq!(JsIntrinsic::from_name("__uast_js_unknown"), None);
    }
}

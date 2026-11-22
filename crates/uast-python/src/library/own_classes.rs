//! Python's own `object` and `type` classes.

use std::rc::Rc;
use uast_eval::{Class, Map, Value};

/// The class every class derives from (`object`) and the class of
/// classes (`type`), as the interpreter made them. A class a program
/// gives one of those names is another class, and is not taken for it.
#[derive(Clone, Default)]
pub(crate) struct OwnClasses {
    object: Option<Rc<Class>>,
    class_of_classes: Option<Rc<Class>>,
}

impl OwnClasses {
    /// Those `builtins` was made with.
    pub(crate) fn of(builtins: &Map) -> Self {
        let class = |name: &str| match builtins.get_str(name) {
            Some(Value::Class(class)) => Some(class),
            _ => None,
        };
        Self {
            object: class("object"),
            class_of_classes: class("$type"),
        }
    }

    /// Whether `class` is `object` itself.
    pub(crate) fn is_object(&self, class: &Class) -> bool {
        is(&self.object, class)
    }

    /// Whether `class` is `type` itself, as the class metaclasses derive
    /// from.
    pub(crate) fn is_type(&self, class: &Class) -> bool {
        is(&self.class_of_classes, class)
    }

    /// Whether `class` derives from `type`: whether it is a metaclass.
    pub(crate) fn is_metaclass(&self, class: &Class) -> bool {
        self.class_of_classes
            .as_deref()
            .is_some_and(|own| class.derives(own))
    }
}

fn is(own: &Option<Rc<Class>>, class: &Class) -> bool {
    own.as_deref().is_some_and(|own| std::ptr::eq(own, class))
}

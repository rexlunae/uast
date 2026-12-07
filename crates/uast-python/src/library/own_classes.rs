//! Python's own `object`, `type` and `tuple`.

use std::rc::Rc;
use uast_eval::{Class, Map, Native, Value};

/// The class every class derives from (`object`), the class of classes
/// (`type`) and the type of tuples (`tuple`), as the interpreter made
/// them. A class or a type a program gives one of those names is another,
/// and is not taken for it; nor is what a program binds the name to in
/// `builtins`.
#[derive(Clone, Default)]
pub(crate) struct OwnClasses {
    object: Option<Rc<Class>>,
    /// `type` as programs call it and test against it.
    type_itself: Option<Rc<Native>>,
    /// `type` as the class metaclasses derive from.
    class_of_classes: Option<Rc<Class>>,
    /// `tuple`, which every named tuple type is a type of.
    tuple_itself: Option<Rc<Native>>,
}

impl OwnClasses {
    /// Those `builtins` was made with.
    pub(crate) fn of(builtins: &Map) -> Self {
        let class = |name: &str| match builtins.get_str(name) {
            Some(Value::Class(class)) => Some(class),
            _ => None,
        };
        let native = |name: &str| match builtins.get_str(name) {
            Some(Value::Native(native)) => Some(native),
            _ => None,
        };
        Self {
            object: class("object"),
            type_itself: native("type"),
            class_of_classes: class(crate::intrinsic::Intrinsic::Type.symbol()),
            tuple_itself: native("tuple"),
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

    /// Whether `native` is `type` itself, as programs call it.
    pub(crate) fn is_type_itself(&self, native: &Rc<Native>) -> bool {
        self.type_itself
            .as_ref()
            .is_some_and(|own| Rc::ptr_eq(own, native))
    }

    /// `tuple` itself.
    pub(crate) fn tuple(&self) -> Option<Value> {
        self.tuple_itself.clone().map(Value::Native)
    }

    /// Whether `native` is `tuple` itself.
    pub(crate) fn is_tuple(&self, native: &Rc<Native>) -> bool {
        self.tuple_itself
            .as_ref()
            .is_some_and(|own| Rc::ptr_eq(own, native))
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

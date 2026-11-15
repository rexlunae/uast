/// What a pending function's body is lowered from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PendingKind {
    /// A function's written body.
    Function,
    /// The default constructor a class has without one of its own
    /// written: its bases and members initialized as their declarations
    /// say.
    DefaultConstructor,
    /// The same, run only to make the class as a base of one that makes
    /// its virtual bases itself: those it leaves alone.
    BaseDefaultConstructor,
    /// The destructor a class has without one written, when its bases or
    /// members must be destroyed: they are, in reverse order.
    DefaultDestructor,
    /// A field's default member initializer, run on the object `this`
    /// points to: for an aggregate whose braced list leaves it out. The
    /// pending definition is the field.
    MemberInitializer,
    /// A variable at namespace scope or a static member whose initial
    /// value is not a constant read here: its initializer, run before
    /// the entry function. The pending definition is the variable.
    GlobalInitializer,
    /// The constructor `class` has from a base's constructor, the pending
    /// definition, through `using Base::Base;` in `class`: its base `via`
    /// made by that constructor with the arguments it takes, the rest of
    /// the object as its default constructor makes it.
    InheritingConstructor {
        class: crate::sema::EntityId,
        via: crate::sema::EntityId,
    },
}

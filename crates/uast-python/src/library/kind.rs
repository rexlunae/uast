//! The types of the values that have no class of their own.

/// A type of values that have no class of their own here: a function's,
/// a generator's, that of `None`. A program tests values against it with
/// `isinstance`, under the names the `types` module has for it; it makes
/// no value when called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Function,
    Method,
    Builtin,
    Generator,
    Coroutine,
    AsyncGenerator,
    Code,
    Frame,
    Traceback,
    NoneType,
    Ellipsis,
    MemberDescriptor,
    GetSetDescriptor,
    WrapperDescriptor,
    MethodWrapper,
    MethodDescriptor,
    ClassMethodDescriptor,
    NotImplementedType,
}

impl Kind {
    pub(crate) const ALL: [Kind; 18] = [
        Kind::Function,
        Kind::Method,
        Kind::Builtin,
        Kind::Generator,
        Kind::Coroutine,
        Kind::AsyncGenerator,
        Kind::Code,
        Kind::Frame,
        Kind::Traceback,
        Kind::NoneType,
        Kind::Ellipsis,
        Kind::MemberDescriptor,
        Kind::GetSetDescriptor,
        Kind::WrapperDescriptor,
        Kind::MethodWrapper,
        Kind::MethodDescriptor,
        Kind::ClassMethodDescriptor,
        Kind::NotImplementedType,
    ];

    /// The type's own name, as it prints (`<class 'generator'>`).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Function => "function",
            Kind::Method => "method",
            Kind::Builtin => "builtin_function_or_method",
            Kind::Generator => "generator",
            Kind::Coroutine => "coroutine",
            Kind::AsyncGenerator => "async_generator",
            Kind::Code => "code",
            Kind::Frame => "frame",
            Kind::Traceback => "traceback",
            Kind::NoneType => "NoneType",
            Kind::Ellipsis => "ellipsis",
            Kind::MemberDescriptor => "member_descriptor",
            Kind::GetSetDescriptor => "getset_descriptor",
            Kind::WrapperDescriptor => "wrapper_descriptor",
            Kind::MethodWrapper => "method-wrapper",
            Kind::MethodDescriptor => "method_descriptor",
            Kind::ClassMethodDescriptor => "classmethod_descriptor",
            Kind::NotImplementedType => "NotImplementedType",
        }
    }

    /// The type whose own name is `name`.
    pub(crate) fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The names the `types` module has for it: two for some, which are
    /// then one type.
    pub(crate) fn exports(self) -> &'static [&'static str] {
        match self {
            Kind::Function => &["FunctionType", "LambdaType"],
            Kind::Method => &["MethodType"],
            Kind::Builtin => &["BuiltinFunctionType", "BuiltinMethodType"],
            Kind::Generator => &["GeneratorType"],
            Kind::Coroutine => &["CoroutineType"],
            Kind::AsyncGenerator => &["AsyncGeneratorType"],
            Kind::Code => &["CodeType"],
            Kind::Frame => &["FrameType"],
            Kind::Traceback => &["TracebackType"],
            Kind::NoneType => &["NoneType"],
            Kind::Ellipsis => &["EllipsisType"],
            Kind::MemberDescriptor => &["MemberDescriptorType"],
            Kind::GetSetDescriptor => &["GetSetDescriptorType"],
            Kind::WrapperDescriptor => &["WrapperDescriptorType"],
            Kind::MethodWrapper => &["MethodWrapperType"],
            Kind::MethodDescriptor => &["MethodDescriptorType"],
            Kind::ClassMethodDescriptor => &["ClassMethodDescriptorType"],
            Kind::NotImplementedType => &["NotImplementedType"],
        }
    }
}

/// `static`, `inline`, `virtual` and the like.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Specifiers {
    pub typedef: bool,
    pub friend: bool,
    pub static_: bool,
    pub extern_: bool,
    pub inline: bool,
    pub virtual_: bool,
    pub explicit: bool,
    pub constexpr: bool,
    pub consteval: bool,
    pub constinit: bool,
    pub mutable: bool,
    pub thread_local: bool,
}

//! The Core ECMAScript runtime host for `uast-eval`: built-in objects and
//! functions, the members of primitive values, and the prototype-free
//! library the dynamic lowering calls.

mod array_callback_methods;
mod array_methods;
mod builtin_objects;
mod builtins;
mod collection_methods;
mod display;
mod js_host;
mod js_map;
mod js_promise;
mod js_regex;
mod js_set;
mod json;
mod json_parser;
mod methods;
mod promise_methods;
mod regex_methods;
mod set_methods;
mod string_methods;
mod values;

#[cfg(test)]
mod tests;

pub use js_host::JsHost;

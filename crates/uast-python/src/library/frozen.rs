//! Standard library modules written in Python, run like any other module.

/// The source of the frozen module `name`.
pub(crate) fn source(name: &str) -> Option<&'static str> {
    Some(match name {
        "calendar" => include_str!("../../lib/calendar.py"),
        "datetime" => include_str!("../../lib/datetime.py"),
        "doctest" => include_str!("../../lib/doctest.py"),
        "abc" => include_str!("../../lib/abc.py"),
        "collections" => include_str!("../../lib/collections.py"),
        "collections.abc" => include_str!("../../lib/collections_abc.py"),
        "enum" => include_str!("../../lib/enum.py"),
        "fnmatch" => include_str!("../../lib/fnmatch.py"),
        "inspect" => include_str!("../../lib/inspect.py"),
        "io" => include_str!("../../lib/io.py"),
        "marshal" => include_str!("../../lib/marshal.py"),
        "operator" => include_str!("../../lib/operator.py"),
        "random" => include_str!("../../lib/random.py"),
        "tempfile" => include_str!("../../lib/tempfile.py"),
        "urllib" => include_str!("../../lib/urllib.py"),
        "urllib.parse" => include_str!("../../lib/urllib_parse.py"),
        "urllib.request" => include_str!("../../lib/urllib_request.py"),
        "threading" => include_str!("../../lib/threading.py"),
        "typing" => include_str!("../../lib/typing.py"),
        "weakref" => include_str!("../../lib/weakref.py"),
        "typing_extensions" => include_str!("../../lib/typing.py"),
        "functools" => include_str!("../../lib/functools.py"),
        "optparse" => include_str!("../../lib/optparse.py"),
        "pickle" => include_str!("../../lib/pickle.py"),
        "stat" => include_str!("../../lib/stat.py"),
        "uuid" => include_str!("../../lib/uuid.py"),
        _ => return None,
    })
}

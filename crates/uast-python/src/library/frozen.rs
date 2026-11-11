//! Standard library modules written in Python, run like any other module.

/// The source of the frozen module `name`.
pub(crate) fn source(name: &str) -> Option<&'static str> {
    Some(match name {
        "calendar" => include_str!("../../lib/calendar.py"),
        "datetime" => include_str!("../../lib/datetime.py"),
        "doctest" => include_str!("../../lib/doctest.py"),
        "optparse" => include_str!("../../lib/optparse.py"),
        "stat" => include_str!("../../lib/stat.py"),
        _ => return None,
    })
}

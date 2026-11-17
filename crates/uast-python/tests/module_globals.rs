//! A module's globals are its attributes: what a function binds with
//! `global` is what the module's attribute reads afterwards, from outside.
#![cfg(unix)]

use std::path::PathBuf;
use uast_python::ScriptRun;

fn directory(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("uast-python-globals-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::canonicalize(&root).unwrap()
}

#[test]
fn a_global_a_function_rebinds_is_the_modules_attribute() {
    let root = directory("rebound");
    std::fs::write(
        root.join("counter.py"),
        "count = 0\nname = 'start'\n\
         def bump():\n    global count, name\n    count += 1\n    name = 'bumped'\n\
         def forget():\n    global name\n    del name\n",
    )
    .unwrap();
    std::fs::write(
        root.join("main.py"),
        r#"
import counter, mimetypes
from counter import bump
print(counter.count, counter.name)
bump()
counter.bump()
print(counter.count, counter.name, getattr(counter, "count"), vars(counter)["count"])
counter.forget()
print(hasattr(counter, "name"))
# A frozen module: mimetypes.init() sets its global `inited`.
print(mimetypes.inited)
mimetypes.init()
print(mimetypes.inited)
# Set from outside, seen by the module's own functions.
counter.count = 10
bump()
print(counter.count)
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "0 start\n2 bumped 2 2\nFalse\nFalse\nTrue\n11\n"
    );
}

/// A module that assigns `__doc__` or `__name__` reads what it started with
/// until it does, as rcssmin does with its docstring.
#[test]
fn a_module_that_assigns_a_name_it_starts_with_reads_it_first() {
    let root = directory("preset");
    std::fs::write(
        root.join("documented.py"),
        "\"\"\"Caf\\\\xe9.\"\"\"\n\
         if __doc__:\n    __doc__ = __doc__.encode('ascii').decode('unicode_escape')\n\
         was = __name__\n__name__ = was + '!'\n\
         def retitle():\n    global __doc__\n    __doc__ = 'new'\n\
         def place():\n    global __path__\n    __path__ = ['here']\n",
    )
    .unwrap();
    std::fs::write(
        root.join("main.py"),
        "\"\"\"Main.\"\"\"\n\
         import documented\n\
         print(documented.__doc__, documented.was, documented.__name__)\n\
         documented.retitle()\n\
         print(documented.__doc__, hasattr(documented, '__path__'))\n\
         documented.place()\n\
         print(documented.__path__)\n\
         __doc__ = __doc__ + ' Again.'\n\
         print(__doc__)\n",
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    )
    .unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "Caf\u{e9}. documented documented!\nnew False\n['here']\nMain. Again.\n"
    );
}

//! `exec_script` answered by running the Python in-process.
#![cfg(feature = "python")]

use std::path::{Path, PathBuf};
use uast_gn::{PythonScripts, Settings, evaluate};

/// A fresh directory holding `files`.
fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("uast-gn-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (path, contents) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new("/"))).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    std::fs::create_dir_all(root.join("out/Default")).unwrap();
    root
}

const BUILDCONFIG: &str = r#"
set_default_toolchain("//build/toolchain:host")
"#;

const TOOLCHAIN: &str = r#"
toolchain("host") {
  tool("stamp") {
    command = "touch {{output}}"
  }
}
"#;

const SCRIPT: &str = r#"
import argparse, json, os, sys
from helper import double

parser = argparse.ArgumentParser()
parser.add_argument("--count", type=int, default=1)
parser.add_argument("names", nargs="*")
options = parser.parse_args()
if options.count < 0:
    sys.exit("count must not be negative")
print(json.dumps({"count": double(options.count), "names": options.names,
                  "here": os.path.basename(os.getcwd())}))
"#;

#[test]
fn exec_script_runs_python_in_process() {
    let root = tree(
        "python",
        &[
            (".gn", "buildconfig = \"//build/BUILDCONFIG.gn\"\n"),
            ("build/BUILDCONFIG.gn", BUILDCONFIG),
            ("build/toolchain/BUILD.gn", TOOLCHAIN),
            ("build/helper.py", "def double(n):\n    return n * 2\n"),
            ("build/info.py", SCRIPT),
            (
                "BUILD.gn",
                r#"
r = exec_script("//build/info.py", [ "--count", "3", "a", "b" ], "json")
assert(r.count == 6)
assert(r.names == [ "a", "b" ])
assert(r.here == "Default")
group("all") {}
"#,
            ),
        ],
    );
    let result = evaluate(Settings::new(&root, "out/Default"), &mut PythonScripts);
    let _ = std::fs::remove_dir_all(&root);
    result.unwrap();
}

#[test]
fn a_failing_script_is_an_error_naming_it() {
    let root = tree(
        "python-fail",
        &[
            (".gn", "buildconfig = \"//build/BUILDCONFIG.gn\"\n"),
            ("build/BUILDCONFIG.gn", BUILDCONFIG),
            ("build/toolchain/BUILD.gn", TOOLCHAIN),
            ("build/helper.py", "def double(n):\n    return n * 2\n"),
            ("build/info.py", SCRIPT),
            (
                "BUILD.gn",
                "r = exec_script(\"//build/info.py\", [ \"--count=-1\" ], \"json\")\ngroup(\"all\") {}\n",
            ),
        ],
    );
    let result = evaluate(Settings::new(&root, "out/Default"), &mut PythonScripts);
    let _ = std::fs::remove_dir_all(&root);
    let e = result.unwrap_err().to_string();
    assert!(e.contains("info.py"), "{e}");
    assert!(e.contains("count must not be negative"), "{e}");
}

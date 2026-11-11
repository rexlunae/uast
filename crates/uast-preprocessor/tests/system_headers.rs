//! The C library's own headers preprocess to the same tokens as the
//! system C compiler gives with `-E`, when given its predefined macros and
//! include directories.
#![cfg(target_os = "linux")]
use std::{path::Path, process::Command};
use uast_preprocessor::{Config, FileSystem, preprocess};

fn compiler(args: &[&str], input: &str) -> String {
    use std::io::Write;
    let mut child = Command::new("cc")
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("cc");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// The tokens with all whitespace and the `#pragma` lines (which `-E` keeps
/// and the preprocessor carries out) left out.
fn squeezed(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim_start().starts_with("#pragma"))
        .flat_map(|l| l.chars())
        .filter(|c| !c.is_whitespace())
        .collect()
}

#[test]
fn libc_headers_match_the_system_compiler() {
    let mut config = Config::default();
    for line in compiler(&["-dM", "-E", "-xc", "-"], "").lines() {
        if let Some(rest) = line.strip_prefix("#define ") {
            let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
            config.defines.push(format!("{name}={value}"));
        }
    }
    let verbose = compiler(&["-xc", "-E", "-v", "-"], "");
    let mut searching = false;
    for line in verbose.lines() {
        if line.starts_with("#include <...>") {
            searching = true;
        } else if line.starts_with("End of search list") {
            searching = false;
        } else if searching {
            config.system_dirs.push(line.trim().into());
        }
    }
    assert!(!config.system_dirs.is_empty(), "{verbose}");
    let source = "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#include <errno.h>\n\
                  #include <stdint.h>\n#include <limits.h>\n\
                  int main(void) { printf(\"%d %s\\n\", errno, __FILE__); return EXIT_SUCCESS; }\n";
    let dir = std::env::temp_dir().join(format!("uast-preprocessor-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = dir.join("main.c");
    std::fs::write(&main, source).unwrap();
    let ours = preprocess(&main, &config, &mut FileSystem).unwrap();
    let theirs = Command::new("cc")
        .args(["-E", "-P"])
        .arg(&main)
        .output()
        .unwrap();
    assert!(theirs.status.success());
    let (ours, theirs) = (
        squeezed(&ours.text),
        squeezed(&String::from_utf8_lossy(&theirs.stdout)),
    );
    if ours != theirs {
        let at = ours
            .bytes()
            .zip(theirs.bytes())
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        panic!(
            "differs at {at}:\nours:   {}\ntheirs: {}",
            &ours[at.saturating_sub(100)..(at + 100).min(ours.len())],
            &theirs[at.saturating_sub(100)..(at + 100).min(theirs.len())]
        );
    }
    let _ = std::fs::remove_dir_all(Path::new(&dir));
}

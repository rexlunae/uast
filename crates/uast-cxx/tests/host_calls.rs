//! C++ programs that call the C library for their arguments, files,
//! formatted output and `exit` run in the evaluator as the C++ compiler's
//! build of them runs: the same exit status and the same standard output.
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::{fs, process::Command};

use uast_eval::{Descriptor, Descriptors, Host, Interpreter};
use uast_preprocessor::{Config, Files, preprocess};

struct Memory(HashMap<PathBuf, String>);

impl Files for Memory {
    fn read(&mut self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        Ok(self.0.get(path).map(|s| s.as_bytes().to_vec()))
    }
}

/// A host whose standard output is kept, and whose files are the real
/// ones.
struct Captured(Descriptors);

impl Host for Captured {
    fn descriptors(&mut self) -> Option<&mut Descriptors> {
        Some(&mut self.0)
    }
}

/// The exit status and standard output of `source` run in the evaluator
/// with `arguments` after its name.
fn evaluated(source: &str, arguments: &[&str]) -> (i32, Vec<u8>) {
    evaluated_in(source, arguments, None)
}

/// As [`evaluated`], with relative paths opened from `directory` when one
/// is given.
fn evaluated_in(source: &str, arguments: &[&str], directory: Option<&str>) -> (i32, Vec<u8>) {
    let (mut descriptors, out) = Descriptors::captured();
    if let Some(directory) = directory {
        descriptors = descriptors.in_directory(directory);
    }
    let status = run(source, arguments, descriptors);
    let out = out.borrow().clone();
    (status, out)
}

/// The exit status, standard output and standard error of `source` run
/// in the evaluator with `arguments` after its name.
fn evaluated_apart(source: &str, arguments: &[&str]) -> (i32, Vec<u8>, Vec<u8>) {
    let out = Rc::new(RefCell::new(vec![]));
    let error = Rc::new(RefCell::new(vec![]));
    let descriptors = Descriptors::with_standard(
        Descriptor::Empty,
        Descriptor::Captured(out.clone()),
        Descriptor::Captured(error.clone()),
    );
    let status = run(source, arguments, descriptors);
    let (out, error) = (out.borrow().clone(), error.borrow().clone());
    (status, out, error)
}

/// The low byte of the exit status of `source` run in the evaluator with
/// `descriptors` and `arguments` after its name.
fn run(source: &str, arguments: &[&str], descriptors: Descriptors) -> i32 {
    let mut files = Memory(HashMap::from([(
        PathBuf::from("main.cc"),
        source.to_string(),
    )]));
    let config = Config {
        cplusplus: true,
        standard_headers: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    assert!(unit.errors.is_empty(), "{:?}", unit.errors);
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower(&mut sema, "main").unwrap_or_else(|e| panic!("{e}"));
    let program = lowered.program;
    if let Err(errors) = program.check() {
        panic!("{errors:?}");
    }
    let mut interpreter = Interpreter::new(Captured(descriptors));
    let mut all = vec![b"main".to_vec()];
    all.extend(arguments.iter().map(|a| a.as_bytes().to_vec()));
    let status = interpreter
        .run_main(program, &lowered.entry, &all)
        .unwrap_or_else(|e| panic!("{}: {:?}", e.message, e.value));
    (status & 0xff) as i32
}

/// The exit status and standard output of `source` built by the C++
/// compiler and run with `arguments`.
fn compiled(name: &str, source: &str, arguments: &[&str]) -> (i32, Vec<u8>) {
    compiled_in(name, source, arguments, None)
}

/// As [`compiled`], run from `directory` when one is given.
fn compiled_in(
    name: &str,
    source: &str,
    arguments: &[&str],
    directory: Option<&str>,
) -> (i32, Vec<u8>) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-cxx-host-calls")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.cc"), source).unwrap();
    let built = Command::new("c++")
        .args(["-std=c++17", "main.cc", "-o", "main"])
        .current_dir(&dir)
        .output()
        .expect("c++ runs");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let mut command = Command::new(dir.join("main"));
    command.args(arguments);
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    let ran = command.output().unwrap();
    (ran.status.code().expect("an exit status"), ran.stdout)
}

/// The exit status, standard output and standard error of `source`
/// built by the C++ compiler and run with `arguments`.
fn compiled_apart(name: &str, source: &str, arguments: &[&str]) -> (i32, Vec<u8>, Vec<u8>) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-cxx-host-calls")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.cc"), source).unwrap();
    let built = Command::new("c++")
        .args(["-std=c++17", "main.cc", "-o", "main"])
        .current_dir(&dir)
        .output()
        .expect("c++ runs");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("main"))
        .args(arguments)
        .output()
        .unwrap();
    (
        ran.status.code().expect("an exit status"),
        ran.stdout,
        ran.stderr,
    )
}

/// A directory of its own for one run's files.
fn scratch(name: &str) -> String {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("uast-cxx-host-files")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir.to_str().unwrap().to_string()
}

const LIBC: &str = r#"
extern "C" {
int printf(const char*, ...);
int snprintf(char*, unsigned long, const char*, ...);
int puts(const char*);
int open(const char*, int, ...);
long read(int, void*, unsigned long);
long write(int, const void*, unsigned long);
int close(int);
void exit(int);
int* __errno_location();
unsigned long strlen(const char*);
}
"#;

#[test]
fn arguments_files_output_and_exit_are_the_c_library_s() {
    let source = format!(
        "{LIBC}{}",
        r#"
int main(int argc, char** argv) {
    printf("%d args, first %s, %5.2f|%-4s|%x|%c\n", argc, argv[1], 3.14159, "ab", 255, 'z');
    char path[256];
    snprintf(path, sizeof path, "%s/out.txt", argv[1]);
    int fd = open(path, 01 | 0100 | 01000, 0644);
    if (fd < 0) return 10;
    const char* text = "hello, file\n";
    if (write(fd, text, strlen(text)) != (long)strlen(text)) return 11;
    close(fd);
    fd = open(path, 0);
    char buffer[64] = {};
    long n = read(fd, buffer, sizeof buffer - 1);
    close(fd);
    printf("read %ld: %s", n, buffer);
    int missing = open("/nonexistent/uast/file", 0);
    printf("missing %d errno %d\n", missing, *__errno_location());
    puts("done");
    if (argc > 2) exit(argc * 10 + 3);
    return 7;
}
"#
    );
    for (name, extra) in [("returns", vec![]), ("exits", vec!["x"])] {
        let dir_c = scratch(&format!("{name}-compiled"));
        let dir_e = scratch(&format!("{name}-evaluated"));
        let mut args_c = vec![dir_c.as_str()];
        args_c.extend(&extra);
        let mut args_e = vec![dir_e.as_str()];
        args_e.extend(&extra);
        let (status_c, out_c) = compiled(name, &source, &args_c);
        let (status_e, out_e) = evaluated(&source, &args_e);
        assert_eq!(status_e, status_c, "{name}: status");
        // The outputs name their own directories.
        let out_c = String::from_utf8(out_c).unwrap().replace(&dir_c, "DIR");
        let out_e = String::from_utf8(out_e).unwrap().replace(&dir_e, "DIR");
        assert_eq!(out_e, out_c, "{name}: output");
    }
}

#[test]
fn a_relative_path_is_opened_from_the_program_s_own_directory() {
    let source = format!(
        "{LIBC}{}",
        r#"
int main(int argc, char** argv) {
    int fd = open("in.txt", 0);
    if (fd < 0) return 10;
    char buffer[64] = {};
    long n = read(fd, buffer, sizeof buffer - 1);
    close(fd);
    fd = open("out.txt", 01 | 0100 | 01000, 0644);
    if (fd < 0) return 11;
    write(fd, buffer, n);
    close(fd);
    // An empty path is no file, not the directory.
    if (open("", 0) >= 0 || *__errno_location() != 2) return 12;
    printf("copied %ld\n", n);
    return 0;
}
"#
    );
    for (name, compiled_run) in [("relative-compiled", true), ("relative-evaluated", false)] {
        let dir = scratch(name);
        fs::write(Path::new(&dir).join("in.txt"), "from its directory\n").unwrap();
        let (status, out) = if compiled_run {
            compiled_in("relative", &source, &[], Some(&dir))
        } else {
            evaluated_in(&source, &[], Some(&dir))
        };
        assert_eq!((status, out), (0, b"copied 19\n".to_vec()), "{name}");
        assert_eq!(
            fs::read_to_string(Path::new(&dir).join("out.txt")).unwrap(),
            "from its directory\n",
            "{name}"
        );
    }
}

#[test]
fn precision_bounds_strings_and_read_only_opens_never_write() {
    let source = format!(
        "{LIBC}{}",
        r#"
int main(int argc, char** argv) {
    char unterminated[3] = {'a', 'b', 'c'};
    printf("[%.3s] [%.2s] [%.9s]\n", unterminated, "xyz", "short");
    char path[256];
    snprintf(path, sizeof path, "%s/made.txt", argv[1]);
    // O_RDONLY | O_CREAT makes the file and opens it for reading.
    int fd = open(path, 0100, 0644);
    if (fd < 0) return 10;
    char buffer[4];
    printf("read %ld\n", read(fd, buffer, sizeof buffer));
    close(fd);
    // O_RDONLY | O_APPEND opens for reading only: a write fails.
    fd = open(path, 02000);
    if (fd < 0) return 11;
    printf("write %ld\n", write(fd, "x", 1));
    close(fd);
    return argc;
}
"#
    );
    let dir_c = scratch("read-only-compiled");
    let dir_e = scratch("read-only-evaluated");
    let (status_c, out_c) = compiled("read_only", &source, &[dir_c.as_str()]);
    let (status_e, out_e) = evaluated(&source, &[dir_e.as_str()]);
    assert_eq!(status_e, status_c);
    assert_eq!(
        String::from_utf8(out_e).unwrap(),
        String::from_utf8(out_c).unwrap()
    );
}

#[test]
fn each_run_has_its_own_arguments() {
    let source = format!(
        "{LIBC}{}",
        r#"
int main(int argc, char** argv) { return argc * 10 + (int)strlen(argv[argc - 1]); }
"#
    );
    let mut files = Memory(HashMap::from([(PathBuf::from("main.cc"), source)]));
    let config = Config {
        cplusplus: true,
        ..Default::default()
    };
    let unit = uast_cxx::parse(&preprocess(Path::new("main.cc"), &config, &mut files).unwrap());
    let mut sema = uast_cxx::sema::Sema::new(unit);
    let lowered = uast_cxx::lower::lower(&mut sema, "main").unwrap_or_else(|e| panic!("{e}"));
    let (descriptors, _) = Descriptors::captured();
    let mut interpreter = Interpreter::new(Captured(descriptors));
    let first = interpreter
        .run_main(
            lowered.program.clone(),
            &lowered.entry,
            &[b"main".to_vec(), b"abc".to_vec()],
        )
        .unwrap_or_else(|e| panic!("{}", e.message));
    let second = interpreter
        .run_main(lowered.program, &lowered.entry, &[b"main".to_vec()])
        .unwrap_or_else(|e| panic!("{}", e.message));
    assert_eq!((first, second), (23, 14));
}

#[test]
fn a_refused_read_only_truncation_leaves_the_file() {
    let source = format!(
        "{LIBC}{}",
        r#"
int main(int argc, char** argv) {
    char path[256];
    snprintf(path, sizeof path, "%s/kept.txt", argv[1]);
    int fd = open(path, 01 | 0100 | 01000, 0200);
    if (fd < 0) return 10;
    write(fd, "kept", 4);
    close(fd);
    // O_RDONLY | O_TRUNC on a file its owner may only write: refused
    // without truncating, unless the user may read anything.
    fd = open(path, 01000);
    printf("opened %d errno %d\n", fd >= 0, fd >= 0 ? 0 : *__errno_location());
    if (fd >= 0) close(fd);
    fd = open(path, 01 | 02000);
    long n = write(fd, "", 0);
    close(fd);
    return (int)n + argc;
}
"#
    );
    let dir_c = scratch("truncation-compiled");
    let dir_e = scratch("truncation-evaluated");
    let (status_c, out_c) = compiled("truncation", &source, &[dir_c.as_str()]);
    let (status_e, out_e) = evaluated(&source, &[dir_e.as_str()]);
    assert_eq!(status_e, status_c);
    assert_eq!(
        String::from_utf8(out_e).unwrap(),
        String::from_utf8(out_c).unwrap()
    );
    // The file holds what the compiled run's does, read once its owner
    // may read it.
    let kept = |dir: &str| {
        let path = Path::new(dir).join("kept.txt");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        }
        fs::read(path).unwrap()
    };
    let (kept_c, kept_e) = (kept(&dir_c), kept(&dir_e));
    assert_eq!(kept_e, kept_c);
}

/// The standard library's streams (spec 0006 tranche 5) over the C
/// library: `cout` and `cerr` write descriptors 1 and 2, an `ofstream`
/// creates, truncates and appends to a file, and an `ifstream` reads it
/// back, line by line and word by word, as g++'s build does.
#[test]
fn file_and_standard_streams_are_the_c_library_s() {
    let source = r#"
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>
int main(int argc, char** argv) {
    std::string path = std::string(argv[1]) + "/out.txt";
    {
        std::ofstream out(path);
        if (!out.is_open()) return 10;
        out << "first " << 1 << "\n" << "second " << 2.5 << std::endl;
    }
    {
        std::ofstream more(path, std::ios_base::app);
        more << "third " << -3 << '\n';
    }
    std::ifstream in(path);
    if (!in) return 11;
    std::string line;
    int lines = 0;
    while (std::getline(in, line)) {
        std::cout << lines << ": " << line << std::endl;
        lines++;
    }
    std::ifstream words(path);
    std::string word;
    int count = 0;
    while (words >> word) count++;
    std::ifstream missing(std::string(argv[1]) + "/none.txt");
    if (missing.is_open()) return 12;
    std::stringstream all;
    std::ifstream again(path);
    all << again.rdbuf();
    std::cerr << "not on standard output\n";
    std::cout << "words " << count << ", bytes " << all.str().size() << "\n";
    return lines;
}
"#;
    let dir_c = scratch("streams-compiled");
    let dir_e = scratch("streams-evaluated");
    let (status_c, out_c, error_c) = compiled_apart("streams", source, &[&dir_c]);
    let (status_e, out_e, error_e) = evaluated_apart(source, &[&dir_e]);
    assert_eq!(
        (status_e, String::from_utf8(out_e).unwrap()),
        (status_c, String::from_utf8(out_c).unwrap())
    );
    assert_eq!(
        String::from_utf8(error_e).unwrap(),
        String::from_utf8(error_c).unwrap()
    );
    assert_eq!(
        fs::read_to_string(Path::new(&dir_e).join("out.txt")).unwrap(),
        fs::read_to_string(Path::new(&dir_c).join("out.txt")).unwrap()
    );
}

/// File streams opened, reopened and opened for update as the C++
/// library's are: `in | out` keeps what the file holds, `open` on a
/// stream already open fails and keeps its file, and an input stream
/// reopened after a partial or a failed read reads the new file from
/// its start. A large file is copied through `rdbuf()` in time near
/// linear in its size.
#[test]
fn file_streams_reopen_and_update_as_the_library_does() {
    let source = r##"
#include <fstream>
#include <iostream>
#include <sstream>
#include <string>
int main(int argc, char** argv) {
    std::string dir = argv[1];
    { std::ofstream a(dir + "/update.txt"); a << "abcdef"; }
    { std::ofstream u(dir + "/update.txt", std::ios::in | std::ios::out); u << "X"; }
    { std::ofstream b(dir + "/backup.txt"); b << "keep"; }
    {
        std::ofstream current(dir + "/current.txt");
        current.open(dir + "/backup.txt");
        std::cout << "second open failed " << current.fail() << "\n";
        current.write("c", 1);
    }
    { std::ofstream t(dir + "/two.txt"); t << "cd"; }
    std::ifstream in(dir + "/update.txt");
    int first = in.get();
    in.close();
    in.open(dir + "/two.txt");
    int reopened = in.get();
    std::string word;
    while (in >> word) {}
    in.close();
    in.open(dir + "/update.txt");
    std::cout << (char)first << (char)reopened << " " << in.good() << (char)in.get() << "\n";
    {
        std::ofstream none;
        none.write("x", 0);
        none << "" << std::string();
        std::cout << "empty " << none.fail() << "\n";
        std::istringstream nothing("");
        std::ostringstream into;
        into << nothing.rdbuf();
        std::cout << "copied nothing " << into.fail() << "\n";
        none << "lost";
        std::cout << "unopened " << none.fail() << "\n";
        std::ifstream twice(dir + "/two.txt");
        twice.open(dir + "/update.txt");
        int after = twice.get();
        std::string kept = "kept";
        twice >> kept;
        std::getline(twice, kept);
        std::cout << "after " << after << " " << kept << " " << twice.fail() << "\n";
    }
    {
        std::ofstream big(dir + "/big.txt");
        std::string line(99, 'x');
        for (int i = 0; i < 2000; i++) big << line << "\n";
    }
    std::ifstream big(dir + "/big.txt");
    std::stringstream copy;
    copy << big.rdbuf();
    std::string all = copy.str();
    std::istringstream lines(all);
    std::string line;
    int count = 0;
    while (std::getline(lines, line)) count++;
    std::cout << all.size() << " " << count << "\n";
    return 0;
}
"##;
    let mut runs = vec![];
    for name in ["reopen-compiled", "reopen-evaluated"] {
        let dir = scratch(name);
        let (status, out, error) = if name == "reopen-compiled" {
            compiled_apart("reopen", source, &[&dir])
        } else {
            evaluated_apart(source, &[&dir])
        };
        let read = |file: &str| fs::read_to_string(Path::new(&dir).join(file)).unwrap();
        runs.push((
            status,
            String::from_utf8(out).unwrap(),
            String::from_utf8(error).unwrap(),
            read("update.txt"),
            read("backup.txt"),
            read("current.txt"),
        ));
    }
    assert_eq!(runs[1], runs[0]);
    assert_eq!(runs[1].3, "Xbcdef");
}

/// A host tool shaped as Chromium's protobuf-javascript
/// `generate-version-header` is: it reads a `package.json` whole through
/// an `ifstream`, finds its version with a `std::regex`, writes a header
/// through an `ofstream` and says so on `std::cout`; on a missing file it
/// writes to `std::cerr` and exits. Both runs are as g++'s build's.
#[test]
fn a_version_header_host_tool_runs_as_its_build_does() {
    let source = r##"
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <regex>
#include <sstream>
#include <string>

std::string ReadPackageVersion(const std::string& path) {
  std::ifstream file(path);
  if (!file.is_open()) {
    std::cerr << "Error: Could not open " << path << std::endl;
    exit(1);
  }
  std::stringstream buffer;
  buffer << file.rdbuf();
  std::string content = buffer.str();
  std::regex version_regex(R"#("version"\s*:\s*"([^"]+)")#");
  std::smatch match;
  if (std::regex_search(content, match, version_regex)) {
    return match[1].str();
  }
  std::cerr << "Error: Could not find version in " << path << std::endl;
  exit(1);
}

void WriteHeader(const std::string& path, const std::string& version) {
  std::ofstream file(path);
  if (!file.is_open()) {
    std::cerr << "Error: Could not write to " << path << std::endl;
    exit(1);
  }
  file << "#ifndef VERSION_H_\n"
       << "#define VERSION_H_\n"
       << "const char* const kVersion = \"" << version << "\";\n"
       << "#endif\n";
}

int main(int argc, char* argv[]) {
  if (argc != 3) {
    std::cerr << "Usage: " << argv[0] << " <package_json> <header>" << std::endl;
    return 1;
  }
  std::string package = argv[1];
  std::string header = argv[2];
  std::string version = ReadPackageVersion(package);
  WriteHeader(header, version);
  std::cout << "Generated " << header << " with version " << version << std::endl;
  return 0;
}
"##;
    let package = "{\n  \"name\": \"google-protobuf\",\n  \"version\": \"4.0.0-rc.2\",\n  \"main\": \"x.js\"\n}\n";
    let mut runs = vec![];
    for name in ["tool-compiled", "tool-evaluated"] {
        let dir = scratch(name);
        fs::write(Path::new(&dir).join("package.json"), package).unwrap();
        let json = format!("{dir}/package.json");
        let header = format!("{dir}/version.h");
        let missing = format!("{dir}/none.json");
        let (ok, failed) = if name == "tool-compiled" {
            (
                compiled_apart("tool", source, &[&json, &header]),
                compiled_apart("tool", source, &[&missing, &header]),
            )
        } else {
            (
                evaluated_apart(source, &[&json, &header]),
                evaluated_apart(source, &[&missing, &header]),
            )
        };
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap().replace(&dir, "DIR");
        runs.push((
            (ok.0, text(ok.1), text(ok.2)),
            (failed.0, text(failed.1), text(failed.2)),
            fs::read_to_string(Path::new(&dir).join("version.h")).unwrap(),
        ));
    }
    assert_eq!(runs[1], runs[0]);
    assert!(runs[1].2.contains("\"4.0.0-rc.2\""), "{}", runs[1].2);
}

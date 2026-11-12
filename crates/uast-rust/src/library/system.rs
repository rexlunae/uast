use std::io;
use std::path::{Path, PathBuf};

/// A program for the [`System`] to run.
#[derive(Debug, Clone, Default)]
pub struct Run {
    pub program: String,
    pub args: Vec<String>,
    /// The whole environment it runs with.
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
    pub stdin: Option<Vec<u8>>,
}

/// How a program the [`System`] ran ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ran {
    /// Its exit status; `None` when a signal ended it.
    pub status: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// What `std::fs::metadata` says of a path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metadata {
    pub is_dir: bool,
    pub is_file: bool,
    pub is_symlink: bool,
    pub len: u64,
    /// When it last changed, in seconds and nanoseconds since 1970.
    pub modified: (u64, u32),
    pub readonly: bool,
}

/// The machine a Rust program run in-process reads and changes: its files
/// and the programs it starts. Every path is absolute. The program's own
/// environment and working directory are the [`RustHost`]'s
/// (crate::RustHost), not the machine's.
pub trait System {
    fn read(&mut self, path: &Path) -> io::Result<Vec<u8>>;
    fn write(&mut self, path: &Path, contents: &[u8], append: bool) -> io::Result<()>;
    fn create_dir(&mut self, path: &Path, all: bool) -> io::Result<()>;
    fn remove_file(&mut self, path: &Path) -> io::Result<()>;
    fn remove_dir(&mut self, path: &Path, all: bool) -> io::Result<()>;
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()>;
    fn copy(&mut self, from: &Path, to: &Path) -> io::Result<u64>;
    fn metadata(&mut self, path: &Path, follow: bool) -> io::Result<Metadata>;
    fn read_dir(&mut self, path: &Path) -> io::Result<Vec<String>>;
    fn canonicalize(&mut self, path: &Path) -> io::Result<PathBuf>;
    fn read_link(&mut self, path: &Path) -> io::Result<PathBuf>;
    /// Runs a program to its end.
    fn run(&mut self, run: &Run) -> io::Result<Ran>;
}

/// The machine itself.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealSystem;

impl System for RealSystem {
    fn read(&mut self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }
    fn write(&mut self, path: &Path, contents: &[u8], append: bool) -> io::Result<()> {
        if append {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(path)?;
            file.write_all(contents)
        } else {
            // A new file in place of the old, never written through a
            // link the old one shares with another.
            if std::fs::symlink_metadata(path).is_ok() {
                std::fs::remove_file(path)?;
            }
            std::fs::write(path, contents)
        }
    }
    fn create_dir(&mut self, path: &Path, all: bool) -> io::Result<()> {
        if all {
            std::fs::create_dir_all(path)
        } else {
            std::fs::create_dir(path)
        }
    }
    fn remove_file(&mut self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }
    fn remove_dir(&mut self, path: &Path, all: bool) -> io::Result<()> {
        if all {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_dir(path)
        }
    }
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }
    fn copy(&mut self, from: &Path, to: &Path) -> io::Result<u64> {
        let contents = std::fs::read(from)?;
        self.write(to, &contents, false)?;
        Ok(contents.len() as u64)
    }
    fn metadata(&mut self, path: &Path, follow: bool) -> io::Result<Metadata> {
        let m = if follow {
            std::fs::metadata(path)?
        } else {
            std::fs::symlink_metadata(path)?
        };
        let modified = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| (d.as_secs(), d.subsec_nanos()))
            .unwrap_or_default();
        Ok(Metadata {
            is_dir: m.is_dir(),
            is_file: m.is_file(),
            is_symlink: m.file_type().is_symlink(),
            len: m.len(),
            modified,
            readonly: m.permissions().readonly(),
        })
    }
    fn read_dir(&mut self, path: &Path) -> io::Result<Vec<String>> {
        let mut names = vec![];
        for entry in std::fs::read_dir(path)? {
            names.push(entry?.file_name().to_string_lossy().into_owned());
        }
        names.sort();
        Ok(names)
    }
    fn canonicalize(&mut self, path: &Path) -> io::Result<PathBuf> {
        std::fs::canonicalize(path)
    }
    fn read_link(&mut self, path: &Path) -> io::Result<PathBuf> {
        std::fs::read_link(path)
    }
    fn run(&mut self, run: &Run) -> io::Result<Ran> {
        use std::io::Write;
        let mut command = std::process::Command::new(&run.program);
        command
            .args(&run.args)
            .env_clear()
            .envs(run.env.iter().cloned())
            .current_dir(&run.cwd)
            .stdin(if run.stdin.is_some() {
                std::process::Stdio::piped()
            } else {
                std::process::Stdio::null()
            })
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = command.spawn()?;
        if let (Some(input), Some(mut stdin)) = (&run.stdin, child.stdin.take()) {
            stdin.write_all(input)?;
        }
        let output = child.wait_with_output()?;
        Ok(Ran {
            status: output.status.code(),
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }
}

use crate::library::{Environment, RunRequest, RunResult};
use std::io::{self, Write};
use std::time::{SystemTime, UNIX_EPOCH};

/// The machine the program runs on.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealEnvironment;

impl Environment for RealEnvironment {
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }
    fn write(&mut self, path: &str, contents: &[u8], append: bool) -> io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(path)?;
        file.write_all(contents)
    }
    fn exists(&mut self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }
    fn is_dir(&mut self, path: &str) -> bool {
        std::path::Path::new(path).is_dir()
    }
    fn is_executable(&mut self, path: &str) -> bool {
        executable(path)
    }
    fn list_dir(&mut self, path: &str) -> io::Result<Vec<String>> {
        let mut names = vec![];
        for entry in std::fs::read_dir(path)? {
            names.push(entry?.file_name().to_string_lossy().into_owned());
        }
        names.sort();
        Ok(names)
    }
    fn make_dir(&mut self, path: &str) -> io::Result<()> {
        std::fs::create_dir(path)
    }
    fn remove(&mut self, path: &str) -> io::Result<()> {
        std::fs::remove_file(path)
    }
    fn remove_dir(&mut self, path: &str) -> io::Result<()> {
        std::fs::remove_dir(path)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()> {
        std::fs::rename(from, to)
    }
    fn modified(&mut self, path: &str) -> io::Result<f64> {
        let time = std::fs::metadata(path)?.modified()?;
        Ok(time
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0))
    }
    fn variables(&mut self) -> Vec<(String, String)> {
        let mut all: Vec<_> = std::env::vars().collect();
        all.sort();
        all
    }
    fn current_dir(&mut self) -> String {
        std::env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "/".into())
    }
    fn set_current_dir(&mut self, path: &str) -> io::Result<()> {
        std::env::set_current_dir(path)
    }
    fn now(&mut self) -> f64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    }
    fn cpu_count(&mut self) -> usize {
        std::thread::available_parallelism().map_or(1, |n| n.get())
    }
    fn run(&mut self, request: &RunRequest) -> io::Result<RunResult> {
        use std::process::{Command, Stdio};
        let Some((program, arguments)) = request.argv.split_first() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "no program to run",
            ));
        };
        let mut command = Command::new(program);
        command
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(cwd) = &request.cwd {
            command.current_dir(cwd);
        }
        if let Some(variables) = &request.variables {
            command
                .env_clear()
                .envs(variables.iter().map(|(k, v)| (k, v)));
        }
        let mut child = command.spawn()?;
        // Input is written from another thread, so that a program writing
        // much output before reading all its input cannot block on us.
        let stdin = child.stdin.take();
        let input = request.input.clone().unwrap_or_default();
        let writer = std::thread::spawn(move || match stdin {
            Some(mut stdin) => stdin.write_all(&input),
            None => Ok(()),
        });
        let output = child.wait_with_output()?;
        match writer.join() {
            Ok(Err(e)) if e.kind() != io::ErrorKind::BrokenPipe => return Err(e),
            _ => {}
        }
        let status = output
            .status
            .code()
            .unwrap_or_else(|| signal(&output.status));
        Ok(RunResult {
            status,
            stdout: output.stdout,
            stderr: output.stderr,
        })
    }
    fn output(&mut self, error: bool, text: &str) {
        if error {
            let _ = io::stderr().write_all(text.as_bytes());
        } else {
            let _ = io::stdout().write_all(text.as_bytes());
        }
    }
}

/// Minus the signal that ended a process.
#[cfg(unix)]
fn signal(status: &std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    -status.signal().unwrap_or(1)
}

#[cfg(not(unix))]
fn signal(_: &std::process::ExitStatus) -> i32 {
    -1
}

#[cfg(unix)]
fn executable(path: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(path: &str) -> bool {
    std::path::Path::new(path).is_file()
}

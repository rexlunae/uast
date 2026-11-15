use crate::library::{Environment, FileStatus, InputWanted, RunRequest, RunResult};
use std::io::{self, Write};
use std::time::{SystemTime, UNIX_EPOCH};

/// The machine the program runs on.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealEnvironment;

impl Environment for RealEnvironment {
    fn native_libraries(&self) -> bool {
        true
    }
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
    fn write_own(
        &mut self,
        path: &str,
        contents: &[u8],
        append: bool,
        made: Option<(u64, u64)>,
    ) -> io::Result<()> {
        // Opened without emptying it, then checked to be the file at the
        // path itself (not one a link there leads to) and the file the
        // program made (not one put in its place), before anything is
        // changed.
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .append(append)
            .open(path)?;
        let named = std::fs::symlink_metadata(path)?;
        if named.file_type().is_symlink() {
            return Err(io::Error::other(format!("{path} has become a link")));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let opened = file.metadata()?;
            let identity = (opened.dev(), opened.ino());
            if identity != (named.dev(), named.ino()) || made.is_some_and(|made| made != identity) {
                return Err(io::Error::other(format!("{path} was replaced")));
            }
        }
        #[cfg(not(unix))]
        let _ = made;
        if !append {
            file.set_len(0)?;
        }
        file.write_all(contents)
    }
    fn create_new(&mut self, path: &str) -> io::Result<Option<(u64, u64)>> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let made = file.metadata()?;
            Ok(Some((made.dev(), made.ino())))
        }
        #[cfg(not(unix))]
        {
            drop(file);
            Ok(None)
        }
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
    fn mode(&mut self, path: &str) -> io::Result<u32> {
        file_mode(path)
    }
    fn access(&mut self, path: &str, mode: u32, follow: bool, effective: bool) -> bool {
        may_access(path, mode, follow, effective)
    }
    fn is_link(&mut self, path: &str) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
    }
    fn read_link(&mut self, path: &str) -> io::Result<String> {
        Ok(std::fs::read_link(path)?.to_string_lossy().into_owned())
    }
    fn symlink(&mut self, target: &str, path: &str) -> io::Result<()> {
        make_link(target, path)
    }
    fn copy_mode(&mut self, from: &str, to: &str) -> io::Result<()> {
        std::fs::set_permissions(to, std::fs::metadata(from)?.permissions())
    }
    fn set_mode(&mut self, path: &str, mode: u32) -> io::Result<()> {
        set_file_mode(path, mode)
    }
    fn copy_times(&mut self, from: &str, to: &str) -> io::Result<()> {
        let modified = std::fs::metadata(from)?.modified()?;
        // Setting times needs ownership, not any access to the contents:
        // open the file however its permissions allow (a directory, or a
        // file that cannot be written, only to read).
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(to)
            .or_else(|_| std::fs::File::open(to))?;
        file.set_modified(modified)
    }
    fn create_file(&mut self, path: &str, mode: u32, exclusive: bool) -> io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true);
        if exclusive {
            options.create_new(true);
        } else {
            options.create(true);
        }
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, mode);
        #[cfg(not(unix))]
        let _ = mode;
        options.open(path).map(|_| ())
    }
    fn set_times(&mut self, path: &str, accessed: f64, modified: f64) -> io::Result<()> {
        // A time that is not a number or is out of range is refused, not
        // a panic.
        let at = |t: f64| {
            let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "time out of range");
            let span = std::time::Duration::try_from_secs_f64(t.abs()).map_err(|_| invalid())?;
            if t >= 0.0 {
                std::time::UNIX_EPOCH.checked_add(span)
            } else {
                std::time::UNIX_EPOCH.checked_sub(span)
            }
            .ok_or_else(invalid)
        };
        let (accessed, modified) = (at(accessed)?, at(modified)?);
        // As for `copy_times`: open the file however its permissions allow.
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .or_else(|_| std::fs::File::open(path))?;
        file.set_times(
            std::fs::FileTimes::new()
                .set_accessed(accessed)
                .set_modified(modified),
        )
    }
    fn set_times_ns(&mut self, path: &str, accessed: i128, modified: i128) -> io::Result<()> {
        let at = |t: i128| {
            let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "time out of range");
            // Whole seconds and the nanoseconds over, so that the span
            // reaches as far as a Duration does, not only u64 nanoseconds.
            let magnitude = t.unsigned_abs();
            let seconds = u64::try_from(magnitude / 1_000_000_000).map_err(|_| invalid())?;
            let span = std::time::Duration::new(seconds, (magnitude % 1_000_000_000) as u32);
            if t >= 0 {
                std::time::UNIX_EPOCH.checked_add(span)
            } else {
                std::time::UNIX_EPOCH.checked_sub(span)
            }
            .ok_or_else(invalid)
        };
        let (accessed, modified) = (at(accessed)?, at(modified)?);
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .or_else(|_| std::fs::File::open(path))?;
        file.set_times(
            std::fs::FileTimes::new()
                .set_accessed(accessed)
                .set_modified(modified),
        )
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
    fn status(&mut self, path: &str) -> io::Result<FileStatus> {
        let meta = std::fs::metadata(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let at = |s: i64, ns: i64| s as f64 + ns as f64 / 1e9;
            let exact = |s: i64, ns: i64| i128::from(s) * 1_000_000_000 + i128::from(ns);
            // Every time, in seconds and in nanoseconds, from the one
            // reading of it, so that the two agree, before the epoch too.
            Ok(FileStatus {
                size: meta.size(),
                accessed: at(meta.atime(), meta.atime_nsec()),
                modified: at(meta.mtime(), meta.mtime_nsec()),
                changed: at(meta.ctime(), meta.ctime_nsec()),
                identity: Some((meta.dev(), meta.ino())),
                nanoseconds: Some((
                    exact(meta.atime(), meta.atime_nsec()),
                    exact(meta.mtime(), meta.mtime_nsec()),
                    exact(meta.ctime(), meta.ctime_nsec()),
                )),
            })
        }
        #[cfg(not(unix))]
        let seconds = |t: io::Result<SystemTime>| {
            t.ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0.0, |d| d.as_secs_f64())
        };
        #[cfg(not(unix))]
        let modified = seconds(meta.modified());
        #[cfg(not(unix))]
        Ok(FileStatus {
            size: meta.len(),
            accessed: seconds(meta.accessed()),
            modified,
            changed: modified,
            identity: None,
            nanoseconds: None,
        })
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
        // A program named without a directory is found here, on the PATH
        // it is given. Rust's standard library runs a program looked up on
        // a PATH it was handed by fork() rather than posix_spawn(), and
        // forking a large process that runs many threads stops them all
        // (glibc holds every malloc arena across fork; the page tables are
        // copied and every page made copy-on-write): with sixteen platforms'
        // builds evaluating at once, each pkg-config call held them all.
        let found = find_program(
            program,
            request.variables.as_deref(),
            request.cwd.as_deref(),
        )?;
        let mut command = Command::new(&found);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.arg0(program);
        }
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
        self.output_bytes(error, text.as_bytes());
    }
    fn output_bytes(&mut self, error: bool, bytes: &[u8]) {
        if error {
            let _ = io::stderr().write_all(bytes);
        } else {
            let _ = io::stdout().write_all(bytes);
        }
    }
    fn input(&mut self, wanted: InputWanted) -> Vec<u8> {
        use std::io::{BufRead, Read};
        let mut read = Vec::new();
        let mut stdin = io::stdin().lock();
        let _ = match wanted {
            InputWanted::Line => stdin.read_until(b'\n', &mut read),
            InputWanted::Bytes(n) => (&mut stdin).take(n as u64).read_to_end(&mut read),
            InputWanted::All => stdin.read_to_end(&mut read),
        };
        read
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

#[cfg(unix)]
fn make_link(target: &str, path: &str) -> io::Result<()> {
    std::os::unix::fs::symlink(target, path)
}

#[cfg(not(unix))]
fn make_link(_: &str, _: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "symbolic links are not made here",
    ))
}

#[cfg(unix)]
fn file_mode(path: &str) -> io::Result<u32> {
    use std::os::unix::fs::MetadataExt;
    Ok(std::fs::metadata(path)?.mode())
}

#[cfg(unix)]
fn set_file_mode(path: &str, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o7777))
}

/// Where permissions are only read-only or not, as on Windows, the owner's
/// write bit (`S_IWRITE`) is the one that counts, as in CPython.
#[cfg(not(unix))]
fn set_file_mode(path: &str, mode: u32) -> io::Result<()> {
    let mut permissions = std::fs::metadata(path)?.permissions();
    permissions.set_readonly(mode & 0o200 == 0);
    std::fs::set_permissions(path, permissions)
}

#[cfg(not(unix))]
fn file_mode(path: &str) -> io::Result<u32> {
    let metadata = std::fs::metadata(path)?;
    Ok(if metadata.is_dir() {
        0o040755
    } else {
        0o100644
    })
}

/// What `faccessat(2)` answers for the calling process, with the user and
/// group classes it belongs to.
#[cfg(unix)]
fn may_access(path: &str, mode: u32, follow: bool, effective: bool) -> bool {
    let Ok(c) = std::ffi::CString::new(path) else {
        return false;
    };
    let mut flags = 0;
    if !follow {
        flags |= libc::AT_SYMLINK_NOFOLLOW;
    }
    if effective {
        flags |= libc::AT_EACCESS;
    }
    // SAFETY: `c` is a NUL-terminated path that outlives the call.
    unsafe { libc::faccessat(libc::AT_FDCWD, c.as_ptr(), mode as libc::c_int, flags) == 0 }
}

#[cfg(not(unix))]
fn may_access(path: &str, mode: u32, _follow: bool, _effective: bool) -> bool {
    let p = std::path::Path::new(path);
    p.exists() && (mode & 2 == 0 || std::fs::metadata(p).is_ok_and(|m| !m.permissions().readonly()))
}

/// Where `program` is: itself when it names a directory (`./x`, `/bin/sh`),
/// otherwise the first executable file of that name on the `PATH` among
/// `variables` (the process's own when there are none), an empty entry
/// naming `cwd`. Not found is an error, as running it would be.
fn find_program(
    program: &str,
    variables: Option<&[(String, String)]>,
    cwd: Option<&str>,
) -> io::Result<std::path::PathBuf> {
    if program.contains('/') || cfg!(not(unix)) {
        return Ok(program.into());
    }
    let path = match variables {
        Some(variables) => variables
            .iter()
            .find(|(name, _)| name == "PATH")
            .map(|(_, value)| value.clone()),
        None => std::env::var("PATH").ok(),
    }
    .unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".to_string());
    for dir in path.split(':') {
        let dir = if dir.is_empty() {
            cwd.unwrap_or(".")
        } else {
            dir
        };
        let candidate = std::path::Path::new(dir).join(program);
        if is_executable(&candidate) {
            return Ok(candidate);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("{program}: not found on PATH"),
    ))
}

#[cfg(unix)]
fn is_executable(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &std::path::Path) -> bool {
    path.is_file()
}

#[cfg(all(test, unix))]
mod tests {
    use super::find_program;

    #[test]
    fn programs_are_found_on_the_path_they_are_given() {
        let dir = std::env::temp_dir().join(format!("find-program-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tool = dir.join("tool");
        std::fs::write(&tool, "#!/bin/sh\n").unwrap();
        let plain = dir.join("plain");
        std::fs::write(&plain, "").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = format!("/nonexistent:{}", dir.display());
        let variables = vec![("PATH".to_string(), path)];
        assert_eq!(find_program("tool", Some(&variables), None).unwrap(), tool);
        // Not executable, so not run.
        let missing = find_program("plain", Some(&variables), None).unwrap_err();
        assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
        // An empty entry is the working directory.
        let here = vec![("PATH".to_string(), ":/nonexistent".to_string())];
        let cwd = dir.to_string_lossy();
        assert_eq!(find_program("tool", Some(&here), Some(&cwd)).unwrap(), tool);
        // A program with a directory is run as named.
        assert_eq!(
            find_program("./tool", Some(&variables), None).unwrap(),
            std::path::PathBuf::from("./tool")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

use crate::library::{InputWanted, RunRequest, RunResult};
use std::io;

/// What `stat` tells of a path, following symbolic links.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FileStatus {
    /// Size in bytes.
    pub size: u64,
    /// Seconds since the Unix epoch of the last access, change of
    /// contents, and change of contents or metadata.
    pub accessed: f64,
    pub modified: f64,
    pub changed: f64,
    /// The device and inode, where the environment can tell.
    pub identity: Option<(u64, u64)>,
    /// The three times exactly, in nanoseconds since the Unix epoch, where
    /// the environment keeps them so (`st_mtime_ns` and the like); the
    /// seconds above otherwise.
    pub nanoseconds: Option<(i128, i128, i128)>,
}

impl FileStatus {
    /// The access, modification and change times in nanoseconds.
    pub fn times_ns(&self) -> (i128, i128, i128) {
        self.nanoseconds.unwrap_or_else(|| {
            let ns = |t: f64| (t * 1e9).round() as i128;
            (ns(self.accessed), ns(self.modified), ns(self.changed))
        })
    }
}

/// The outside world a Python program sees through its library: files, the
/// environment, the clock and the machine. Tests give a virtual one.
pub trait Environment {
    /// Whether untracked native libraries may run in this environment.
    /// Their own file accesses cannot be redirected or traced here.
    fn native_libraries(&self) -> bool {
        false
    }

    /// Permit permanently separating the current Linux thread's filesystem
    /// context to run native calls in another directory. Only opt in on a
    /// dedicated worker: restoring cwd does not rejoin the shared context.
    fn native_directory_isolation(&self) -> bool {
        false
    }

    fn read(&mut self, path: &str) -> io::Result<Vec<u8>>;
    fn write(&mut self, path: &str, contents: &[u8], append: bool) -> io::Result<()>;
    fn exists(&mut self, path: &str) -> bool;
    /// Creates an empty file at `path`, failing with `AlreadyExists` when
    /// something is there, in one step where the environment can. Gives
    /// which file it made (device and inode), where the environment can tell.
    fn create_new(&mut self, path: &str) -> io::Result<Option<(u64, u64)>> {
        if self.exists(path) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        self.write(path, b"", false).map(|()| None)
    }
    /// Like [`write`](Self::write), for a file the program made itself
    /// (`made`, as [`create_new`](Self::create_new) gave it): refused when
    /// `path` is now a symbolic link or another file, so what is written
    /// cannot be sent elsewhere.
    fn write_own(
        &mut self,
        path: &str,
        contents: &[u8],
        append: bool,
        made: Option<(u64, u64)>,
    ) -> io::Result<()> {
        let _ = made;
        if self.is_link(path) {
            return Err(io::Error::other(format!("{path} has become a link")));
        }
        self.write(path, contents, append)
    }
    /// Writes `contents` over what the file at `path` holds from byte `at`
    /// on, as a handle writes at the place it has reached: what comes
    /// before stays, and so does what the file holds past the end of
    /// `contents`. A file shorter than `at` is filled with zero bytes up to
    /// it, and one that is missing is made.
    fn write_at(&mut self, path: &str, at: u64, contents: &[u8]) -> io::Result<()> {
        let mut whole = match self.read(path) {
            Ok(whole) => whole,
            Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e),
        };
        let at = usize::try_from(at).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let end = at
            .checked_add(contents.len())
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        if whole.len() < end {
            whole.resize(end, 0);
        }
        whole[at..end].copy_from_slice(contents);
        self.write(path, &whole, false)
    }
    /// Like [`write_at`](Self::write_at), for a file the program made
    /// itself (`made`, as [`create_new`](Self::create_new) gave it): refused
    /// as [`write_own`](Self::write_own) refuses.
    fn write_own_at(
        &mut self,
        path: &str,
        at: u64,
        contents: &[u8],
        made: Option<(u64, u64)>,
    ) -> io::Result<()> {
        let _ = made;
        if self.is_link(path) {
            return Err(io::Error::other(format!("{path} has become a link")));
        }
        self.write_at(path, at, contents)
    }
    fn is_dir(&mut self, path: &str) -> bool;
    /// Whether `path` is a file that can be run. Where the environment
    /// knows no permissions, every file can.
    fn is_executable(&mut self, path: &str) -> bool {
        self.exists(path) && !self.is_dir(path)
    }
    /// Whether `path` may be used as `access(2)` asks: `mode` 0 for being
    /// there, else read (4), write (2) and run or search (1) together;
    /// `follow` follows a final symbolic link, `effective` asks for the
    /// effective user and group. Where the environment keeps no
    /// permissions, its files are the program's own: the owner's bits of
    /// [`mode`](Self::mode) decide, and any file can be run.
    fn access(&mut self, path: &str, mode: u32, follow: bool, effective: bool) -> bool {
        let _ = effective;
        if !follow && self.is_link(path) {
            // A link's own permissions allow everything.
            return true;
        }
        if !self.exists(path) {
            return false;
        }
        let Ok(bits) = self.mode(path) else {
            return false;
        };
        let owner = (bits >> 6) & 0o7;
        let dir = self.is_dir(path);
        (mode & 4 == 0 || owner & 4 != 0)
            && (mode & 2 == 0 || owner & 2 != 0)
            && (mode & 1 == 0
                || if dir {
                    owner & 1 != 0
                } else {
                    self.is_executable(path)
                })
    }
    /// The file's mode: its kind and permission bits, as `stat` gives them.
    /// Where the environment keeps no permissions, a directory is `0o40755`
    /// and anything else `0o100644`.
    fn mode(&mut self, path: &str) -> io::Result<u32> {
        if self.is_dir(path) {
            Ok(0o040755)
        } else if self.exists(path) {
            Ok(0o100644)
        } else {
            Err(io::Error::from(io::ErrorKind::NotFound))
        }
    }
    /// Whether `path` is a symbolic link (not following it).
    fn is_link(&mut self, path: &str) -> bool {
        let _ = path;
        false
    }
    /// Where the symbolic link `path` points.
    fn read_link(&mut self, path: &str) -> io::Result<String> {
        let _ = path;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no symbolic links here",
        ))
    }
    /// Makes `path` a symbolic link to `target`.
    fn symlink(&mut self, target: &str, path: &str) -> io::Result<()> {
        let _ = (target, path);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no symbolic links here",
        ))
    }
    /// Gives `to` the permission bits of `from`. An environment that keeps
    /// no permissions has nothing to copy.
    fn copy_mode(&mut self, from: &str, to: &str) -> io::Result<()> {
        let _ = (from, to);
        Ok(())
    }
    /// Sets the permission bits of `path` to `mode` (its low twelve bits),
    /// following a symbolic link. An environment that keeps no permissions
    /// only checks that the file is there.
    fn set_mode(&mut self, path: &str, mode: u32) -> io::Result<()> {
        let _ = mode;
        if self.exists(path) {
            Ok(())
        } else {
            Err(io::Error::from(io::ErrorKind::NotFound))
        }
    }
    /// Gives `to` the modification time of `from`. An environment that
    /// keeps no times has nothing to copy.
    fn copy_times(&mut self, from: &str, to: &str) -> io::Result<()> {
        let _ = (from, to);
        Ok(())
    }
    /// Makes an empty file at `path` with the permission bits `mode` (less
    /// the umask), as `open(2)` with `O_CREAT` does; when `exclusive`, one
    /// that is there already is an `AlreadyExists` error, otherwise it is
    /// left as it is. An environment that keeps no permissions ignores
    /// `mode`.
    fn create_file(&mut self, path: &str, mode: u32, exclusive: bool) -> io::Result<()> {
        let _ = mode;
        if exclusive {
            return self.create_new(path).map(|_| ());
        }
        if self.exists(path) {
            Ok(())
        } else {
            self.write(path, b"", false)
        }
    }
    /// Sets the access and modification times of `path`, in seconds since
    /// the Unix epoch. An environment that keeps no times only checks that
    /// the file is there.
    fn set_times(&mut self, path: &str, accessed: f64, modified: f64) -> io::Result<()> {
        let _ = (accessed, modified);
        if self.exists(path) {
            Ok(())
        } else {
            Err(io::Error::from(io::ErrorKind::NotFound))
        }
    }
    /// Sets the times as [`set_times`](Environment::set_times) does, in
    /// nanoseconds, exactly where the environment keeps times so.
    fn set_times_ns(&mut self, path: &str, accessed: i128, modified: i128) -> io::Result<()> {
        self.set_times(path, accessed as f64 / 1e9, modified as f64 / 1e9)
    }
    /// The names in a directory, sorted.
    fn list_dir(&mut self, path: &str) -> io::Result<Vec<String>>;
    fn make_dir(&mut self, path: &str) -> io::Result<()>;
    fn remove(&mut self, path: &str) -> io::Result<()>;
    /// Removes an empty directory.
    fn remove_dir(&mut self, path: &str) -> io::Result<()> {
        self.remove(path)
    }
    fn rename(&mut self, from: &str, to: &str) -> io::Result<()>;
    /// Seconds since the Unix epoch at which the file last changed.
    fn modified(&mut self, path: &str) -> io::Result<f64>;
    /// What `stat` tells of `path`. Where the environment keeps only
    /// modification times and contents, those stand in: the size is the
    /// contents' length (none for a directory), every time is the
    /// modification time, and the identity is not known.
    fn status(&mut self, path: &str) -> io::Result<FileStatus> {
        let modified = self.modified(path)?;
        let size = if self.is_dir(path) {
            0
        } else {
            self.read(path)?.len() as u64
        };
        Ok(FileStatus {
            size,
            accessed: modified,
            modified,
            changed: modified,
            identity: None,
            nanoseconds: None,
        })
    }
    /// Every environment variable, sorted by name.
    fn variables(&mut self) -> Vec<(String, String)>;
    fn current_dir(&mut self) -> String;
    fn set_current_dir(&mut self, path: &str) -> io::Result<()>;
    /// Seconds since the Unix epoch.
    fn now(&mut self) -> f64;
    fn cpu_count(&mut self) -> usize;
    /// Runs a program to completion: the request's file (`argv[0]`, or
    /// the `program` named apart from it) with `argv` as its arguments, in
    /// `cwd`, with `input` on its standard input and `variables` (when
    /// given) as its whole environment. Gives its exit status, standard
    /// output and standard error.
    fn run(&mut self, request: &RunRequest) -> io::Result<RunResult>;
    /// Writes to the program's standard output (`false`) or error (`true`).
    fn output(&mut self, error: bool, text: &str);
    /// Writes bytes as they are to standard output or error (a binary
    /// stream's `write`). Where output is kept as text, invalid UTF-8 is
    /// replaced.
    fn output_bytes(&mut self, error: bool, bytes: &[u8]) {
        self.output(error, &String::from_utf8_lossy(bytes));
    }
    /// What is next on the program's standard input, as much as `wanted`
    /// asks for and no more than it needs to wait for; empty at its end. A
    /// program given no input (as ninja gives its actions none) reads
    /// nothing.
    fn input(&mut self, wanted: InputWanted) -> Vec<u8> {
        let _ = wanted;
        Vec::new()
    }
}

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::rc::Rc;

use crate::Descriptor;

/// `errno` values the descriptors give, as Linux numbers them.
pub mod errno {
    pub const ENOENT: i32 = 2;
    pub const EIO: i32 = 5;
    pub const EBADF: i32 = 9;
    pub const EACCES: i32 = 13;
    pub const EEXIST: i32 = 17;
    pub const EINVAL: i32 = 22;
    pub const ENOSYS: i32 = 38;
}

/// `open`'s flags, as Linux numbers them.
mod flags {
    pub const ACCESS: i32 = 0o3;
    pub const WRITE_ONLY: i32 = 0o1;
    pub const READ_WRITE: i32 = 0o2;
    pub const CREATE: i32 = 0o100;
    pub const EXCLUSIVE: i32 = 0o200;
    pub const TRUNCATE: i32 = 0o1000;
    pub const APPEND: i32 = 0o2000;
}

/// The file descriptors of a program that runs on machine memory: what
/// its C library's `open`, `read`, `write` and `close` reach. A host that
/// gives a program files keeps one (see [`Host::descriptors`]).
///
/// [`Host::descriptors`]: crate::Host::descriptors
#[derive(Debug)]
pub struct Descriptors {
    open: BTreeMap<i32, Descriptor>,
    /// The directory a relative path is opened from; the process's own
    /// when there is none.
    directory: Option<std::path::PathBuf>,
}

impl Default for Descriptors {
    /// Standard input, output and error are the process's own.
    fn default() -> Self {
        Self::with_standard(Descriptor::Stdin, Descriptor::Stdout, Descriptor::Stderr)
    }
}

impl Descriptors {
    /// Descriptors 0, 1 and 2 reaching `input`, `output` and `error`.
    pub fn with_standard(input: Descriptor, output: Descriptor, error: Descriptor) -> Self {
        Self {
            open: BTreeMap::from([(0, input), (1, output), (2, error)]),
            directory: None,
        }
    }

    /// These descriptors, opening a relative path from `directory`: the
    /// working directory of a program run apart from the process's own.
    pub fn in_directory(mut self, directory: impl Into<std::path::PathBuf>) -> Self {
        self.directory = Some(directory.into());
        self
    }

    /// Standard output and error both kept in the buffer returned, and no
    /// standard input: for running a program and looking at what it
    /// printed.
    pub fn captured() -> (Self, Rc<RefCell<Vec<u8>>>) {
        let out = Rc::new(RefCell::new(vec![]));
        let d = Self::with_standard(
            Descriptor::Empty,
            Descriptor::Captured(out.clone()),
            Descriptor::Captured(out.clone()),
        );
        (d, out)
    }

    /// Opens the file at `path` with `open`'s `flags` and, for a file it
    /// makes, permission bits `mode`: the lowest free descriptor, or an
    /// `errno`.
    pub fn open(&mut self, path: &[u8], flags: i32, mode: u32) -> Result<i32, i32> {
        let path = match (path_of(path)?, &self.directory) {
            // An empty path names no file, wherever it is opened from.
            (path, Some(directory)) if path.is_relative() && !path.as_os_str().is_empty() => {
                directory.join(path)
            }
            (path, _) => path,
        };
        let read_only = !matches!(flags & flags::ACCESS, flags::WRITE_ONLY | flags::READ_WRITE);
        let create = |options: &mut std::fs::OpenOptions| {
            if flags & flags::CREATE != 0 {
                if flags & flags::EXCLUSIVE != 0 {
                    options.create_new(true);
                } else {
                    options.create(true);
                }
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(mode);
            }
            #[cfg(not(unix))]
            let _ = mode;
        };
        let mut options = std::fs::OpenOptions::new();
        if read_only {
            // A descriptor opened for reading never writes. Making or
            // truncating the file, as Linux does for `O_RDONLY` with
            // `O_CREAT` or `O_TRUNC`, happens in the same open, after its
            // permission check: the host's own flags, given as they are.
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                let mut native = 0;
                for (ours, theirs) in [
                    (flags::CREATE, libc::O_CREAT),
                    (flags::EXCLUSIVE, libc::O_EXCL),
                    (flags::TRUNCATE, libc::O_TRUNC),
                ] {
                    if flags & ours != 0 {
                        native |= theirs;
                    }
                }
                options.custom_flags(native).mode(mode);
            }
            #[cfg(not(unix))]
            if flags & (flags::CREATE | flags::TRUNCATE) != 0 {
                return Err(errno::EINVAL);
            }
        } else {
            if flags & flags::ACCESS == flags::READ_WRITE {
                options.read(true);
            }
            options
                .write(true)
                .append(flags & flags::APPEND != 0)
                .truncate(flags & flags::TRUNCATE != 0);
            create(&mut options);
        }
        let file = options.open(path).map_err(|e| errno_of(&e))?;
        let fd = (0..)
            .find(|n| !self.open.contains_key(n))
            .expect("a free descriptor");
        self.open.insert(fd, Descriptor::File(file));
        Ok(fd)
    }

    /// Up to `length` bytes read from `fd`; none at its end.
    pub fn read(&mut self, fd: i32, length: usize) -> Result<Vec<u8>, i32> {
        let mut buffer = vec![0; length];
        let n = match self.open.get_mut(&fd).ok_or(errno::EBADF)? {
            Descriptor::File(f) => f.read(&mut buffer).map_err(|e| errno_of(&e))?,
            Descriptor::Stdin => std::io::stdin()
                .read(&mut buffer)
                .map_err(|e| errno_of(&e))?,
            Descriptor::Empty => 0,
            Descriptor::Stdout | Descriptor::Stderr | Descriptor::Captured(_) => {
                return Err(errno::EBADF);
            }
        };
        buffer.truncate(n);
        Ok(buffer)
    }

    /// Writes `bytes` to `fd`: how many were written.
    pub fn write(&mut self, fd: i32, bytes: &[u8]) -> Result<usize, i32> {
        match self.open.get_mut(&fd).ok_or(errno::EBADF)? {
            Descriptor::File(f) => f.write(bytes).map_err(|e| errno_of(&e)),
            Descriptor::Stdout => std::io::stdout()
                .write_all(bytes)
                .map(|()| bytes.len())
                .map_err(|e| errno_of(&e)),
            Descriptor::Stderr => std::io::stderr()
                .write_all(bytes)
                .map(|()| bytes.len())
                .map_err(|e| errno_of(&e)),
            Descriptor::Captured(out) => {
                out.borrow_mut().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            Descriptor::Empty => Ok(bytes.len()),
            Descriptor::Stdin => Err(errno::EBADF),
        }
    }

    /// Closes `fd`.
    pub fn close(&mut self, fd: i32) -> Result<(), i32> {
        self.open.remove(&fd).map(|_| ()).ok_or(errno::EBADF)
    }
}

fn path_of(bytes: &[u8]) -> Result<std::path::PathBuf, i32> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Ok(std::ffi::OsStr::from_bytes(bytes).into())
    }
    #[cfg(not(unix))]
    {
        std::str::from_utf8(bytes)
            .map(Into::into)
            .map_err(|_| errno::EINVAL)
    }
}

fn errno_of(e: &std::io::Error) -> i32 {
    if let Some(n) = e.raw_os_error() {
        return n;
    }
    match e.kind() {
        std::io::ErrorKind::NotFound => errno::ENOENT,
        std::io::ErrorKind::PermissionDenied => errno::EACCES,
        std::io::ErrorKind::AlreadyExists => errno::EEXIST,
        _ => errno::EIO,
    }
}

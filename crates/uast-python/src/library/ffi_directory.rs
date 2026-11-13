//! Native libraries see the script's directory without changing another
//! interpreter's directory. Linux gives a thread its own fs context.
use std::io;

pub(crate) struct FfiDirectory {
    #[cfg(target_os = "linux")]
    previous: Option<std::fs::File>,
}

impl FfiDirectory {
    pub fn enter(directory: &str, dedicated_worker: bool) -> io::Result<Self> {
        if std::env::current_dir()? == std::path::Path::new(directory) {
            return Ok(Self {
                #[cfg(target_os = "linux")]
                previous: None,
            });
        }
        #[cfg(target_os = "linux")]
        {
            if !dedicated_worker {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "native directory isolation requires explicit opt-in on a dedicated worker thread",
                ));
            }
            // CLONE_FS separates cwd/root/umask from other threads. This
            // must succeed before any native code runs; changing the shared
            // process directory under a mutex would race with other code.
            if unsafe { libc::unshare(libc::CLONE_FS) } != 0 {
                return Err(io::Error::last_os_error());
            }
            let previous = std::fs::File::open(".")?;
            std::env::set_current_dir(directory)?;
            Ok(Self {
                previous: Some(previous),
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = dedicated_worker;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "native libraries need the script's working directory to match the process on this platform",
            ))
        }
    }
}

impl Drop for FfiDirectory {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(previous) = &self.previous {
            use std::os::fd::AsRawFd;
            // The directory descriptor survives renames. Restoring it
            // cannot redirect any other thread's file accesses.
            if unsafe { libc::fchdir(previous.as_raw_fd()) } != 0 {
                // Continuing in a different directory would corrupt later
                // native calls. An open directory descriptor should always
                // remain valid; treat failure as an invariant violation.
                std::process::abort();
            }
        }
    }
}

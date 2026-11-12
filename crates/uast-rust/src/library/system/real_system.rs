use super::*;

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
            // link the old one shares with another: written whole beside
            // it, with its permissions, then renamed over it, so a write
            // that fails leaves the old file as it was.
            let Ok(old) = std::fs::symlink_metadata(path) else {
                return std::fs::write(path, contents);
            };
            let dir = path.parent().unwrap_or(Path::new("."));
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            // A name nothing else has, made by this write alone.
            let mut attempt = 0u32;
            let (temp, mut file) = loop {
                let temp = dir.join(format!(".{name}.{}.{attempt}.tmp", std::process::id()));
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&temp)
                {
                    Ok(file) => break (temp, file),
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
                    Err(e) => return Err(e),
                }
            };
            let written = {
                use std::io::Write;
                file.write_all(contents)
            }
            .and_then(|()| {
                drop(file);
                if old.is_file() {
                    std::fs::set_permissions(&temp, old.permissions())
                } else {
                    Ok(())
                }
            })
            .and_then(|()| std::fs::rename(&temp, path));
            if written.is_err() {
                let _ = std::fs::remove_file(&temp);
            }
            written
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
    fn spawn(&mut self, run: &Run) -> io::Result<Box<dyn Child>> {
        Ok(Box::new(RealChild::spawn(run)?))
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

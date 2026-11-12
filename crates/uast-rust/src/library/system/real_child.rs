use super::*;
use std::io::Write;

/// A program the machine is running, its output read as it writes it.
pub struct RealChild {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    stdout: Option<std::thread::JoinHandle<Vec<u8>>>,
    stderr: Option<std::thread::JoinHandle<Vec<u8>>>,
    ended: Option<Ran>,
}

impl RealChild {
    /// Starts `run` with its input, output and errors piped.
    pub fn spawn(run: &Run) -> io::Result<Self> {
        use std::process::{Command, Stdio};
        let mut command = Command::new(&run.program);
        command
            .args(&run.args)
            .env_clear()
            .envs(run.env.iter().map(|(k, v)| (k, v)))
            .current_dir(&run.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        let read = |pipe: Option<Box<dyn io::Read + Send>>| {
            pipe.map(|mut p| {
                std::thread::spawn(move || {
                    let mut out = vec![];
                    let _ = p.read_to_end(&mut out);
                    out
                })
            })
        };
        let stdout = read(child.stdout.take().map(|p| Box::new(p) as _));
        let stderr = read(child.stderr.take().map(|p| Box::new(p) as _));
        let mut stdin = child.stdin.take();
        if let (Some(pipe), Some(input)) = (&mut stdin, &run.stdin) {
            pipe.write_all(input)?;
        }
        Ok(Self {
            child,
            stdin,
            stdout,
            stderr,
            ended: None,
        })
    }
}

impl Child for RealChild {
    fn write_stdin(&mut self, bytes: &[u8]) -> io::Result<()> {
        match &mut self.stdin {
            Some(pipe) => pipe.write_all(bytes),
            None => Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the child's input is closed",
            )),
        }
    }

    fn wait(&mut self, _: &mut dyn System) -> io::Result<Ran> {
        if let Some(ended) = &self.ended {
            return Ok(ended.clone());
        }
        // Its input ends, so a program reading to the end can finish.
        self.stdin = None;
        let status = self.child.wait()?;
        let joined = |h: Option<std::thread::JoinHandle<Vec<u8>>>| {
            h.and_then(|h| h.join().ok()).unwrap_or_default()
        };
        let ended = Ran {
            status: status.code(),
            stdout: joined(self.stdout.take()),
            stderr: joined(self.stderr.take()),
        };
        self.ended = Some(ended.clone());
        Ok(ended)
    }

    fn kill(&mut self) -> io::Result<()> {
        if self.ended.is_some() {
            return Ok(());
        }
        self.child.kill()
    }

    fn id(&self) -> u32 {
        self.child.id()
    }
}

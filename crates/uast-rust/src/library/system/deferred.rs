use super::*;

/// A child run only when it is waited for, with the input written to it by
/// then: how a [`System`] that runs programs only to their end starts
/// one. It runs once; a child killed before it runs never does.
pub struct Deferred {
    run: Run,
    input: Vec<u8>,
    ended: Option<Ran>,
}

impl Deferred {
    pub fn new(run: Run) -> Self {
        Self {
            run,
            input: vec![],
            ended: None,
        }
    }
}

impl Child for Deferred {
    fn write_stdin(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.input.extend_from_slice(bytes);
        Ok(())
    }

    fn wait(&mut self, system: &mut dyn System) -> io::Result<Ran> {
        if let Some(ended) = &self.ended {
            return Ok(ended.clone());
        }
        let mut run = self.run.clone();
        run.stdin = Some(std::mem::take(&mut self.input));
        let ended = system.run(&run)?;
        self.ended = Some(ended.clone());
        Ok(ended)
    }

    fn kill(&mut self) -> io::Result<()> {
        if self.ended.is_none() {
            // Killed before it ran: it ends as a killed program does.
            self.ended = Some(Ran {
                status: None,
                stdout: vec![],
                stderr: vec![],
            });
        }
        Ok(())
    }

    fn id(&self) -> u32 {
        0
    }
}

use super::*;

/// A program a [`System`] started and has not yet been waited for.
pub trait Child {
    /// Writes to the program's standard input.
    fn write_stdin(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// Ends the program's input and waits for it to end. A program that
    /// has ended answers as it did the first time; `system` runs a program
    /// that was only waiting to be run.
    fn wait(&mut self, system: &mut dyn System) -> io::Result<Ran>;
    /// Stops the program.
    fn kill(&mut self) -> io::Result<()>;
    /// The program's process id, or 0 when it has none.
    fn id(&self) -> u32;
}

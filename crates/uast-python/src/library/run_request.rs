use crate::library::RunInput;

/// A program for the [`Environment`](crate::Environment) to run.
#[derive(Debug, Clone, Default)]
pub struct RunRequest {
    /// The program's arguments, the first the name it is told it has.
    pub argv: Vec<String>,
    /// The file to run, when it is not the one `argv[0]` names: `exec`
    /// names the two apart. `None` runs `argv[0]`.
    pub program: Option<String>,
    pub cwd: Option<String>,
    pub input: RunInput,
    /// The whole environment, or `None` to inherit it.
    pub variables: Option<Vec<(String, String)>>,
}

impl RunRequest {
    /// The file to run: `program`, or else what `argv[0]` names.
    pub fn file(&self) -> Option<&str> {
        self.program
            .as_deref()
            .or_else(|| self.argv.first().map(String::as_str))
    }

    /// The file to run, to change where it is found.
    pub fn file_mut(&mut self) -> Option<&mut String> {
        match &mut self.program {
            Some(program) => Some(program),
            None => self.argv.first_mut(),
        }
    }
}

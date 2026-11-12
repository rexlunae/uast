/// Answers `./gen` by running `helper.py` with this same hook, and `./tool`
/// itself: a hook asked again while it answers.
pub struct Nested {
    pub me: std::rc::Weak<Nested>,
}

impl uast_python::Programs for Nested {
    fn run(
        &self,
        request: &uast_python::RunRequest,
    ) -> Option<std::io::Result<uast_python::RunResult>> {
        let program = &request.argv[0];
        let cwd = request.cwd.clone().unwrap_or_default();
        if program.ends_with("/gen") {
            let me: std::rc::Rc<dyn uast_python::Programs> = self.me.upgrade()?;
            let run = uast_python::ScriptRun::with_programs(
                &format!("{cwd}/helper.py"),
                &[],
                &cwd,
                Some(me),
            );
            return Some(
                run.map_err(std::io::Error::other)
                    .map(|r| uast_python::RunResult {
                        status: r.status,
                        stdout: r.stdout.into_bytes(),
                        stderr: r.stderr.into_bytes(),
                    }),
            );
        }
        if program.ends_with("/tool") {
            return Some(Ok(uast_python::RunResult {
                status: 0,
                stdout: b"inner".to_vec(),
                stderr: vec![],
            }));
        }
        None
    }
}

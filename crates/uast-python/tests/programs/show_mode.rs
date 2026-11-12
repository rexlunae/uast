/// Answers `./show` with the `MODE` it was given.
pub struct ShowMode;

impl uast_python::Programs for ShowMode {
    fn run(
        &self,
        request: &uast_python::RunRequest,
    ) -> Option<std::io::Result<uast_python::RunResult>> {
        let mode = request
            .variables
            .as_ref()?
            .iter()
            .find(|(k, _)| k == "MODE")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        Some(Ok(uast_python::RunResult {
            status: 0,
            stdout: mode.into_bytes(),
            stderr: vec![],
        }))
    }
}

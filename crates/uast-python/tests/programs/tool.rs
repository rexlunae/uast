/// Answers `tool` itself, echoing what it was asked, and leaves the rest
/// to the system.
pub struct Tool;

impl uast_python::Programs for Tool {
    fn run(
        &self,
        request: &uast_python::RunRequest,
    ) -> Option<std::io::Result<uast_python::RunResult>> {
        if !request.argv[0].ends_with("/tool") {
            return None;
        }
        let variable = request
            .variables
            .as_ref()
            .and_then(|v| v.iter().find(|(k, _)| k == "WHICH"))
            .map_or("", |(_, v)| v.as_str());
        let cwd = request.cwd.clone().unwrap_or_default();
        let shown = format!(
            "{} {} {variable} {}",
            request.argv[0].contains("/sub/"),
            request.argv[1..].join(","),
            cwd.ends_with("/sub")
        );
        Some(Ok(uast_python::RunResult {
            status: 3,
            stdout: shown.into_bytes(),
            stderr: b"said".to_vec(),
        }))
    }
}

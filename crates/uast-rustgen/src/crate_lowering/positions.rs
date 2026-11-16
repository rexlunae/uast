use super::position_file::PositionFile;

/// Where the offsets in a program's spans lie in its source files, so that
/// what the generated Rust says of a place in the source names its file,
/// line and column.
#[derive(Default)]
pub struct Positions {
    files: Vec<PositionFile>,
}

impl Positions {
    /// Records a file whose bytes are numbered from `base`.
    pub fn add(&mut self, path: &str, base: u64, source: &str) {
        let mut lines = vec![base];
        lines.extend(
            source
                .bytes()
                .enumerate()
                .filter(|(_, byte)| *byte == b'\n')
                .map(|(at, _)| base + at as u64 + 1),
        );
        self.files.push(PositionFile {
            path: path.to_string(),
            base,
            end: base + source.len() as u64,
            lines,
        });
    }

    /// `path:line:column` (both from 1, the column in bytes) of an offset,
    /// when a recorded file holds it.
    pub fn at(&self, offset: u64) -> Option<String> {
        let file = self
            .files
            .iter()
            .find(|file| file.base <= offset && offset <= file.end)?;
        let line = file.lines.partition_point(|start| *start <= offset);
        let start = file.lines.get(line.checked_sub(1)?)?;
        Some(format!("{}:{}:{}", file.path, line, offset - start + 1))
    }
}

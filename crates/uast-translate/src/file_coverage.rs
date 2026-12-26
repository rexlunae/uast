use crate::Disposition;
use std::path::PathBuf;

/// What the translation did with every source file it saw.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileCoverage {
    entries: Vec<(PathBuf, Disposition)>,
}

impl FileCoverage {
    /// An empty coverage record.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records that `path` had `disposition`.
    pub fn record(&mut self, path: impl Into<PathBuf>, disposition: Disposition) {
        self.entries.push((path.into(), disposition));
    }

    /// Every file and what happened to it, in the order the files were seen.
    pub fn entries(&self) -> &[(PathBuf, Disposition)] {
        &self.entries
    }

    /// The number of files seen.
    pub fn total(&self) -> usize {
        self.entries.len()
    }

    /// Whether no file was seen.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// How many files had `disposition`.
    pub fn count(&self, disposition: Disposition) -> usize {
        self.entries
            .iter()
            .filter(|(_, recorded)| *recorded == disposition)
            .count()
    }

    /// How many files were translated.
    pub fn translated(&self) -> usize {
        self.count(Disposition::Translated)
    }

    /// How many files were copied verbatim.
    pub fn copied(&self) -> usize {
        self.count(Disposition::Copied)
    }

    /// How many files were ignored.
    pub fn ignored(&self) -> usize {
        self.count(Disposition::Ignored)
    }

    /// How many files had no frontend.
    pub fn unsupported(&self) -> usize {
        self.count(Disposition::Unsupported)
    }

    /// How many files are covered by the emitted crate.
    pub fn covered(&self) -> usize {
        self.translated() + self.copied()
    }

    /// The files that count toward coverage: every file not ignored.
    pub fn applicable(&self) -> usize {
        self.total().saturating_sub(self.ignored())
    }

    /// The share of applicable files the emitted crate covers, in percent.
    pub fn percent(&self) -> f64 {
        let applicable = self.applicable();
        if applicable == 0 {
            100.0
        } else {
            self.covered() as f64 * 100.0 / applicable as f64
        }
    }

    /// Whether every applicable file was translated or copied.
    pub fn is_complete(&self) -> bool {
        self.unsupported() == 0 && self.covered() == self.applicable()
    }
}

#[cfg(test)]
mod tests {
    use super::FileCoverage;
    use crate::Disposition;

    #[test]
    fn coverage_counts_each_disposition_and_computes_percent() {
        let empty = FileCoverage::new();
        assert!(empty.is_empty());
        assert_eq!(empty.percent(), 100.0);
        assert!(empty.is_complete());

        let mut coverage = FileCoverage::new();
        coverage.record("main.syn", Disposition::Translated);
        coverage.record("asset.txt", Disposition::Copied);
        assert_eq!(coverage.total(), 2);
        assert_eq!(coverage.translated(), 1);
        assert_eq!(coverage.copied(), 1);
        assert_eq!(coverage.covered(), 2);
        assert_eq!(coverage.applicable(), 2);
        assert_eq!(coverage.percent(), 100.0);
        assert!(coverage.is_complete());
        assert_eq!(coverage.entries().len(), 2);

        coverage.record("notes.md", Disposition::Ignored);
        assert_eq!(coverage.ignored(), 1);
        assert_eq!(coverage.applicable(), 2);
        assert_eq!(coverage.percent(), 100.0);

        coverage.record("main.rb", Disposition::Unsupported);
        assert_eq!(coverage.unsupported(), 1);
        assert!(!coverage.is_complete());
        assert!((coverage.percent() - 66.666_666_666_666_66).abs() < 1e-9);
    }
}

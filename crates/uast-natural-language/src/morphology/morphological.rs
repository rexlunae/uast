use uast_core::DependencyAnalysis;

use super::WordUnits;

/// A sentence after a morphological layer read it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Morphological {
    pub words: Vec<WordUnits>,
}

impl Morphological {
    /// Records each word's morphemes on the analysis's word of the same form,
    /// so an analysis read through this layer carries what it was read from.
    pub fn apply(&self, analysis: &mut DependencyAnalysis) {
        for word in &mut analysis.words {
            if let Some(units) = self.words.iter().find(|units| units.form == word.form) {
                word.morphemes = units.morphemes.clone();
            }
        }
    }
}

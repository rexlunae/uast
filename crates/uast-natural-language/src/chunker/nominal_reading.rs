use super::word::Word;
use uast_core::{Feature, FeatureName, LanguageError, SyntacticWord};

pub(super) type NominalCandidates = Vec<(usize, Vec<Vec<Feature>>)>;

/// One coherent lexical reading of a noun and its agreeing dependents.
pub(super) struct NominalReading {
    words: Vec<(usize, Vec<Feature>)>,
}

impl NominalReading {
    pub(super) fn admits(candidates: &NominalCandidates, marked: &[FeatureName]) -> bool {
        Self::visit(candidates, marked, &[], &mut Vec::new(), &mut |_| true)
    }

    pub(super) fn resolve(
        candidates: &NominalCandidates,
        marked: &[FeatureName],
    ) -> Result<Option<Self>, LanguageError> {
        let mut found: Option<Self> = None;
        let ambiguous = Self::visit(candidates, marked, &[], &mut Vec::new(), &mut |reading| {
            if let Some(first) = &found {
                !first.same_agreement(&reading, marked)
            } else {
                found = Some(reading);
                false
            }
        });
        if ambiguous {
            return Err(LanguageError::new(
                "the noun phrase has ambiguous agreement readings",
            ));
        }
        Ok(found)
    }

    fn visit(
        candidates: &[(usize, Vec<Vec<Feature>>)],
        marked: &[FeatureName],
        constraints: &[Feature],
        selected: &mut Vec<(usize, Vec<Feature>)>,
        accept: &mut impl FnMut(Self) -> bool,
    ) -> bool {
        let Some(((index, readings), rest)) = candidates.split_first() else {
            let mut words = selected.clone();
            for (position, (_, features)) in words.iter_mut().enumerate() {
                for feature in features.iter_mut() {
                    if let Some(limit) = constraints.iter().find(|limit| limit.name == feature.name)
                    {
                        feature.values.retain(|value| limit.values.contains(value));
                    }
                }
                // Unmarked heads can acquire number or gender from an agreeing
                // dependent; invariant dependents need no new inflection.
                if position == 0 {
                    for constraint in constraints {
                        if !features
                            .iter()
                            .any(|feature| feature.name == constraint.name)
                        {
                            features.push(constraint.clone());
                        }
                    }
                }
            }
            return accept(Self { words });
        };
        for reading in readings {
            let mut constraints = constraints.to_vec();
            let compatible = reading
                .iter()
                .filter(|feature| marked.contains(&feature.name))
                .try_for_each(|feature| {
                    if let Some(known) = constraints
                        .iter_mut()
                        .find(|known| known.name == feature.name)
                    {
                        *known = known.intersection(feature)?;
                    } else {
                        constraints.push(feature.clone());
                    }
                    Some(())
                })
                .is_some();
            if compatible {
                selected.push((*index, reading.clone()));
                let stop = Self::visit(rest, marked, &constraints, selected, accept);
                selected.pop();
                if stop {
                    return true;
                }
            }
        }
        false
    }

    fn same_agreement(&self, other: &Self, marked: &[FeatureName]) -> bool {
        self.words
            .first()
            .zip(other.words.first())
            .is_some_and(|((_, first), (_, second))| {
                marked.iter().all(|name| {
                    first.iter().find(|feature| &feature.name == name)
                        == second.iter().find(|feature| &feature.name == name)
                })
            })
    }

    pub(super) fn apply(self, nodes: &mut [SyntacticWord], source: &[Word]) {
        for (index, features) in self.words {
            let added: Vec<_> = nodes[index]
                .features
                .iter()
                .filter(|feature| !source[index].features.contains(feature))
                .cloned()
                .collect();
            nodes[index].features = features;
            for feature in added {
                nodes[index]
                    .features
                    .retain(|selected| selected.name != feature.name);
                nodes[index].features.push(feature);
            }
        }
    }
}

use uast_core::{Agreement, Linearization, Rule, Side, UniversalRelation};

/// What realizing a language needs beyond its lexicon: where its words stand
/// beside their heads, and what agrees with what.
///
/// The two are separate because they vary separately. English and Spanish put
/// the subject before the predicate and the object after it, so their order
/// tables differ in one line -- `amod` -- and nowhere else; they differ in
/// agreement by a whole feature, since Spanish marks gender and English does
/// not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageProfile {
    pub order: Linearization,
    pub agreement: Agreement,
}

impl LanguageProfile {
    /// English: determiners and adjectives before their noun, subject and
    /// copula before the predicate, objects after it. Number agrees on
    /// determiners and adjectives; English marks no gender anywhere.
    pub fn english() -> Self {
        Self {
            order: Linearization::new(
                vec![
                    Rule::before(UniversalRelation::Det, 0),
                    Rule::before(UniversalRelation::Amod, 1),
                    Rule::before(UniversalRelation::Nummod, 2),
                    Rule::before(UniversalRelation::Nsubj, 3),
                    Rule::before(UniversalRelation::Cop, 4),
                    Rule::before(UniversalRelation::Aux, 5),
                    Rule::after(UniversalRelation::Obj, 0),
                    Rule::after(UniversalRelation::Obl, 1),
                    Rule::after(UniversalRelation::Advmod, 2),
                    Rule::after(UniversalRelation::Punct, 9),
                ],
                Side::After,
            ),
            agreement: Agreement::new(
                &["Number"],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            ),
        }
    }

    /// Spanish: determiners before their noun and adjectives after it,
    /// subject and copula before the predicate, objects after it. Gender and
    /// number both agree on determiners and adjectives.
    pub fn spanish() -> Self {
        Self {
            order: Linearization::new(
                vec![
                    Rule::before(UniversalRelation::Det, 0),
                    Rule::before(UniversalRelation::Nummod, 2),
                    Rule::after(UniversalRelation::Amod, 1),
                    Rule::before(UniversalRelation::Nsubj, 3),
                    Rule::before(UniversalRelation::Cop, 4),
                    Rule::before(UniversalRelation::Aux, 5),
                    Rule::after(UniversalRelation::Obj, 0),
                    Rule::after(UniversalRelation::Obl, 1),
                    Rule::after(UniversalRelation::Advmod, 2),
                    Rule::after(UniversalRelation::Punct, 9),
                ],
                Side::After,
            ),
            agreement: Agreement::new(
                &["Gender", "Number"],
                &[UniversalRelation::Det, UniversalRelation::Amod],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LanguageProfile;
    use uast_core::DependencyRelation;

    #[test]
    fn the_two_profiles_differ_in_adjective_place_and_in_gender() {
        let relation: DependencyRelation = "amod".parse().expect("a relation");
        assert_eq!(
            LanguageProfile::english().order.key(&relation),
            (uast_core::Side::Before, 1)
        );
        assert_eq!(
            LanguageProfile::spanish().order.key(&relation),
            (uast_core::Side::After, 1)
        );
        assert_eq!(LanguageProfile::english().agreement.marked.len(), 1);
        assert_eq!(LanguageProfile::spanish().agreement.marked.len(), 2);
    }

    #[test]
    fn a_relation_neither_names_takes_the_default_side() {
        let relation: DependencyRelation = "parataxis".parse().expect("a relation");
        assert_eq!(
            LanguageProfile::spanish().order.key(&relation).0,
            uast_core::Side::After
        );
    }
}

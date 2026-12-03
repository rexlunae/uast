//! Universal Dependencies syntax as an annotation layer over the spine.

mod agreement;
mod dependency_analysis;
mod dependency_relation;
mod feature;
mod feature_name;
mod feature_value;
mod linearization;
mod loss;
mod morpheme;
mod morpheme_kind;
mod multiword_token;
mod relation_subtype;
mod suffix_rule;
mod syntactic_word;
mod translation;
mod universal_relation;
mod upos;

pub use agreement::Agreement;
pub use dependency_analysis::DependencyAnalysis;
pub use dependency_relation::DependencyRelation;
pub use feature::Feature;
pub use feature_name::FeatureName;
pub use feature_value::FeatureValue;
pub use linearization::{Linearization, Rule, Side};
pub use loss::Loss;
pub use morpheme::Morpheme;
pub use morpheme_kind::MorphemeKind;
pub use multiword_token::MultiwordToken;
pub use relation_subtype::RelationSubtype;
pub use suffix_rule::{SuffixRule, inflect, inflect_as};
pub use syntactic_word::SyntacticWord;
pub use translation::Translation;
pub use universal_relation::UniversalRelation;
pub use upos::UPos;

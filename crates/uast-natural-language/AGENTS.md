# Natural-language translation rules

These requirements come from the project owner. They supplement the repository
root's `AGENTS.md` and apply to this crate and work that exposes its capabilities.

## Required architecture

**source text -> source analysis -> shared semantic representation -> target realization**

- Every translation must use this path. No direct source-to-target text backend,
  including an optional, experimental or fallback backend, may bypass it.
- Analyze independently of the destination language. One analysis must be
  realizable in multiple targets without rereading the source. Prefer reusable
  semantic concepts and language-specific rules to separate pairwise engines.
- The representation must state meaning, relations and relevant grammatical
  facts. Storing source text or a translator callback is not semantic analysis.
  Be explicit about limitations of the current dependency representation.
- No LLM, neural translation model, hosted model inference or model credentials
  may be part of translation.
- Do not invoke, link, bundle or require Apertium or another turnkey MT engine.
  Local, deterministic and offline operation do not excuse an alternate path.
  Ideas from other systems may inform our own morphology, lexicons and rules;
  that is not permission to depend on their translation engines.
- Supporting libraries may implement stages of our pipeline, not replace it.

## Reusable capabilities, not demonstrations

- The goal includes the whole Russian language and ultimately all human
  languages. Seed lexicons and supported constructions are not full coverage.
- Keep linguistic capabilities public and reusable through the appropriate
  `uast-*` APIs and facade. File traversal and CLI policy belong to consumers.
- Do not add canned translations keyed to a user's sample sentence or entity.
  Multiword expressions must be linguistic data/rules producing shared semantic
  structures, not hidden text-to-text substitutions.
- Preserve meaning, entity identity, numbers, grammatical distinctions and
  uncertainty. Refuse unsupported analysis or realization explicitly rather than
  guessing, returning partial substitutions or claiming success.
- Test analysis and realization independently, and test that the same analysis
  can be lowered into multiple languages. Keep coverage claims tied to evidence.

Missing linguistic data or difficult implementation is a reason to report a
specific gap, not to change the architecture. Obtain the owner's explicit
approval before changing direction. Existing prototype code, passing mocks,
review suggestions and availability of an external package are not approval.

## Typed grammatical facts

- Compare UD features through `uast_core::FeatureName` and `FeatureValue`
  constants (`FeatureName::CASE`, `FeatureValue::ORD`) or `Feature::has`, and
  build them with `Feature::new`; never with `.as_str() == "Case"`. A feature
  or value our code dispatches on that has no constant yet gets one in
  `uast-core`. Seed tables written in UD notation (`"Number=Plur"`) are data
  parsed at the boundary and may stay text.
- An entity or concept the analysis carries that is not a lexicon word (a
  company's legal form, its name) is an enum in this crate with one spelling,
  not a string literal written in one stage and matched in another.

//! Evaluating a DEPS file reached through its parent's `recursedeps`
//! (rexlunae/uast#77): inherited variables, faithful value handoff, and
//! resolving the recursion directives.

use std::collections::BTreeMap;
use uast_deps::{DepsEnvironment, DepsValue as V, RecursedDep, RecursionState, evaluate_deps};

const PARENT: &str = r#"
vars = {
  'checkout_extra': False,
  'mirror': 'https://example.com',
  'pin': Str('abc'),
}
deps = {
  'src/lib': Var('mirror') + '/lib.git@' + Var('pin'),
  'src/extra': {'url': '{mirror}/extra.git', 'condition': 'checkout_extra'},
  'src/tools': {'dep_type': 'cipd', 'packages': [], 'condition': 'checkout_mac'},
  'src/gone': None,
  'src/third_party/both': {'url': '{mirror}/both.git', 'condition': 'checkout_mac'},
}
recursedeps = [
  'src/lib',
  ('src/third_party/both', 'BOTH.deps'),
  'src/extra',
  'src/tools',
  'src/gone',
  'src/missing',
]
"#;

const CHILD: &str = r#"
vars = {'pin': 'child-default', 'own': 'mine'}
deps = {'src/lib/sub': Var('mirror') + '/sub.git@' + Var('pin')}
"#;

fn builtins() -> BTreeMap<String, V> {
    BTreeMap::from([("checkout_mac".into(), V::Bool(true))])
}

fn parent() -> uast_deps::EvaluatedDeps {
    let environment = DepsEnvironment {
        builtins: builtins(),
        ..DepsEnvironment::default()
    };
    evaluate_deps(PARENT, &environment).expect("parent evaluates")
}

#[test]
fn a_child_inherits_the_parents_effective_variables() {
    let parent = parent();
    let environment = DepsEnvironment {
        builtins: builtins(),
        ..DepsEnvironment::inheriting(&parent)
    };
    let child = evaluate_deps(CHILD, &environment).expect("child evaluates");
    let deps = child.statements["deps"].dict().unwrap();
    assert_eq!(
        deps["src/lib/sub"].string().unwrap(),
        "https://example.com/sub.git@abc",
        "inherited variables outrank the child's own vars"
    );
    assert_eq!(child.variables["own"], V::String("mine".into()));
    assert_eq!(
        child.variables["pin"],
        V::Literal("abc".into()),
        "Str() identity survives inheritance"
    );
}

#[test]
fn an_environment_round_trips_through_json_with_str_identity() {
    let parent = parent();
    let environment = DepsEnvironment::inheriting(&parent);
    let json = serde_json::to_string(&environment).expect("serializes");
    let back: DepsEnvironment = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, environment);
    assert_eq!(back.inherited["pin"], V::Literal("abc".into()));
    assert_eq!(
        back.inherited["mirror"],
        V::String("https://example.com".into())
    );
    // Missing maps read as empty, so a hand-written environment can be short.
    let short: DepsEnvironment =
        serde_json::from_str(r#"{"builtins": {"checkout_mac": {"Bool": true}}}"#).unwrap();
    assert!(short.inherited.is_empty() && short.overrides.is_empty());
}

#[test]
fn str_and_plain_strings_compare_differently_after_a_handoff() {
    // gclient evaluates a plain string variable as an expression, but a Str()
    // value as itself. A JSON handoff that lost the variant would change the
    // answer below.
    let parent = evaluate_deps(
        "vars = {'flag': True, 'plain': 'flag', 'literal': Str('flag')}\n",
        &DepsEnvironment::default(),
    )
    .unwrap();
    let json = serde_json::to_string(&DepsEnvironment::inheriting(&parent)).unwrap();
    let environment: DepsEnvironment = serde_json::from_str(&json).unwrap();
    let mut child = evaluate_deps("vars = {}\n", &environment).unwrap();
    assert!(child.condition("plain").unwrap(), "evaluates `flag`");
    assert!(child.condition("literal == 'flag'").unwrap());
    assert!(
        child.condition("literal").is_err(),
        "a Str is not a boolean"
    );
}

#[test]
fn recursedeps_resolve_against_deps_and_conditions() {
    let mut parent = parent();
    let resolved = parent.recursedeps("src", "DEPS").expect("resolves");
    let state = |directory: &str| {
        resolved
            .iter()
            .find(|r| r.directory == directory)
            .map(|r| r.state)
    };
    assert_eq!(state("src/lib"), Some(RecursionState::Active));
    assert_eq!(state("src/third_party/both"), Some(RecursionState::Active));
    assert_eq!(state("src/extra"), Some(RecursionState::ConditionFalse));
    assert_eq!(state("src/tools"), Some(RecursionState::NotGit));
    assert_eq!(state("src/gone"), Some(RecursionState::Removed));
    assert_eq!(state("src/missing"), Some(RecursionState::NotADependency));
    let both = resolved
        .iter()
        .find(|r| r.directory == "src/third_party/both")
        .unwrap();
    assert_eq!(both.deps_path(), "src/third_party/both/BOTH.deps");
    let active: Vec<String> = resolved
        .iter()
        .filter(|r| r.state.is_active())
        .map(RecursedDep::deps_path)
        .collect();
    assert_eq!(active, ["src/lib/DEPS", "src/third_party/both/BOTH.deps"]);
}

#[test]
fn relative_paths_prefix_the_owner_directory() {
    let source = r#"
use_relative_paths = True
deps = {'third_party/a': 'https://example.com/a.git'}
recursedeps = ['third_party/a']
"#;
    let mut doc = evaluate_deps(source, &DepsEnvironment::default()).unwrap();
    assert!(doc.use_relative_paths().unwrap());
    let resolved = doc.recursedeps("src/v8", "DEPS").unwrap();
    assert_eq!(
        resolved,
        [RecursedDep {
            directory: "src/v8/third_party/a".into(),
            deps_file: "DEPS".into(),
            state: RecursionState::Active,
        }]
    );
}

#[test]
fn no_recursedeps_is_empty_and_a_malformed_entry_is_an_error() {
    let mut none = evaluate_deps("deps = {}\n", &DepsEnvironment::default()).unwrap();
    assert!(none.recursedeps("src", "DEPS").unwrap().is_empty());
    let mut bad = evaluate_deps("recursedeps = [1]\n", &DepsEnvironment::default()).unwrap();
    assert!(bad.recursedeps("src", "DEPS").is_err());
    let mut triple = evaluate_deps(
        "recursedeps = [('a', 'b', 'c')]\n",
        &DepsEnvironment::default(),
    )
    .unwrap();
    assert!(triple.recursedeps("src", "DEPS").is_err());
    let flag = evaluate_deps("use_relative_paths = 'yes'\n", &DepsEnvironment::default()).unwrap();
    assert!(flag.use_relative_paths().is_err());
}

#[test]
fn a_git_spec_without_a_url_is_not_recursed() {
    let mut parent = evaluate_deps(
        "deps = {'src/none': {'url': None}, 'src/empty': {'condition': 'True'}}\n\
         recursedeps = ['src/none', 'src/empty']\n",
        &DepsEnvironment::default(),
    )
    .unwrap();
    let resolved = parent.recursedeps("", "DEPS").unwrap();
    assert!(
        resolved.iter().all(|r| r.state == RecursionState::Removed),
        "{resolved:?}"
    );
}

#[test]
fn a_false_condition_is_reported_before_a_missing_url() {
    let mut parent = evaluate_deps(
        "deps = {'src/off': {'condition': 'False'}}\nrecursedeps = ['src/off']\n",
        &DepsEnvironment::default(),
    )
    .unwrap();
    let resolved = parent.recursedeps("", "DEPS").unwrap();
    assert_eq!(resolved[0].state, RecursionState::ConditionFalse);
}

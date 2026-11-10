use std::collections::BTreeMap;
use uast_deps::{DepsEnvironment, DepsValue as V, evaluate_deps, parse_deps};

fn env() -> DepsEnvironment {
    DepsEnvironment {
        builtins: BTreeMap::from([
            ("host_os".into(), V::String("mac".into())),
            ("checkout_mac".into(), V::Bool(true)),
            ("checkout_linux".into(), V::Bool(false)),
        ]),
        ..Default::default()
    }
}

#[test]
fn syntax_spine_is_lossless_with_fields_comments_and_python_identity() {
    let source = "# DEPS\r\nvars = {'x': Str('1')}\r\ndeps = {\n 'src/a': Var('x'), # pin\n}\n";
    let tree = parse_deps(source).unwrap();
    tree.check().unwrap();
    assert_eq!(uast_treesitter::leaf_text(&tree, source), source);
    assert!(
        tree.node(tree.root())
            .attributes
            .iter()
            .any(|(key, value)| key == "language" && value.as_text() == Some("code:python"))
    );
}

#[test]
fn preserves_specs_hooks_and_recursive_directives_as_data() {
    let source = r#"
vars = {'base': 'https://example.com', 'rev': 'abc', 'os': 'unused'}
deps = {'src/lib': Var('base') + '/lib@' + Var('rev'),
 'src/package': {'dep_type': 'cipd', 'packages': [{'package': 'tools/${{platform}}', 'version': Str('version:1')}], 'condition': 'checkout_mac'},
 'src/archive': {'dep_type': 'gcs', 'bucket': 'test', 'objects': []},
 'src/disabled': None}
hooks = [{'name': 'not-executed', 'action': ['python3', 'script.py']}]
recursedeps = ['src/lib', ('src/other', 'OTHER_DEPS')]
"#;
    let doc = evaluate_deps(source, &env()).unwrap();
    let deps = doc.statements["deps"].dict().unwrap();
    assert_eq!(
        deps["src/lib"].string().unwrap(),
        "https://example.com/lib@abc"
    );
    let package = &deps["src/package"].dict().unwrap()["packages"]
        .list()
        .unwrap()[0];
    assert_eq!(
        package.dict().unwrap()["package"].string().unwrap(),
        "tools/${platform}"
    );
    assert!(matches!(package.dict().unwrap()["version"], V::Literal(_)));
    assert_eq!(doc.statements["hooks"].list().unwrap().len(), 1);
    assert_eq!(doc.statements["recursedeps"].list().unwrap().len(), 2);
}

#[test]
fn precedence_and_two_pass_expansion_match_gclient() {
    let mut environment = env();
    environment
        .inherited
        .insert("x".into(), V::String("parent".into()));
    environment
        .builtins
        .insert("x".into(), V::String("builtin".into()));
    environment
        .overrides
        .insert("x".into(), V::String("custom".into()));
    environment
        .overrides
        .insert("not_declared".into(), V::Bool(true));
    let doc = evaluate_deps(
        "vars = {'x': 'local', 'copy': Var('x')}\ndeps = {'src/{x}': Var('copy')}\n",
        &environment,
    )
    .unwrap();
    assert_eq!(doc.variables["x"].string().unwrap(), "custom");
    assert_eq!(doc.variables["copy"].string().unwrap(), "custom");
    // Var(copy) uses the unexpanded first-pass map, just as gclient Exec does.
    assert_eq!(
        doc.statements["deps"].dict().unwrap()["src/custom"]
            .string()
            .unwrap(),
        "{x}"
    );
    assert!(!doc.variables.contains_key("not_declared"));
}

#[test]
fn strings_and_literal_wrappers_keep_python_semantics() {
    let mut doc = evaluate_deps(
        r#"
vars = {'key': 'value', 'literal': Str('False'), 'expr': 'checkout_mac and not checkout_linux'}
data = ['{ke' 'y}', r'back\slash', '\x41\u0042\103', '''multi
line''', Str('unexpanded' '{key}')]
"#,
        &env(),
    )
    .unwrap();
    let values = doc.statements["data"].list().unwrap();
    assert_eq!(values[0].string().unwrap(), "value");
    assert_eq!(values[1].string().unwrap(), r"back\slash");
    assert_eq!(values[2].string().unwrap(), "ABC");
    assert_eq!(values[3].string().unwrap(), "multi\nline");
    assert_eq!(values[4].string().unwrap(), "unexpanded{key}");
    assert!(doc.condition("expr").unwrap());
    assert!(doc.condition("literal == 'False'").unwrap());
    assert!(doc.condition("literal in ('False', 'True')").unwrap());
    assert!(doc.condition("host_os in ('mac', 'linux')").unwrap());
    assert!(doc.condition("host_os == 'm' 'ac'").unwrap());
    assert!(doc.condition("'m' in 'mac'").unwrap());
    assert_eq!(
        doc.evaluate_condition("unknown_gn_value").unwrap(),
        V::String("unknown_gn_value".into())
    );
    assert!(doc.condition("literal").is_err());
}

#[test]
fn conditions_are_boolean_eager_and_cycle_checked() {
    let mut doc = evaluate_deps("vars = {'cycle': 'other', 'other': 'cycle'}", &env()).unwrap();
    for expression in [
        "False and unknown",
        "True or unknown",
        "not 'text'",
        "cycle",
        "'a' == 'a' == 'a'",
        "1",
        "__import__('os')",
        "host_os[0]",
    ] {
        assert!(doc.condition(expression).is_err(), "{expression}");
    }
    assert!(!doc.condition("False and checkout_mac").unwrap());
    assert!(doc.condition("True or checkout_linux").unwrap());
}

#[test]
fn rejects_executable_and_unsupported_constructs_and_duplicates() {
    for source in [
        "import os",
        "print('x')",
        "deps = __import__('os').environ",
        "deps = open('/tmp/x').read()",
        "deps = [x for x in []]",
        "deps = f'{1}'",
        "deps = {'x': 1, 'x': 2}",
        "deps = {}\ndeps = {}",
        "deps = {'x': 1, **{}}",
        "deps = lambda: 1",
        "a = b = {}",
        "deps: dict = {}",
        "deps += {}",
        "deps = Var(x='x')",
        "deps = Str(1)",
        "vars = {'nested': {}}",
        "deps = '{x.attr}'",
        "deps = '{x[0]}'",
        "deps = '%s' % 'value'",
        "deps = b'bytes'",
        "deps = 1 + 2",
        "deps = {'bad':",
    ] {
        assert!(evaluate_deps(source, &env()).is_err(), "accepted {source}");
    }
}

#[test]
fn deeply_nested_values_are_safe_to_use_and_drop_on_a_small_stack() {
    // A 256 KiB thread: every operation on a 20,000-deep list must grow the
    // stack or work iteratively.
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let source = format!("data = {}0{}", "[".repeat(20_000), "]".repeat(20_000));
            let doc = evaluate_deps(&source, &env()).unwrap();
            let value = &doc.statements["data"];
            let copy = value.clone();
            assert!(copy == *value);
            assert!(!format!("{copy:?}").is_empty());
            let json = value.json();
            std::mem::forget(json); // serde_json's own drop recurses.
            drop(copy);
            drop(doc);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn large_and_deeply_nested_deps_are_not_limited() {
    let big = format!(
        "vars = {{'big': '{}'}}\ndeps = {{}}\n",
        "x".repeat(5 * 1024 * 1024)
    );
    assert!(big.len() > 4 * 1024 * 1024);
    assert!(parse_deps(&big).is_ok());
    assert!(evaluate_deps(&big, &env()).is_ok());
    let source = format!("deps = {}0{}", "[".repeat(2000), "]".repeat(2000));
    assert!(evaluate_deps(&source, &env()).is_ok());
    let mut environment = env();
    environment
        .builtins
        .insert("large".into(), V::String("x".repeat(1_000_000)));
    let source = format!("data = [{}]", vec!["Var('large')"; 100].join(","));
    let doc = evaluate_deps(&source, &environment).unwrap();
    assert_eq!(doc.statements["data"].list().unwrap().len(), 100);
}

#[test]
fn deep_condition_nesting_and_reference_chains_are_not_limited() {
    let mut environment = env();
    for index in 0..100 {
        environment.builtins.insert(
            format!("v{index}"),
            V::String(format!(
                "{}v{}{}",
                "(".repeat(40),
                index + 1,
                ")".repeat(40)
            )),
        );
    }
    environment
        .builtins
        .insert("v100".into(), V::String("host_os == 'mac'".into()));
    let mut doc = evaluate_deps("deps = {}", &environment).unwrap();
    assert!(doc.condition("v0").unwrap());
    assert!(doc.condition("not v0").is_ok());
}

#[test]
fn physical_newlines_are_normalized_like_python() {
    let doc = evaluate_deps("data = '''a\r\nb\rc'''", &env()).unwrap();
    assert_eq!(doc.statements["data"].string().unwrap(), "a\nb\nc");
}

#[test]
fn comparison_tokens_ignore_comments_and_line_continuations() {
    let mut doc = evaluate_deps("deps = {}", &env()).unwrap();
    for expression in [
        "(host_os == # target platform\n 'mac')",
        "(host_os # between operand and operator\n == 'mac')",
        "(host_os != # other platform\n 'linux')",
        "(host_os in # target platforms\n ('mac', 'linux'))",
        "host_os == \\\n 'mac'",
    ] {
        assert!(doc.condition(expression).unwrap(), "{expression}");
    }
    for expression in [
        "(host_os < # still unsupported\n 'z')",
        "(host_os == # still a chained comparison\n 'mac' == 'mac')",
    ] {
        assert!(doc.condition(expression).is_err(), "{expression}");
    }
}

#[test]
fn repeated_var_copies_are_charged_once_before_allocation() {
    let source = |count| format!("data = [{}]", vec!["Var('large')"; count].join(","));
    for large in [
        V::String("x".repeat(1024 * 1024)),
        V::Literal("x".repeat(1024 * 1024)),
    ] {
        let mut environment = env();
        environment.builtins.insert("large".into(), large);
        let doc = evaluate_deps(&source(40), &environment).unwrap();
        let values = doc.statements["data"].list().unwrap();
        assert_eq!(values.len(), 40);
        assert!(
            values
                .iter()
                .all(|value| matches!(value, V::String(value) if value.len() == 1024 * 1024))
        );
        drop(doc);
        assert!(evaluate_deps(&source(65), &environment).is_ok());
    }
}

#[test]
fn literal_membership_matches_gclient_constant_string_rules() {
    let mut doc = evaluate_deps("vars = {'literal': Str('mac')}\ndeps = {}", &env()).unwrap();
    assert!(doc.condition("literal == 'mac'").unwrap());
    assert!(doc.condition("literal in ('mac', 'linux')").unwrap());
    assert!(doc.condition("'a' in 'mac'").unwrap());
    // ConstantString has equality, but no __contains__ or iteration in depot_tools.
    assert!(doc.condition("'a' in literal").is_err());
}

#[test]
fn negative_data_is_rejected_like_gclient_unary_operations() {
    for value in ["-1", "-9223372036854775808", "+1", "~1", "-0x1", "-(1)"] {
        let error = evaluate_deps(&format!("recursion = {value}"), &env()).unwrap_err();
        assert!(
            error.to_string().contains("unary_operator"),
            "{value}: {error}"
        );
    }
    let doc = evaluate_deps("recursion = 9223372036854775807", &env()).unwrap();
    assert_eq!(doc.statements["recursion"], V::Integer(i64::MAX));
    assert!(evaluate_deps("recursion = 9223372036854775808", &env()).is_err());
}

#[test]
fn comparison_operands_ignore_unnamed_operator_tokens() {
    let mut doc = evaluate_deps(
        "vars = {'platform': 'mac', 'mode': 'debug'}\ndeps = {}",
        &env(),
    )
    .unwrap();
    assert!(doc.condition("platform == 'mac'").unwrap());
    assert!(!doc.condition("platform == 'linux'").unwrap());
    assert!(
        doc.condition("mode != 'release' and platform in ('mac', 'linux')")
            .unwrap()
    );
}

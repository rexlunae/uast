//! Emits a runnable crate for dynamically lowered units: each unit is a
//! `uast-rustgen`-rendered module and `main` runs the entry unit on
//! `uast_eval::Interpreter` with `uast_javascript::JsHost`.

mod syntax;

use crate::{LanguageId, LoweredUnit, UastSource};
use syntax::{block, call, id, let_mut, method, scoped, statement, string_literal, tok};
use uast_rustgen::{FileContent, RustCrate, RustSyntax as S, dynamic};

/// The crate for dynamically lowered units, rendered on the evaluator's
/// runtime with the JavaScript host.
pub fn crate_for(
    units: &[LoweredUnit],
    package: &str,
    source: &UastSource,
) -> Result<RustCrate, String> {
    let entry = entry_index(units);
    let mut files = Vec::new();
    let mut items = Vec::new();
    let mut main_body = vec![];
    for (index, unit) in units.iter().enumerate() {
        let module = dynamic::module(&unit.program)
            .map_err(|error| format!("{}: {error}", unit.path.display()))?;
        let module_name = format!("u{index}");
        items.push(S::node(
            "mod_item",
            vec![tok("mod"), id(&module_name).at("name"), tok(";")],
        ));
        files.push((format!("src/{module_name}.rs"), FileContent::Rust(module)));
    }
    let host_path = host_path(units, entry)?;
    main_body.push(let_mut(
        "host",
        call(scoped(&[host_path, "JsHost", "new"]), vec![]),
    ));
    for (index, unit) in units.iter().enumerate() {
        if index == entry {
            continue;
        }
        let module_name = format!("u{index}");
        main_body.push(statement(method(
            id("host"),
            "add_module",
            vec![
                string_literal(&unit.path.to_string_lossy()),
                call(scoped(&[&module_name, "code"]), vec![]),
            ],
        )));
    }
    main_body.push(let_mut(
        "interpreter",
        call(
            scoped(&["uast_eval", "Interpreter", "new"]),
            vec![id("host")],
        ),
    ));
    let condition = method(
        method(
            id("interpreter"),
            "run_code",
            vec![call(scoped(&[&format!("u{entry}"), "code"]), vec![])],
        ),
        "is_err",
        vec![],
    );
    let exit = call(
        scoped(&["std", "process", "exit"]),
        vec![S::leaf("integer_literal", "1")],
    );
    main_body.push(statement(S::node(
        "if_expression",
        vec![
            tok("if"),
            condition.at("condition"),
            block(vec![statement(exit)]).at("consequence"),
        ],
    )));
    let main_function = S::node(
        "function_item",
        vec![
            tok("fn"),
            id("main").at("name"),
            S::node("parameters", vec![tok("("), tok(")")]).at("parameters"),
            block(main_body).at("body"),
        ],
    );
    items.push(main_function);
    files.push((
        "src/main.rs".into(),
        FileContent::Rust(S::node("source_file", items)),
    ));
    let mut manifest = format!(
        "[package]\nname = {package:?}\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n"
    );
    let dependencies = ["uast-eval", "uast-javascript"];
    for dependency in dependencies {
        manifest.push_str(&format!(
            "{dependency} = {}\n",
            dependency_spec(dependency, source)
        ));
    }
    files.push(("Cargo.toml".into(), FileContent::Text(manifest)));
    if let Some(lock) = workspace_lockfile(source, &dependencies)? {
        files.push(("Cargo.lock".into(), FileContent::Text(lock)));
    }
    Ok(RustCrate {
        name: package.to_string(),
        files,
    })
}

fn entry_index(units: &[LoweredUnit]) -> usize {
    let by_stem = |wanted: &str| {
        units.iter().position(|unit| {
            unit.path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem.eq_ignore_ascii_case(wanted))
        })
    };
    by_stem("main").or_else(|| by_stem("index")).unwrap_or(0)
}

fn host_path(units: &[LoweredUnit], entry: usize) -> Result<&'static str, String> {
    let language = &units.get(entry).unwrap_or(&units[0]).language;
    match language {
        LanguageId::JavaScript | LanguageId::TypeScript => Ok("uast_javascript"),
        other => Err(format!(
            "dynamic lowering for language {other} has no runtime host"
        )),
    }
}

/// The workspace lockfile when the path dependencies live in that workspace.
///
/// Emitting it keeps the generated crate on the versions the workspace
/// already resolved, so an offline build finds the cached crates instead of
/// resolving newer versions from the registry index.
fn workspace_lockfile(
    source: &UastSource,
    dependencies: &[&str],
) -> Result<Option<String>, String> {
    let UastSource::Path(root) = source else {
        return Ok(None);
    };
    let in_workspace = dependencies
        .iter()
        .any(|name| root.join("crates").join(name).join("Cargo.toml").is_file());
    let lock = root.join("Cargo.lock");
    if !in_workspace || !lock.is_file() {
        return Ok(None);
    }
    std::fs::read_to_string(&lock)
        .map(Some)
        .map_err(|error| format!("cannot read {}: {error}", lock.display()))
}

fn dependency_spec(name: &str, source: &UastSource) -> String {
    match source {
        UastSource::Path(root) => {
            let nested = root.join("crates").join(name);
            let path = if nested.join("Cargo.toml").is_file() {
                nested
            } else {
                root.clone()
            };
            format!("{{ path = {:?} }}", path.display().to_string())
        }
        other => format!("{{ {} }}", other.dependency_spec()),
    }
}

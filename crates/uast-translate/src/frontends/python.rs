use crate::{
    EmittedFile, FileContext, FileRole, Frontend, FrontendError, FrontendInput, LanguageId,
    LoweredUnit, LoweringMode, MigrationNote, TranslateOptions, UastSource,
};
use std::collections::HashSet;
use std::path::Path;
use uast_core::ProgressSink;
use uast_python::ModuleInfo;
use uast_rustgen::{FileContent, RustCrate, RustSyntax as S};

/// The Python frontend: the static typed subset first, then component-level
/// dynamic fallback over `uast-eval` and the Python host.
pub struct PythonFrontend;

impl Frontend for PythonFrontend {
    fn language(&self) -> LanguageId {
        LanguageId::Python
    }

    fn handles_file(&self, path: &Path, _context: &FileContext<'_>) -> Option<FileRole> {
        match path.extension().and_then(|extension| extension.to_str()) {
            Some("py") => Some(FileRole::CompiledUnit),
            Some("pyi") => Some(FileRole::Ignored),
            _ => None,
        }
    }

    fn lower(
        &self,
        input: &FrontendInput<'_>,
        _sink: &dyn ProgressSink,
    ) -> Result<LoweredUnit, FrontendError> {
        let tree = uast_python::parse(input.source).map_err(|error| {
            FrontendError::located(
                input.path,
                error.line,
                error.column,
                "python parse",
                error.message,
            )
        })?;
        let static_info = module_info(input, true);
        let standalone = is_standalone_script(input);
        match uast_python::lower_static_with_entry(&tree, input.source, &static_info, standalone) {
            Ok((program, _init)) => {
                let has_entry = program
                    .functions
                    .iter()
                    .any(|function| function.name == "__uast_entry");
                let mut unit = LoweredUnit::new(LanguageId::Python, input.path, program)
                    .with_mode(LoweringMode::Static);
                if has_entry {
                    unit = unit.with_entry("__uast_entry");
                }
                Ok(unit)
            }
            Err(error) => {
                if !input.policy().allows_dynamic() {
                    return Err(FrontendError::located(
                        input.path,
                        error.line,
                        error.column,
                        "dynamic construct",
                        format!(
                            "{} (refused under StrictStatic: the typed static subset cannot lower this)",
                            error.message
                        ),
                    ));
                }
                let dynamic_info = module_info(input, false);
                let program =
                    uast_python::lower(&tree, input.source, &dynamic_info).map_err(|error| {
                        FrontendError::located(
                            input.path,
                            error.line,
                            error.column,
                            "python lowering",
                            error.message,
                        )
                    })?;
                let note = MigrationNote::at(
                    input.path.display().to_string(),
                    format!(
                        "dynamic runtime used (uast-eval + uast-python): {}",
                        error.message
                    ),
                );
                Ok(LoweredUnit::new(LanguageId::Python, input.path, program)
                    .with_mode(LoweringMode::Dynamic)
                    .with_notes(vec![note]))
            }
        }
    }

    fn emit_dynamic(
        &self,
        units: &[LoweredUnit],
        package: &str,
        options: &TranslateOptions,
    ) -> Result<Option<Vec<EmittedFile>>, FrontendError> {
        let [unit] = units else {
            return Err(FrontendError::new(
                "dynamic Python lowering supports one module component at a time",
            ));
        };
        if unit.mode != LoweringMode::Dynamic {
            return Ok(None);
        }
        let module = uast_rustgen::dynamic::module(&unit.program).map_err(|error| {
            FrontendError::new(format!("dynamic Python module emission failed: {error}"))
        })?;
        let manifest = dynamic_manifest(package, &options.uast_source);
        let migration = migration_notes(unit);
        let krate = RustCrate {
            name: package.to_string(),
            files: vec![
                ("Cargo.toml".into(), FileContent::Text(manifest)),
                ("src/main.rs".into(), FileContent::Rust(dynamic_main())),
                ("src/translated.rs".into(), FileContent::Rust(module)),
                ("MIGRATION.md".into(), FileContent::Text(migration)),
            ],
        };
        let tree = krate.tree().map_err(|error| {
            FrontendError::new(format!("building the dynamic Python crate failed: {error}"))
        })?;
        let rendered = uast_rustgen::render_crate(&tree).map_err(|error| {
            FrontendError::new(format!(
                "rendering the dynamic Python crate failed: {error}"
            ))
        })?;
        Ok(Some(
            rendered
                .into_iter()
                .map(|(path, contents)| EmittedFile::new(path, contents))
                .collect(),
        ))
    }
}

fn module_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("__main__");
    if stem == "__init__" {
        path.parent()
            .and_then(|parent| parent.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("__init__")
            .to_string()
    } else if stem == "main" || stem == "__main__" {
        "__main__".to_string()
    } else {
        stem.to_string()
    }
}

fn package_name(path: &Path) -> String {
    path.parent()
        .map(|parent| {
            parent
                .components()
                .filter_map(|component| component.as_os_str().to_str())
                .collect::<Vec<_>>()
                .join(".")
        })
        .unwrap_or_default()
}

/// Whether `input` is a standalone script: a top-level Python file that no
/// other selected Python file imports, and that is the only such script.
fn is_standalone_script(input: &FrontendInput<'_>) -> bool {
    let path = input.path;
    if path.extension().and_then(|extension| extension.to_str()) != Some("py") {
        return false;
    }
    if path
        .parent()
        .is_some_and(|parent| !parent.as_os_str().is_empty())
    {
        return false;
    }
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };
    if matches!(stem, "__init__" | "main" | "__main__") {
        return false;
    }
    let python_paths: Vec<_> = input
        .context
        .sources
        .iter()
        .filter(|source| source.extension().and_then(|extension| extension.to_str()) == Some("py"))
        .collect();
    if python_paths.iter().any(|source| {
        matches!(
            source.file_stem().and_then(|stem| stem.to_str()),
            Some("main" | "__main__")
        )
    }) {
        return false;
    }
    let mut imported = HashSet::new();
    for source in &python_paths {
        let Ok(text) = std::fs::read_to_string(input.context.root.join(source)) else {
            continue;
        };
        let Ok(tree) = uast_python::parse(&text) else {
            continue;
        };
        imported.extend(uast_python::imported_module_names(&tree, &text));
    }
    let unimported_roots = python_paths
        .iter()
        .filter(|source| {
            if source
                .parent()
                .is_some_and(|parent| !parent.as_os_str().is_empty())
            {
                return false;
            }
            let Some(stem) = source.file_stem().and_then(|stem| stem.to_str()) else {
                return false;
            };
            !matches!(stem, "__init__" | "main" | "__main__") && !imported.contains(stem)
        })
        .count();
    unimported_roots == 1 && !imported.contains(stem)
}

fn module_info(input: &FrontendInput<'_>, absolute_file: bool) -> ModuleInfo {
    let file = if absolute_file {
        input
            .context
            .root
            .join(input.path)
            .to_string_lossy()
            .into_owned()
    } else {
        input.path.to_string_lossy().into_owned()
    };
    ModuleInfo {
        name: module_name(input.path),
        file,
        package: package_name(input.path),
        in_place: false,
    }
}

fn migration_notes(unit: &LoweredUnit) -> String {
    let mut text = String::from(
        "# Migration notes\n\nThe translated Python module runs on the dynamic runtime \
         (`uast-eval` with the `uast-python` host).\n\n",
    );
    if unit.notes.is_empty() {
        text.push_str("- dynamic runtime used (uast-eval + uast-python)\n");
    }
    for note in &unit.notes {
        match &note.path {
            Some(path) => text.push_str(&format!("- `{path}`: {}\n", note.message)),
            None => text.push_str(&format!("- {}\n", note.message)),
        }
    }
    text
}

fn dependency(crate_name: &str, source: &UastSource) -> String {
    match source {
        UastSource::Path(path) => {
            let path = if path.file_name().and_then(|name| name.to_str()) == Some(crate_name) {
                path.clone()
            } else {
                path.join("crates").join(crate_name)
            };
            format!(
                "{crate_name} = {{ path = {:?} }}",
                path.display().to_string()
            )
        }
        other => format!("{crate_name} = {{ {} }}", other.dependency_spec()),
    }
}

fn dynamic_manifest(package: &str, source: &UastSource) -> String {
    format!(
        "[package]\nname = {package:?}\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
         [dependencies]\n{}\n{}\n\n[workspace]\n",
        dependency("uast-eval", source),
        dependency("uast-python", source),
    )
}

fn tok(text: &str) -> S {
    S::token(text)
}

fn id(name: &str) -> S {
    S::leaf("identifier", name)
}

fn call(function: S, args: Vec<S>) -> S {
    S::node(
        "call_expression",
        vec![function.at("function"), arguments(args)],
    )
}

fn arguments(args: Vec<S>) -> S {
    let mut children = vec![tok("(")];
    for (index, argument) in args.into_iter().enumerate() {
        if index > 0 {
            children.push(tok(","));
        }
        children.push(argument);
    }
    children.push(tok(")"));
    S::node("arguments", children).at("arguments")
}

fn method(receiver: S, name: &str, args: Vec<S>) -> S {
    call(
        S::node(
            "field_expression",
            vec![
                receiver.at("value"),
                tok("."),
                S::leaf("field_identifier", name).at("field"),
            ],
        ),
        args,
    )
}

fn scoped(path: &[&str]) -> S {
    let mut node = S::leaf("identifier", path[0]);
    for part in &path[1..] {
        node = S::node(
            "scoped_identifier",
            vec![
                node.at("path"),
                tok("::"),
                S::leaf("identifier", *part).at("name"),
            ],
        );
    }
    node
}

fn generic(name: &str, args: Vec<S>) -> S {
    let mut children = vec![tok("<")];
    for (index, argument) in args.into_iter().enumerate() {
        if index > 0 {
            children.push(tok(","));
        }
        children.push(argument);
    }
    children.push(tok(">"));
    S::node(
        "generic_type",
        vec![
            S::leaf("type_identifier", name).at("type"),
            S::node("type_arguments", children).at("type_arguments"),
        ],
    )
}

fn let_typed(name: &str, ty: S, value: S) -> S {
    S::node(
        "let_declaration",
        vec![
            tok("let"),
            id(name).at("pattern"),
            tok(":"),
            ty.at("type"),
            tok("="),
            value.at("value"),
            tok(";"),
        ],
    )
}

fn let_inferred(name: &str, mutable: bool, value: S) -> S {
    let mut children = vec![tok("let")];
    if mutable {
        children.push(S::leaf("mutable_specifier", "mut"));
    }
    children.extend([
        id(name).at("pattern"),
        tok("="),
        value.at("value"),
        tok(";"),
    ]);
    S::node("let_declaration", children)
}

fn block(statements: Vec<S>) -> S {
    let mut children = vec![tok("{")];
    children.extend(statements);
    children.push(tok("}"));
    S::node("block", children)
}

fn statement(expression: S) -> S {
    if matches!(expression.kind.as_str(), "if_expression" | "block") {
        S::node("expression_statement", vec![expression])
    } else {
        S::node("expression_statement", vec![expression, tok(";")])
    }
}

fn dynamic_main() -> S {
    let argv_value = method(
        call(scoped(&["std", "env", "args"]), vec![]),
        "collect",
        vec![],
    );
    let argv = let_typed(
        "argv",
        generic("Vec", vec![S::leaf("type_identifier", "String")]),
        argv_value,
    );
    let host_value = call(
        scoped(&["uast_python", "PythonHost", "new"]),
        vec![
            scoped(&["uast_python", "RealEnvironment"]),
            id("argv"),
            call(scoped(&["Vec", "new"]), vec![]),
        ],
    );
    let host = let_inferred("host", false, host_value);
    let interpreter = let_inferred(
        "interpreter",
        true,
        call(
            scoped(&["uast_eval", "Interpreter", "new"]),
            vec![id("host")],
        ),
    );
    let result = let_inferred(
        "result",
        false,
        method(
            id("interpreter"),
            "run_code",
            vec![call(scoped(&["translated", "code"]), vec![])],
        ),
    );
    let fail = block(vec![statement(call(
        scoped(&["std", "process", "exit"]),
        vec![S::leaf("integer_literal", "1i32")],
    ))]);
    let check = S::node(
        "if_expression",
        vec![
            tok("if"),
            method(id("result"), "is_err", vec![]).at("condition"),
            fail.at("consequence"),
        ],
    );
    let body = block(vec![argv, host, interpreter, result, statement(check)]);
    let main_item = S::node(
        "function_item",
        vec![
            tok("fn"),
            id("main").at("name"),
            S::node("parameters", vec![tok("("), tok(")")]).at("parameters"),
            body.at("body"),
        ],
    );
    let mod_item = S::node(
        "mod_item",
        vec![tok("mod"), id("translated").at("name"), tok(";")],
    );
    S::node("source_file", vec![mod_item, main_item])
}

use crate::cmake_extractor::HOST_TOOLCHAIN;
use crate::cmake_paths::{is_header_source, push_unique};
use std::collections::HashMap;
use std::path::Path;
use uast_build::{
    BuildError, BuildGraph, CompilerInvocation, Target, TargetKind, absolute_from, graph_path,
    read_compile_commands,
};
use uast_core::ProgressSink;

/// Applies the build's `compile_commands.json` to `graph`, if there is one.
///
/// Every command's compiler is checked with `probe_may_run` before the
/// command is read for flags.
pub(crate) fn enrich(
    root: &Path,
    build_dir: &Path,
    graph: &mut BuildGraph,
    sink: &dyn ProgressSink,
) -> Result<(), BuildError> {
    let path = [
        build_dir.join("compile_commands.json"),
        root.join("compile_commands.json"),
    ]
    .into_iter()
    .find(|path| path.is_file());
    let Some(path) = path else {
        return Ok(());
    };
    let commands = read_compile_commands(&path)?;
    for command in &commands {
        command.validate_compiler(root)?;
    }
    if graph.targets.is_empty() {
        let mut target = Target::new(TargetKind::SourceSet, HOST_TOOLCHAIN);
        for command in &commands {
            let source = command.source_path_in_graph(root);
            push_source(&mut target, &source);
            let invocation = command.invocation()?;
            let working_dir = command.working_directory(root);
            apply_command(&mut target, root, &working_dir, &invocation);
        }
        graph.targets.insert("//:compile_commands".into(), target);
        return Ok(());
    }
    let mut by_source: HashMap<String, Vec<String>> = HashMap::new();
    let mut by_name: HashMap<String, String> = HashMap::new();
    for (label, target) in &graph.targets {
        for source in target.sources.iter().chain(&target.public) {
            by_source
                .entry(source.clone())
                .or_default()
                .push(label.clone());
        }
        if let Some(name) = label.rsplit(':').next() {
            by_name
                .entry(name.to_string())
                .or_insert_with(|| label.clone());
        }
    }
    let mut unmatched = 0usize;
    for command in &commands {
        let source = command.source_path_in_graph(root);
        let mut matched = by_source.get(&source).cloned().unwrap_or_default();
        if matched.is_empty()
            && let Some(name) = target_name_from_output(command.output.as_deref())
            && let Some(label) = by_name.get(name)
        {
            matched.push(label.clone());
        }
        if matched.is_empty() {
            unmatched += 1;
            continue;
        }
        let invocation = command.invocation()?;
        let working_dir = command.working_directory(root);
        for label in matched {
            if let Some(target) = graph.targets.get_mut(&label) {
                push_source(target, &source);
                apply_command(target, root, &working_dir, &invocation);
            }
        }
    }
    if unmatched > 0 {
        sink.warn(&format!(
            "{unmatched} compile_commands.json entries did not name a CMake target"
        ));
    }
    Ok(())
}

fn push_source(target: &mut Target, source: &str) {
    if is_header_source(source) {
        push_unique(&mut target.public, source.to_string());
    }
    push_unique(&mut target.sources, source.to_string());
}

fn target_name_from_output(output: Option<&str>) -> Option<&str> {
    let output = output?;
    let marker = "CMakeFiles/";
    let start = output.find(marker)? + marker.len();
    let rest = &output[start..];
    let end = rest.find(".dir")?;
    Some(&rest[..end])
}

fn apply_command(
    target: &mut Target,
    root: &Path,
    working_dir: &Path,
    invocation: &CompilerInvocation,
) {
    for include in &invocation.includes {
        let location = graph_path(root, absolute_from(working_dir, Path::new(include)));
        push_unique(&mut target.include_dirs, location);
    }
    for define in &invocation.defines {
        let text = define.strip_prefix("-D").unwrap_or(define);
        if !text.is_empty() {
            push_unique(&mut target.defines, text.to_string());
        }
    }
    for flag in &invocation.flags {
        push_unique(&mut target.cflags, flag.clone());
    }
}

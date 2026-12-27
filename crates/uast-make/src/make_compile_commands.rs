use crate::make_graph::HOST_TOOLCHAIN;
use std::collections::HashMap;
use std::path::Path;
use uast_build::{
    BuildError, BuildGraph, CompiledLanguage, CompilerInvocation, Target, TargetKind,
    absolute_from, graph_path, read_compile_commands,
};
use uast_core::ProgressSink;

/// Applies the tree's `compile_commands.json` to `graph`, if there is one.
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
        graph.default_targets = vec!["//:compile_commands".into()];
        return Ok(());
    }
    let mut by_source: HashMap<String, Vec<String>> = HashMap::new();
    for (label, target) in &graph.targets {
        for source in target.sources.iter().chain(&target.public) {
            by_source
                .entry(source.clone())
                .or_default()
                .push(label.clone());
        }
    }
    let mut unmatched = 0usize;
    for command in &commands {
        let source = command.source_path_in_graph(root);
        let Some(labels) = by_source.get(&source).cloned() else {
            unmatched += 1;
            continue;
        };
        let invocation = command.invocation()?;
        let working_dir = command.working_directory(root);
        for label in labels {
            if let Some(target) = graph.targets.get_mut(&label) {
                push_source(target, &source);
                apply_command(target, root, &working_dir, &invocation);
            }
        }
    }
    if unmatched > 0 {
        sink.warn(&format!(
            "{unmatched} compile_commands.json entries did not name a Make target"
        ));
    }
    Ok(())
}

fn push_source(target: &mut Target, source: &str) {
    if CompiledLanguage::is_header(Path::new(source))
        && !target.public.iter().any(|existing| existing == source)
    {
        target.public.push(source.to_string());
    }
    if !target.sources.iter().any(|existing| existing == source) {
        target.sources.push(source.to_string());
    }
}

fn apply_command(
    target: &mut Target,
    root: &Path,
    working_dir: &Path,
    invocation: &CompilerInvocation,
) {
    for include in &invocation.includes {
        let location = graph_path(root, absolute_from(working_dir, Path::new(include)));
        if !target.include_dirs.contains(&location) {
            target.include_dirs.push(location);
        }
    }
    for define in &invocation.defines {
        let text = define.strip_prefix("-D").unwrap_or(define);
        if !text.is_empty() && !target.defines.iter().any(|existing| existing == text) {
            target.defines.push(text.to_string());
        }
    }
    for flag in &invocation.flags {
        if !target.cflags.contains(flag) {
            target.cflags.push(flag.clone());
        }
    }
}

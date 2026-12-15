use crate::{Host, NodeKind, Settings, evaluate, kind_of, parse};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use uast_build::TargetKind;

/// Files held in memory, by system path.
#[derive(Clone)]
struct Memory(HashMap<PathBuf, String>);

impl Memory {
    fn new(files: &[(&str, &str)]) -> Self {
        Self(
            files
                .iter()
                .map(|(p, c)| (Path::new("/src").join(p), c.to_string()))
                .collect(),
        )
    }
}

impl Host for Memory {
    fn read(&mut self, path: &Path) -> Result<String, String> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| format!("no file {}", path.display()))
    }
    fn exists(&mut self, path: &Path) -> bool {
        self.0.contains_key(path)
    }
    fn is_dir(&mut self, path: &Path) -> bool {
        self.0.keys().any(|p| p != path && p.starts_with(path))
    }
    fn list_dir(&mut self, path: &Path) -> Result<Vec<(String, bool)>, String> {
        let mut out = std::collections::BTreeSet::new();
        for p in self.0.keys() {
            if let Ok(rest) = p.strip_prefix(path) {
                let mut parts = rest.components();
                if let Some(first) = parts.next() {
                    let name = first.as_os_str().to_string_lossy().into_owned();
                    out.insert((name, parts.next().is_some()));
                }
            }
        }
        // A directory is there when a file is under it.
        if out.is_empty() {
            return Err(format!(
                "cannot list {}: No such file or directory",
                path.display()
            ));
        }
        Ok(out.into_iter().collect())
    }
    fn getenv(&mut self, _: &str) -> String {
        String::new()
    }
    fn exec_script(&mut self, script: &Path, args: &[String], _: &Path) -> Result<String, String> {
        // A probe of a toolchain this machine does not have.
        if script.ends_with("probe_sdk.py") || script.ends_with("sdk_info.py") {
            return Err("Traceback (most recent call last):\nNo SDK here".into());
        }
        Ok(format!("[\"{}\", {}]", script.display(), args.len()))
    }
}

const DOTFILE: &str = "buildconfig = \"//build/BUILDCONFIG.gn\"\n";

const BUILDCONFIG: &str = r#"
if (target_os == "") {
  target_os = host_os
}
if (current_os == "") {
  current_os = target_os
}
is_linux = current_os == "linux"
declare_args() {
  is_debug = true
  extra = []
}
default_configs = [ "//build:compiler" ]
foreach(t, [ "source_set", "executable", "static_library" ]) {
  set_defaults(t) {
    configs = default_configs
  }
}
template("component") {
  source_set(target_name) {
    forward_variables_from(invoker, "*")
  }
}
set_default_toolchain("//build/toolchain:host")
"#;

const BUILD_BUILD: &str = r#"
config("compiler") {
  defines = [ "COMPILER" ]
  if (is_debug) {
    defines += [ "DEBUG" ]
  }
  configs = [ ":warnings" ]
}
config("warnings") {
  cflags = [ "-Wall" ]
}
"#;

const TOOLCHAIN_BUILD: &str = r#"
toolchain("host") {
  tool("cc") {
    command = "clang -c {{source}}"
  }
  tool("cxx") {
    command = "clang++ -c {{source}}"
  }
  toolchain_args = {
    current_os = "linux"
  }
}
toolchain("lists") {
  # A command given as a list is not one GN takes, but the tool is still
  # defined: its sources are compiled, and it has no command to export.
  tool("cxx") {
    command = [ "clang++", "-c" ]
  }
  tool("asm") {
  }
}
toolchain("other") {
  toolchain_args = {
    current_os = "other"
    is_debug = false
  }
}
"#;

const ROOT_BUILD: &str = r#"
import("//base/base.gni")
# The program.
executable("app") {
  sources = [ "main.cc" ]
  deps = [ "//base", ":gen" ]
  configs -= [ "//build:compiler" ]
  configs += [ "//build:compiler" ]
}
action("gen") {
  script = "gen.py"
  outputs = [ "$target_gen_dir/gen.h" ]
  args = rebase_path(outputs, root_build_dir) + [ "--list={{response_file_name}}" ]
  response_file_contents = rebase_path([ "a.in", "b.in" ], root_build_dir)
}
group("tools") {
  deps = [ "//base(//build/toolchain:other)", "//base(//build/toolchain:lists)" ]
}
"#;

const BASE_GNI: &str = "base_flag = \"BASE_${is_debug}\"\n_private = 1\n";

const BASE_BUILD: &str = r#"
import("base.gni")
config("base_public") {
  include_dirs = [ "include" ]
  defines = [ base_flag ]
}
component("base") {
  sources = [ "a.cc", "../base/b.cc", "a.h", "mac.mm", "arm.S" ]
  if (is_linux) {
    sources += [ "linux.cc" ]
  }
  public_configs = [ ":base_public" ]
}
"#;

fn tree() -> Memory {
    Memory::new(&[
        (".gn", DOTFILE),
        ("build/BUILDCONFIG.gn", BUILDCONFIG),
        ("build/BUILD.gn", BUILD_BUILD),
        ("build/toolchain/BUILD.gn", TOOLCHAIN_BUILD),
        ("BUILD.gn", ROOT_BUILD),
        ("base/base.gni", BASE_GNI),
        ("base/BUILD.gn", BASE_BUILD),
        ("out/Default/args.gn", "is_debug = false\n"),
    ])
}

#[test]
fn files_parse_into_lossless_trees() {
    let tree = parse(ROOT_BUILD, "//BUILD.gn").unwrap();
    tree.check().unwrap();
    let body = tree.body().unwrap();
    assert_eq!(kind_of(&tree, body), Some(NodeKind::File));
    let comments = tree
        .pre_order_ids()
        .into_iter()
        .filter(|&id| kind_of(&tree, id) == Some(NodeKind::Comment))
        .count();
    assert_eq!(comments, 1);
    // Every byte that is not whitespace is under a token.
    let mut covered = vec![false; ROOT_BUILD.len()];
    for id in tree.pre_order_ids() {
        if kind_of(&tree, id).is_some_and(NodeKind::is_token) {
            let s = tree.node(id).span;
            covered[s.start as usize..s.end as usize].fill(true);
        }
    }
    for (i, c) in ROOT_BUILD.char_indices() {
        assert!(
            c.is_whitespace() || covered[i],
            "byte {i} ({c:?}) is in no token"
        );
    }
}

#[test]
fn a_build_is_evaluated_from_its_files() {
    let mut host = tree();
    let graph = evaluate(linux(), &mut host).unwrap();
    let app = &graph.targets["//:app"];
    assert_eq!(app.kind, TargetKind::Executable);
    assert_eq!(app.sources, ["main.cc"]);
    // Its own config (args.gn turned is_debug off), its sub-config, and the
    // public config of what it depends on.
    assert_eq!(app.defines, ["COMPILER", "BASE_false"]);
    assert_eq!(app.cflags, ["-Wall"]);
    assert_eq!(app.include_dirs, ["base/include"]);
    let base = &graph.targets["//base:base"];
    assert_eq!(base.kind, TargetKind::SourceSet);
    // Objective-C++ and assembly are not compiled where the toolchain has
    // no `objcxx` or `asm` tool, as GN leaves them out; a header is kept.
    assert_eq!(
        base.sources,
        ["base/a.cc", "base/b.cc", "base/a.h", "base/linux.cc"]
    );
    let gen_target = &graph.targets["//:gen"];
    assert_eq!(gen_target.outputs, ["out/Default/gen/gen.h"]);
    let action = gen_target.action.as_ref().unwrap();
    assert_eq!(action.script, "gen.py");
    assert_eq!(action.args, ["gen/gen.h", "--list={{response_file_name}}"]);
    assert_eq!(
        action.response_file_contents.as_deref(),
        Some(&["../../a.in".to_string(), "../../b.in".to_string()][..])
    );
    // The other toolchain evaluated BUILDCONFIG with its own arguments.
    let other = &graph.targets["//base:base(//build/toolchain:other)"];
    // A tool whose command is not a string is still defined: its sources
    // are compiled (`cxx`, `asm`), and there is no command to export.
    let lists = &graph.targets["//base:base(//build/toolchain:lists)"];
    assert_eq!(
        lists.sources,
        [
            "base/a.cc",
            "base/b.cc",
            "base/a.h",
            "base/arm.S",
            "base/linux.cc"
        ]
    );
    assert_eq!(graph.toolchains["//build/toolchain:lists"].cxx, None);
    // A toolchain with no tools at all keeps everything listed.
    assert_eq!(
        other.sources,
        [
            "base/a.cc",
            "base/b.cc",
            "base/a.h",
            "base/mac.mm",
            "base/arm.S"
        ]
    );
    assert!(graph.default_targets.contains(&"//:app".to_string()));
    assert!(
        !graph
            .default_targets
            .contains(&"//base:base(//build/toolchain:other)".to_string())
    );
    assert_eq!(
        graph.toolchains["//build/toolchain:host"].cxx.as_deref(),
        Some("clang++ -c {{source}}")
    );
    assert_eq!(graph.build_dir, "out/Default");
}

#[test]
fn assembly_takes_its_own_flags_and_tool() {
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/build/BUILD.gn"),
        format!("{BUILD_BUILD}config(\"asm\") {{\n  asmflags = [ \"-m64\" ]\n}}\n"),
    );
    host.0.insert(
        PathBuf::from("/src/build/toolchain/BUILD.gn"),
        TOOLCHAIN_BUILD.replace(
            "  toolchain_args = {\n    current_os = \"linux\"",
            "  tool(\"asm\") {\n    command = \"clang {{asmflags}} -c {{source}}\"\n  }\n  \
             toolchain_args = {\n    current_os = \"linux\"",
        ),
    );
    host.0.insert(
        PathBuf::from("/src/base/BUILD.gn"),
        BASE_BUILD.replace(
            "  public_configs = [ \":base_public\" ]",
            "  asmflags = [ \"-DFAST\" ]\n  public_configs = [ \":base_public\", \"//build:asm\" ]",
        ),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    let base = &graph.targets["//base:base"];
    // The target's own flags, then its configurations'; none of them are
    // compiler flags.
    assert_eq!(base.asmflags, ["-DFAST", "-m64"]);
    assert_eq!(base.cflags, ["-Wall"]);
    assert!(base.sources.contains(&"base/arm.S".to_string()));
    assert_eq!(
        graph.toolchains["//build/toolchain:host"].asm.as_deref(),
        Some("clang {{asmflags}} -c {{source}}")
    );
    // What uses it gets the flags of its public configuration, not its own.
    assert_eq!(graph.targets["//:app"].asmflags, ["-m64"]);
}

#[test]
fn errors_say_where() {
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/base/BUILD.gn"),
        "source_set(\"base\") {\n  sources = [ undefined_thing ]\n}\n".into(),
    );
    let e = evaluate(linux(), &mut host).unwrap_err();
    assert_eq!(e.path, "//base/BUILD.gn");
    assert_eq!(e.line, 2);
    assert!(e.message.contains("undefined_thing"), "{e}");
}

#[test]
fn script_results_come_from_the_host() {
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/base/BUILD.gn"),
        "r = exec_script(\"x.py\", [\"a\"], \"json\")\nassert(r[1] == 1)\ngroup(\"base\") {}\n"
            .into(),
    );
    evaluate(linux(), &mut host).unwrap();
}

/// A build of one executable using a config `BUILDCONFIG.gn` defines, with
/// nothing reaching the toolchain's directory.
fn default_only() -> Memory {
    Memory::new(&[
        (".gn", DOTFILE),
        (
            "build/BUILDCONFIG.gn",
            "config(\"common\") {\n  defines = [ \"COMMON\" ]\n}\nset_default_toolchain(\"//build/toolchain:host\")\n",
        ),
        ("build/toolchain/BUILD.gn", TOOLCHAIN_BUILD),
        (
            "BUILD.gn",
            "executable(\"app\") {\n  configs = [ \"//build:common\" ]\n  if (path_exists(\"//assets\")) {\n    defines = [ \"ASSETS\" ]\n  }\n}\n",
        ),
        ("assets/data.txt", "x"),
    ])
}

#[test]
fn configs_from_buildconfig_and_the_default_toolchain_are_found() {
    let mut host = default_only();
    let graph = evaluate(linux(), &mut host).unwrap();
    let app = &graph.targets["//:app"];
    assert_eq!(app.defines, ["ASSETS", "COMMON"]);
    assert_eq!(
        graph.toolchains["//build/toolchain:host"].c.as_deref(),
        Some("clang -c {{source}}")
    );
}

#[test]
fn every_kind_of_dependency_must_name_a_target() {
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "group(\"app\") {\n  data_deps = [ \"//assets:missing\" ]\n}\n".into(),
    );
    host.0
        .insert(PathBuf::from("/src/assets/BUILD.gn"), String::new());
    let e = evaluate(linux(), &mut host).unwrap_err();
    assert!(e.message.contains("//assets:missing"), "{e}");
    assert!(e.message.contains("//:app"), "{e}");
}

/// Settings for the test tree as built on Linux x64, whatever machine runs
/// the tests: the tree's BUILDCONFIG chooses sources by `host_os`.
fn linux() -> Settings {
    let mut settings = Settings::new("/src", "out/Default");
    settings.host_os = "linux".into();
    settings.host_cpu = "x64".into();
    settings
}

#[test]
fn templates_called_in_templates_see_their_invokers_name() {
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        r#"
template("inner") {
  group("${target_name}_g") {
    # GN's forwarding clobbers, the block's own target_name too.
    forward_variables_from(invoker, "*")
    assert(target_name == invoker.target_name)
  }
}
template("outer") {
  foreach(n, [ "a", "b" ]) {
    inner("${target_name}_$n") {
      assert(invoker.target_name == "app")
      visibility = [ ":${invoker.target_name}" ]
    }
  }
  group(target_name) {
    deps = [ ":${target_name}_a_g", ":${target_name}_b_g" ]
  }
}
outer("app") {
}
"#
        .into(),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert!(graph.targets.contains_key("//:app_a_g"));
    assert!(graph.targets.contains_key("//:app_b_g"));
}

#[test]
fn ordinary_scopes_forward_target_name_like_any_value() {
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "data = {\n  target_name = \"generated\"\n}\nforward_variables_from(data, \"*\")\ngroup(target_name) {\n}\n".into(),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert!(graph.targets.contains_key("//:generated"));
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "a = {\n  target_name = \"first\"\n}\nb = {\n  target_name = \"second\"\n}\nforward_variables_from(a, \"*\")\nforward_variables_from(b, \"*\")\ngroup(target_name) {\n}\n".into(),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert!(graph.targets.contains_key("//:second"));
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "a = {\n  _hidden = 1\n  shown = 2\n}\nforward_variables_from(a, \"*\")\nassert(!defined(_hidden) && shown == 2)\ngroup(\"app\") {\n}\n".into(),
    );
    evaluate(linux(), &mut host).unwrap();
}

#[test]
fn invoker_falls_back_to_the_scope_the_template_was_called_from() {
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        r#"
template("inner") {
  forward_variables_from(invoker, [ "all_deps", "extra" ])
  assert(invoker.all_deps == [ "x" ] && defined(invoker.all_deps))
  assert(!defined(invoker.nowhere))
  assert(invoker.target_gen_dir == target_gen_dir)
  alias = invoker
  invoker.added = 1
  alias.other = 2
  assert(invoker.all_deps == [ "x" ] && alias.all_deps == [ "x" ])
  group(target_name) {
    deps = []
    foreach(d, all_deps) {
      deps += [ ":$d" ]
    }
  }
}
template("outer") {
  all_deps = [ "x" ]
  foreach(n, [ "a" ]) {
    inner("${target_name}_$n") {
      extra = 1
    }
  }
  group(target_name) {
    deps = [ ":${target_name}_a" ]
    forward_variables_from(invoker, "*")
  }
}
group("x") {
}
outer("app") {
}
"#
        .into(),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert_eq!(graph.targets["//:app_a"].deps, ["//:x"]);
}

#[test]
fn len_counts_list_items_and_string_bytes() {
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "assert(len([ 1, 2, 3 ]) == 3 && len([]) == 0)\nassert(len(\"abc\") == 3 && len(\"\") == 0)\ngroup(\"app\") {\n}\n".into(),
    );
    evaluate(linux(), &mut host).unwrap();
}

/// As in GN, a target that only another toolchain defines and nothing
/// reaches is not built, so a dependency that toolchain lacks is no error,
/// and the files of its dependencies are not loaded.
#[test]
fn unreached_targets_in_other_toolchains_are_not_built() {
    let mut host = tree();
    let base = format!(
        "{BASE_BUILD}\nif (current_os == \"other\") {{\n  group(\"unreached\") {{\n    deps = [ \":missing\", \"//nowhere\" ]\n  }}\n}}\n"
    );
    host.0.insert(PathBuf::from("/src/base/BUILD.gn"), base);
    let graph = evaluate(linux(), &mut host).unwrap();
    assert!(
        graph
            .targets
            .contains_key("//base:base(//build/toolchain:other)")
    );
    assert!(
        !graph
            .targets
            .contains_key("//base:unreached(//build/toolchain:other)")
    );
    // A reached target's missing dependency is still an error.
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        format!("{ROOT_BUILD}\ngroup(\"broken\") {{\n  deps = [ \"//base:missing\" ]\n}}\n"),
    );
    let e = evaluate(linux(), &mut host).unwrap_err();
    assert!(e.message.contains("//base:missing"), "{e}");
}

/// `bundle_data` outputs keep the bundle placeholders, which only a
/// `create_bundle` fills, and fill the source ones.
#[test]
fn bundle_data_outputs_keep_bundle_placeholders() {
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        format!(
            "{ROOT_BUILD}\nbundle_data(\"data\") {{\n  sources = [ \"d/x.json\" ]\n  outputs = [ \"{{{{bundle_resources_dir}}}}/{{{{source_root_relative_dir}}}}/{{{{source_file_part}}}}\" ]\n}}\n"
        ),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert_eq!(
        graph.targets["//:data"].outputs,
        ["{{bundle_resources_dir}}/d/x.json"]
    );
}

/// As in GN, a system-absolute path inside the tree (what
/// `rebase_path(x, "")` gives) names the tree's own file; one outside it
/// stays absolute.
#[test]
fn system_absolute_paths_inside_the_tree_are_its_files() {
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        format!(
            "{ROOT_BUILD}\nsource_set(\"abs\") {{\n  sources = rebase_path([ \"a.cc\" ], \"\", \"sub\")\n  sources += [ \"/srcother/b.cc\" ]\n}}\ncopy(\"c\") {{\n  sources = rebase_path([ \"d.txt\" ], \"\")\n  outputs = [ \"$target_gen_dir/{{{{source_root_relative_dir}}}}/{{{{source_file_part}}}}\" ]\n}}\n"
        ),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert_eq!(
        graph.targets["//:abs"].sources,
        ["sub/a.cc", "/srcother/b.cc"]
    );
    assert_eq!(graph.targets["//:c"].outputs, ["out/Default/gen/d.txt"]);
}

/// A `generated_file` carries the text GN would write for it: its contents
/// put out as `output_conversion` says, or the metadata its `data_keys`
/// collect, walked as `walk_keys` say and rebased.
#[test]
fn generated_files_carry_what_they_write() {
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        format!(
            r#"{ROOT_BUILD}
generated_file("meta") {{
  outputs = [ "$target_gen_dir/meta.build_metadata" ]
  contents = {{
    sources = rebase_path([ "a/x.mojom", "a/y.mojom" ], target_gen_dir)
    deps = []
  }}
  output_conversion = "json"
}}
generated_file("escaped") {{
  outputs = [ "$root_gen_dir/escaped.json" ]
  contents = [ "price: \$b", "a\"<b>", 3 ]
  output_conversion = "json"
}}
generated_file("number") {{
  outputs = [ "$root_gen_dir/number.txt" ]
  contents = 6
  output_conversion = "string"
}}
generated_file("quoted") {{
  outputs = [ "$root_gen_dir/quoted.txt" ]
  contents = "a\"b"
  output_conversion = "value"
}}
generated_file("lines") {{
  outputs = [ "$root_gen_dir/lines.txt" ]
  contents = [ "a", 1, true ]
}}
generated_file("text") {{
  outputs = [ "$root_gen_dir/text.txt" ]
  contents = "a\$b"
  output_conversion = "string"
}}
generated_file("value") {{
  outputs = [ "$root_gen_dir/value.txt" ]
  contents = [ "q\"", 2 ]
  output_conversion = "value"
}}
group("leaf") {{
  metadata = {{
    files = [ "leaf.txt" ]
  }}
}}
group("other") {{
  metadata = {{
    files = [ "other.txt" ]
  }}
}}
group("mid") {{
  metadata = {{
    files = [ "mid.txt" ]
    walk = [ ":leaf" ]
  }}
  deps = [ ":leaf", ":other" ]
}}
generated_file("collect") {{
  outputs = [ "$root_gen_dir/files.txt" ]
  data_keys = [ "files" ]
  walk_keys = [ "walk" ]
  rebase = root_build_dir
  deps = [ ":mid" ]
}}
"#
        ),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    let contents = |label: &str| graph.targets[label].contents.clone().unwrap();
    assert_eq!(
        contents("//:meta"),
        "{\n  \"deps\": [\n\n  ],\n  \"sources\": [\n    \"../../../a/x.mojom\",\n    \"../../../a/y.mojom\"\n  ]\n}"
    );
    assert_eq!(
        graph.targets["//:meta"].outputs,
        ["out/Default/gen/meta.build_metadata"]
    );
    assert_eq!(contents("//:lines"), "a\n1\ntrue\n");
    // As GN's ConvertValueToOutput writes them: "string" puts a string out
    // as it is and quotes anything else; "value" quotes a string without
    // escaping it; JSON strings are escaped as JSON, not as GN.
    assert_eq!(contents("//:text"), "a$b");
    assert_eq!(contents("//:number"), "\"6\"");
    assert_eq!(contents("//:quoted"), "\"a\"b\"");
    assert_eq!(
        contents("//:escaped"),
        "[\n  \"price: $b\",\n  \"a\\\"\\u003Cb>\",\n  3\n]"
    );
    assert_eq!(contents("//:value"), "[\"q\\\"\", 2]");
    assert_eq!(contents("//:collect"), "../../leaf.txt\n../../mid.txt\n");
    assert_eq!(graph.targets["//:leaf"].contents, None);
}

#[test]
fn an_action_takes_its_configs_rust_flags() {
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        r#"config("opt") {
  rustflags = [ "-Copt-level=3" ]
  configs = [ ":cfg" ]
}
config("cfg") {
  rustflags = [ "--cfg", "feature=\"std\"" ]
}
action("flags") {
  script = "write.py"
  outputs = [ "$target_gen_dir/rustflags.txt" ]
  args = [ "--", "{{rustflags}}" ]
  rustflags = [ "-Dwarnings" ]
  configs = [ ":opt" ]
}
"#
        .into(),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    // Its own flags, then each config's, a config's own before those it
    // brings in, as GN orders them.
    assert_eq!(
        graph.targets["//:flags"].rustflags,
        ["-Dwarnings", "-Copt-level=3", "--cfg", "feature=\"std\""]
    );
}

#[test]
fn a_rust_target_names_its_crate_root_crate_name_and_output() {
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        r#"executable("serde_build_script") {
  crate_root = "crate/build.rs"
  crate_name = "build_script_build"
  sources = [ "crate/build.rs", "crate/build/helper.rs" ]
  output_name = "serde_bs"
}
executable("plain") {
  sources = [ "main.cc" ]
}
"#
        .into(),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    let script = &graph.targets["//:serde_build_script"];
    assert_eq!(script.crate_root.as_deref(), Some("crate/build.rs"));
    assert_eq!(script.output_name.as_deref(), Some("serde_bs"));
    assert_eq!(script.crate_name.as_deref(), Some("build_script_build"));
    assert_eq!(graph.targets["//:plain"].crate_root, None);
    assert_eq!(graph.targets["//:plain"].crate_name, None);
}

/// The platforms a build declares are the operating systems and processors
/// its files compare the target's or current toolchain's with, in branches
/// taken or not; a test for an unset value, a string to expand and a
/// comparison of other variables name none.
#[test]
fn the_platforms_a_build_declares_are_read_from_its_comparisons() {
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/base/base.gni"),
        format!(
            "{BASE_GNI}\nif (target_os == \"android\" || \"win\" == current_os) {{\n  \
             if (target_cpu == \"arm64\") {{ x = 1 }}\n}} else if (current_cpu != \"x86\") {{\n  \
             y = target_cpu == \"$host_cpu\"\n  z = host_os == \"mac\"\n}}\n\
             if (((current_cpu)) == \"riscv64\" || (\"mipsel\") != (target_cpu)) {{ w = 1 }}\n"
        ),
    );
    // A comparison only the build arguments make names a platform too.
    host.0.insert(
        PathBuf::from("/src/out/Default/args.gn"),
        "is_debug = false\nif (false && target_os == \"fuchsia\") {\n  is_debug = true\n}\n".into(),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    let os: Vec<&str> = graph.platforms.os.iter().map(String::as_str).collect();
    let cpu: Vec<&str> = graph.platforms.cpu.iter().map(String::as_str).collect();
    assert_eq!(os, ["android", "fuchsia", "linux", "win"]);
    // The host's processor is the build's, as BUILDCONFIG.gn leaves
    // target_cpu unset.
    assert_eq!(cpu, ["arm64", "mipsel", "riscv64", "x64", "x86"]);
}

/// The platform an evaluation is for is one of the build's platforms, so a
/// build that compares only the operating system, only the processor, or
/// neither still names a platform on each axis: the one it was configured
/// for, as its arguments set it, or the host's where they leave it unset.
#[test]
fn the_configured_platform_is_one_of_the_builds_platforms() {
    let names = |graph: &uast_build::BuildGraph| {
        (
            graph.platforms.os.iter().cloned().collect::<Vec<_>>(),
            graph.platforms.cpu.iter().cloned().collect::<Vec<_>>(),
        )
    };
    // The fixture compares only the operating system.
    let graph = evaluate(linux(), &mut tree()).unwrap();
    assert_eq!(names(&graph), (vec!["linux".into()], vec!["x64".into()]));
    assert_eq!(
        graph
            .configured
            .as_ref()
            .map(ToString::to_string)
            .as_deref(),
        Some("linux/x64")
    );
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/out/Default/args.gn"),
        "target_os = \"android\"\ntarget_cpu = \"arm\"\n".into(),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert_eq!(
        names(&graph),
        (vec!["android".into(), "linux".into()], vec!["arm".into()])
    );
    // Which of them this evaluation is for.
    assert_eq!(
        graph.configured,
        Some(uast_build::Platform {
            os: "android".into(),
            cpu: "arm".into()
        })
    );
    // Only the processor compared.
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/build/BUILDCONFIG.gn"),
        BUILDCONFIG.replace("current_os == \"linux\"", "current_cpu == \"arm64\""),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert_eq!(
        names(&graph),
        (vec!["linux".into()], vec!["arm64".into(), "x64".into()])
    );
    // Nothing compared.
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/build/BUILDCONFIG.gn"),
        BUILDCONFIG.replace("current_os == \"linux\"", "true"),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert_eq!(names(&graph), (vec!["linux".into()], vec!["x64".into()]));
}

/// An evaluation that stops partway still gives the platforms the files it
/// read before stopping name, and the one it was for.
#[test]
fn an_evaluation_that_stops_gives_the_platforms_it_read() {
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/base/BUILD.gn"),
        "if (target_os == \"ios\" || target_cpu == \"arm64\") { x = 1 }\nassert(false, \"stop\")\n"
            .into(),
    );
    let names = |host: &mut Memory| {
        let evaluation = crate::evaluate_with_platforms(linux(), host);
        let platforms = evaluation.platforms().clone();
        assert!(evaluation.into_graph().is_err());
        (
            platforms.os.into_iter().collect::<Vec<_>>(),
            platforms.cpu.into_iter().collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        names(&mut host),
        (
            vec!["ios".into(), "linux".into()],
            vec!["arm64".into(), "x64".into()]
        )
    );
    // Stopped in BUILDCONFIG.gn: the platform is as the arguments set it,
    // and the file, read whole before it ran, names Linux.
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/build/BUILDCONFIG.gn"),
        format!("assert(false, \"stop\")\n{BUILDCONFIG}"),
    );
    host.0.insert(
        PathBuf::from("/src/out/Default/args.gn"),
        "target_os = \"android\"\ntarget_cpu = \"arm\"\n".into(),
    );
    assert_eq!(
        names(&mut host),
        (vec!["android".into(), "linux".into()], vec!["arm".into()])
    );
    // Stopped in the arguments, after they set the platform.
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/out/Default/args.gn"),
        "target_os = \"android\"\nassert(false, \"stop\")\n".into(),
    );
    assert_eq!(
        names(&mut host),
        (vec!["android".into()], vec!["x64".into()])
    );
    // Stopped in BUILDCONFIG.gn after it set the platform.
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/build/BUILDCONFIG.gn"),
        "target_os = \"fuchsia\"\ntarget_cpu = \"arm64\"\nassert(false, \"stop\")\n".into(),
    );
    assert_eq!(
        names(&mut host),
        (vec!["fuchsia".into()], vec!["arm64".into()])
    );
    // Stopped in the arguments, after a comparison there.
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/out/Default/args.gn"),
        "if (target_os == \"win\") { x = 1 }\nassert(false, \"stop\")\n".into(),
    );
    assert_eq!(
        names(&mut host),
        (vec!["linux".into(), "win".into()], vec!["x64".into()])
    );
}

/// Evaluated for a platform other than the machine's, what the build asks
/// about the machine and is not told stays unknown: a failed toolchain
/// probe, an SDK file or sysroot that is not there, the machine's own
/// checkout settings. Asserts on them are noted, not held to; the targets'
/// sources are as the build names them, and flags made from unknowns are
/// left out. On the machine's own platform the same build stops.
#[test]
fn another_platform_goes_on_without_what_the_machine_cannot_say() {
    let build = r#"
import("//build/config/gclient_args.gni")
assert(checkout_android, "Missing native Android toolchain support.")
sysroot = "//build/linux/arm64-sysroot"
assert(path_exists(sysroot), "Missing sysroot ($sysroot).")
sdk = exec_script("//build/probe_sdk.py", [ "--arch", "arm64" ], "scope")
manifest = read_file("//third_party/sdk/manifest.json", "json")
sdk_flag = "-isysroot${sdk.path}"
assert(sdk.version != "" || !checkout_android)
source_set("lib") {
  sources = [ "lib.cc" ]
  cflags = [ "-O2", sdk_flag, "--sysroot=" + rebase_path(sysroot, root_build_dir) ]
  if (sdk.version >= 15) {
    sources += [ "new_sdk.cc" ]
  }
  if (path_exists("//third_party/optional")) {
    sources += [ "optional.cc" ]
  } else {
    sources += [ "fallback.cc" ]
  }
  foreach(part, manifest.parts) {
    sources += [ part ]
  }
  if (checkout_android) {
    sources += [ "android_only.cc" ]
  }
}
"#;
    let files = |host: &mut Memory| {
        host.0
            .insert(PathBuf::from("/src/BUILD.gn"), build.to_string());
        host.0.insert(
            PathBuf::from("/src/build/config/gclient_args.gni"),
            "checkout_android = false\ncros_boards = \"\"\n".to_string(),
        );
    };
    let mut host = default_only();
    files(&mut host);
    let mut settings = linux();
    settings.elsewhere = true;
    settings.machine_files = vec!["//build/config/gclient_args.gni".into()];
    let graph = evaluate(settings, &mut host).unwrap();
    let lib = &graph.targets["//:lib"];
    assert_eq!(lib.sources, ["lib.cc", "fallback.cc"]);
    assert!(lib.cflags.contains(&"-O2".to_string()));
    assert!(
        lib.cflags.iter().any(|f| f.starts_with("--sysroot=")),
        "a flag made from known values is kept: {:?}",
        lib.cflags
    );
    assert!(!lib.cflags.iter().any(|f| f.starts_with("-isysroot")));
    let unknown = graph.unknown.join("\n");
    for expected in [
        "assert not held to, on checkout_android",
        "Missing native Android toolchain support.",
        "Missing sysroot (//build/linux/arm64-sysroot).",
        "exec_script(//build/probe_sdk.py): Traceback",
        "read_file(//third_party/sdk/manifest.json)",
        "foreach() over read_file",
        "cflags left without exec_script",
    ] {
        assert!(
            unknown.contains(expected),
            "{expected:?} not in:\n{unknown}"
        );
    }

    // On the machine's own platform, the machine's answers are the build's.
    let mut host = default_only();
    files(&mut host);
    let error = evaluate(linux(), &mut host).unwrap_err();
    assert!(
        error
            .message
            .contains("Missing native Android toolchain support."),
        "{error}"
    );
}

/// What is made from an unknown keeps what is known beside it: `+` and
/// `-` on lists as `+=` and `-=` do, a list answer spliced in as items,
/// scope members and written files unknown in turn; and `&&`/`||` stop as
/// the machine's answer would, so the right side is not read when the
/// left does not hold.
#[test]
fn unknowns_keep_what_is_known_beside_them() {
    let build = r#"
import("//build/config/gclient_args.gni")
if (checkout_android && android_sdk != "") {
  unreachable = true
}
if (checkout_android || !checkout_android) {
  either = true
}
missing = read_file("//third_party/sdk/list.txt", "trim string")
srcs = [ "base.cc" ] + [ missing ] - [ missing ]
flags = [ "-O2" ]
flags += string_split("-a ${checkout_android}")
count = 3
count -= len(missing)
headers = expand_directory(missing)
write_file("$root_gen_dir/w.txt", [ "${checkout_android}" ])
back = read_file("$root_gen_dir/w.txt", "list lines")
assert(back == [ "true" ], "read back")
foreach(f, string_split("${checkout_android}")) {
  assert(f == "true", "each item")
}
source_set("lib") {
  sources = srcs
  cflags = flags
}
taken = [ "${checkout_android}.cc", "a.cc" ] - [ "false.cc" ]
kept = [ missing, "b.cc" ] - [ "c.cc" ]
source_set("lib2") {
  sources = taken + kept
}
foreach(n, string_split("sdk_${checkout_android}")) {
  source_set(n) {
  }
}
generated_file("nested") {
  outputs = [ "$root_gen_dir/nested.txt" ]
  contents = [ string_split("${checkout_android}") ]
}
generated_file("meta") {
  outputs = [ "$root_gen_dir/meta.json" ]
  contents = {
    sdk_path = missing
    name = "x"
  }
  output_conversion = "json"
}
"#;
    let mut host = default_only();
    host.0
        .insert(PathBuf::from("/src/BUILD.gn"), build.to_string());
    host.0.insert(
        PathBuf::from("/src/build/config/gclient_args.gni"),
        "checkout_android = false\n".to_string(),
    );
    let mut settings = linux();
    settings.elsewhere = true;
    settings.machine_files = vec!["//build/config/gclient_args.gni".into()];
    let graph = evaluate(settings, &mut host).unwrap();
    let lib = &graph.targets["//:lib"];
    assert_eq!(lib.sources, ["base.cc"]);
    assert_eq!(lib.cflags, ["-O2", "-a", "false"]);
    assert_eq!(graph.targets["//:lib2"].sources, ["a.cc", "b.cc"]);
    assert!(graph.targets.contains_key("//:sdk_false"));
    assert_eq!(
        graph.targets["//:nested"].contents.as_deref(),
        Some("[\"false\"]\n")
    );
    assert_eq!(
        graph.targets["//:meta"].contents.as_deref(),
        Some("{\n  \"name\": \"x\"\n}")
    );
    let unknown = graph.unknown.join("\n");
    for expected in [
        "write_file(//out/Default/gen/w.txt) written as this machine has checkout_android",
        "assert not held to, on checkout_android, which //build/config/gclient_args.gni sets for this machine's checkout: read back",
        "assert not held to, on checkout_android, which //build/config/gclient_args.gni sets for this machine's checkout: each item",
        "nothing taken away for read_file(//third_party/sdk/list.txt)",
        "\"c.cc\" not found to take away, beside read_file(//third_party/sdk/list.txt)",
        "taken as this machine has it, \"sdk_false\", for checkout_android",
    ] {
        assert!(
            unknown.contains(expected),
            "{expected:?} not in:\n{unknown}"
        );
    }
}

/// GN takes `\` as a path separator on every system, as Chromium's build
/// files rely on (crostini_installer names its Mojo files with Windows
/// separators): a source so written is the same file, and what is made
/// from its parts has only `/`.
#[test]
fn backslashes_in_paths_separate_as_slashes_do() {
    let mut host = tree();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        format!(
            r#"{ROOT_BUILD}
copy("mojo") {{
  sources = [ "${{root_gen_dir}}\chrome\browser\x.mojom-webui.ts" ]
  outputs = [ "$target_gen_dir/preprocessed/{{{{source_file_part}}}}" ]
}}
assert(get_path_info("a\b\c.ts", "file") == "c.ts")
assert(get_path_info("a\b\c.ts", "dir") == "a\b")
assert(get_path_info("\x.cc", "dir") == "/")
assert(rebase_path("assets\\", ".") == "assets/")
assert(rebase_path("assets\\x", ".") == "assets/x")
action("tsc") {{
  script = "tsc.py"
  inputs = rebase_path(get_target_outputs(":mojo"), target_gen_dir)
  outputs = [ "$target_gen_dir/tsc/" + rebase_path("$root_gen_dir\chrome\y.js", root_gen_dir) ]
}}
"#
        ),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    assert_eq!(
        graph.targets["//:mojo"].sources,
        ["out/Default/gen/chrome/browser/x.mojom-webui.ts"]
    );
    assert_eq!(
        graph.targets["//:mojo"].outputs,
        ["out/Default/gen/preprocessed/x.mojom-webui.ts"]
    );
    assert_eq!(
        graph.targets["//:tsc"].outputs,
        ["out/Default/gen/tsc/chrome/y.js"]
    );
}

/// For another platform, a directory outside the tree is that platform's,
/// not this machine's (Chromium's //build/modules lists
/// `${sysroot}/usr/include`, which is `/usr/include` with no sysroot), and
/// is not read; and a condition on what the machine could not say agrees
/// with the condition on its negation, as Chromium's mac_sdk.gni needs of
/// `use_system_xcode`.
#[test]
fn another_platforms_system_directories_are_not_read() {
    let build = r#"
_result = exec_script("//build/probe_sdk.py", [ "mac" ], "value")
use_system_xcode = _result != 1
if (!use_system_xcode) {
  _hermetic_xcode_path = "//build/xcode"
}
if (use_system_xcode) {
  developer = "system"
} else {
  developer = _hermetic_xcode_path + "/Contents/Developer"
}
headers = expand_directory("/usr/include", true)
sdk_headers = expand_directory("//third_party/sdk/include", true)
own = expand_directory(rebase_path("//assets", ""))
source_set("lib") {
  sources = [ "lib.cc" ] + headers + sdk_headers + own
  defines = [ "DEVELOPER=$developer" ]
}
"#;
    let mut host = default_only();
    host.0
        .insert(PathBuf::from("/src/BUILD.gn"), build.to_string());
    host.0.insert(
        PathBuf::from("/usr/include/stdio.h"),
        "int printf(const char *, ...);\n".to_string(),
    );
    host.0
        .insert(PathBuf::from("/src/assets/icon.png"), String::new());
    let mut settings = linux();
    settings.elsewhere = true;
    let graph = evaluate(settings, &mut host.clone()).unwrap();
    let lib = &graph.targets["//:lib"];
    // The tree's own directory is listed, written as a system path or
    // not; the system's and the SDK's missing one are not.
    assert_eq!(
        lib.sources,
        ["lib.cc", "assets/data.txt", "assets/icon.png"]
    );
    assert_eq!(lib.defines, ["DEVELOPER=//build/xcode/Contents/Developer"]);
    let unknown = graph.unknown.join("\n");
    for expected in [
        "expand_directory(/usr/include/), outside the tree",
        "expand_directory: cannot list /src/third_party/sdk/include/",
    ] {
        assert!(
            unknown.contains(expected),
            "{expected:?} not in:\n{unknown}"
        );
    }

    // On the machine's own platform a directory missing here stops it.
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "headers = expand_directory(\"//third_party/sdk/include\", true)\n".to_string(),
    );
    let error = evaluate(linux(), &mut host).unwrap_err();
    assert!(
        error
            .message
            .contains("cannot list /src/third_party/sdk/include/"),
        "{error}"
    );
}

/// `defined(scope[key])`, as Chromium's //build/config/ios/BUILD.gn asks
/// whether a CPU has a mapping.
#[test]
fn defined_takes_a_scope_indexed_by_a_key() {
    let build = r#"
mapping = {
  arm64 = "aarch64"
}
cpu = "arm64"
other = "x86"
list = [ 1 ]
assert(defined(mapping[cpu]))
assert(!defined(mapping[other]))
assert(defined(list[0]) && !defined(list[1]))
group("g") {
}
"#;
    let mut host = default_only();
    host.0
        .insert(PathBuf::from("/src/BUILD.gn"), build.to_string());
    evaluate(linux(), &mut host).unwrap();

    // For another platform, a scope or key the machine has an answer for
    // goes the way the machine's answer does, and one it has none for goes
    // the way a "no" would, with a note.
    let build = r#"
import("//build/config/gclient_args.gni")
probed = exec_script("//build/probe_sdk.py", [ "ios" ], "scope")
source_set("lib") {
  sources = [ "lib.cc" ]
  if (defined(mapping[cpu])) {
    sources += [ "mapped.cc" ]
  }
  if (defined(mapping[other_cpu])) {
    sources += [ "other.cc" ]
  }
  if (defined(probed[cpu])) {
    sources += [ "probed.cc" ]
  }
}
"#;
    let mut host = default_only();
    host.0
        .insert(PathBuf::from("/src/BUILD.gn"), build.to_string());
    host.0.insert(
        PathBuf::from("/src/build/config/gclient_args.gni"),
        "mapping = {\n  arm64 = \"aarch64\"\n}\ncpu = \"arm64\"\nother_cpu = \"x86\"\n".to_string(),
    );
    let mut settings = linux();
    settings.elsewhere = true;
    settings.machine_files = vec!["//build/config/gclient_args.gni".into()];
    let graph = evaluate(settings, &mut host).unwrap();
    assert_eq!(graph.targets["//:lib"].sources, ["lib.cc", "mapped.cc"]);
    let unknown = graph.unknown.join("\n");
    assert!(
        unknown.contains("a condition on it: exec_script(//build/probe_sdk.py)"),
        "{unknown}"
    );
}

/// For another platform, a directory the checkout lacks (an SDK, a library
/// only that platform builds: Chromium's libunwindstack for Android) is
/// gone on without, as are its dependents' dependencies on it, and an
/// assert whose message names what the machine could not say (the Xcode
/// version, from `sdk_info.py`) is noted, not held to. For the machine's
/// own platform either one stops the evaluation (Erica's run, 2026-11-14).
#[test]
fn another_platforms_missing_directories_and_sdk_asserts_are_gone_on_without() {
    let build = r#"
info = exec_script("//build/sdk_info.py", [], "scope")
version = info.xcode_version_int
foreach(v, [ 2600 ]) {
  if (version >= v) {
    bucket = v
  }
}
assert(defined(bucket), "version ${version} is below the minimum")
executable("app") {
  sources = [ "main.cc" ]
  deps = [
    ":lib",
    "//third_party/unwind:unwind",
  ]
  configs = [ ":local" ]
}
config("local") {
  defines = [ "LOCAL" ]
  configs = [ "//third_party/unwind:headers" ]
}
source_set("lib") {
  sources = [ "lib.cc" ]
  deps = [ ":mid" ]
}
group("mid") {
  deps = [ "//third_party/unwind:leaf" ]
  metadata = {
    walk = [ "//third_party/unwind:leaf" ]
    names = [ "mid" ]
  }
}
generated_file("names") {
  outputs = [ "$root_gen_dir/names.txt" ]
  data_keys = [ "names" ]
  walk_keys = [ "walk" ]
  deps = [ ":mid" ]
}
"#;
    let mut host = default_only();
    host.0
        .insert(PathBuf::from("/src/BUILD.gn"), build.to_string());
    let mut settings = linux();
    settings.elsewhere = true;
    let graph = evaluate(settings, &mut host).unwrap();
    assert_eq!(graph.targets["//:app"].deps, ["//:lib"]);
    assert!(
        graph.targets["//:app"]
            .defines
            .contains(&"LOCAL".to_string())
    );
    assert!(graph.targets["//:mid"].deps.is_empty());
    assert_eq!(graph.targets["//:names"].contents.as_deref(), Some("mid\n"));
    let unknown = graph.unknown.join("\n");
    for expected in [
        "needs //third_party/unwind/BUILD.gn, which is not there: going on without what it defines",
        "a condition on it: exec_script(//build/sdk_info.py)",
    ] {
        assert!(
            unknown.contains(expected),
            "{expected:?} not in:\n{unknown}"
        );
    }

    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        build
            .replace(
                "info = exec_script(\"//build/sdk_info.py\", [], \"scope\")\n",
                "",
            )
            .replace("info.xcode_version_int", "2500"),
    );
    let error = evaluate(linux(), &mut host).unwrap_err().to_string();
    assert!(
        error.contains("version 2500 is below the minimum"),
        "{error}"
    );
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        build
            .replace(
                "info = exec_script(\"//build/sdk_info.py\", [], \"scope\")\n",
                "",
            )
            .replace("info.xcode_version_int", "3000"),
    );
    let error = evaluate(linux(), &mut host).unwrap_err().to_string();
    assert!(
        error.contains("needs //third_party/unwind/BUILD.gn, which is not there"),
        "{error}"
    );
}

/// For another platform, a variable set only on a branch the unknown
/// condition did not take is unknown, not undefined (Apple's modules.gni
/// reads the Xcode `bucket` it sets); a directory whose `BUILD.gn` imports
/// a file the checkout does not have (the Fuchsia SDK's templates), or
/// asserts it is not for the platform (SwiftShader's on s390x), is left
/// out as a missing one is. For the machine's own platform each still
/// stops the build.
#[test]
fn another_platforms_unset_variables_absent_imports_and_asserts_are_gone_on_without() {
    let build = r#"
info = exec_script("//build/sdk_info.py", [], "scope")
foreach(v, [ 2600 ]) {
  if (info.xcode_version_int >= v) {
    bucket = v
  } else if (info.xcode_version_int < 0) {
    never = true
  }
}
if (info.xcode_version_int > 0) {
  foreach(src, [ "a.cc" ]) {
    src = "b.cc"
    seen = src
  }
}
# The loop's own variable is not left set (Devin on #260).
assert(!defined(src), "src leaked")
assert(defined(seen), "seen not unknown")
assert(defined(bucket), "below the minimum")
platform = "mac_xcode${bucket}"
executable("app") {
  sources = [ "main.cc" ]
  deps = [
    ":lib",
    "//third_party/sdk_user:user",
    "//third_party/marl:marl",
  ]
}
source_set("lib") {
  sources = [ "lib.cc" ]
}
"#;
    // Each defines a target, which asks for another directory, before it
    // stops: neither the target nor what it asked for stays (Devin on
    // #260).
    let sdk_user = r#"
source_set("before") {
  deps = [ "//third_party/asked:asked" ]
}
import("//third_party/fuchsia-sdk/sdk/build/component.gni")
fuchsia_component("user") {
}
"#;
    let marl = r#"
source_set("helper") {
  sources = [ "helper.cc" ]
  deps = [ "//third_party/asked:asked" ]
}
assert(false, "Unhandled value for current-cpu=s390x")
source_set("marl") {
  sources = [ "marl.cc" ]
}
"#;
    let hosted = |build: &str| {
        let mut host = default_only();
        host.0
            .insert(PathBuf::from("/src/BUILD.gn"), build.to_string());
        host.0.insert(
            PathBuf::from("/src/third_party/sdk_user/BUILD.gn"),
            sdk_user.to_string(),
        );
        host.0.insert(
            PathBuf::from("/src/third_party/marl/BUILD.gn"),
            marl.to_string(),
        );
        host
    };
    let mut host = hosted(build);
    let mut settings = linux();
    settings.elsewhere = true;
    let graph = evaluate(settings, &mut host).unwrap();
    assert_eq!(graph.targets["//:app"].deps, ["//:lib"]);
    let mut names: Vec<&String> = graph.targets.keys().collect();
    names.sort();
    assert_eq!(names, ["//:app", "//:lib"]);
    let unknown = graph.unknown.join("\n");
    assert!(!unknown.contains("third_party/asked"), "{unknown}");
    for expected in [
        "bucket, set only where a condition holds: exec_script(//build/sdk_info.py)",
        "needs //third_party/sdk_user/BUILD.gn, which imports //third_party/fuchsia-sdk/sdk/build/component.gni, which is not there: going on without what it defines",
        "needs //third_party/marl/BUILD.gn, which stops at //third_party/marl/BUILD.gn:6:1: assert: Unhandled value for current-cpu=s390x",
    ] {
        assert!(
            unknown.contains(expected),
            "{expected:?} not in:\n{unknown}"
        );
    }

    let known = build
        .replace(
            "info = exec_script(\"//build/sdk_info.py\", [], \"scope\")\n",
            "",
        )
        .replace("info.xcode_version_int", "3000");
    let error = evaluate(linux(), &mut hosted(&known))
        .unwrap_err()
        .to_string();
    assert!(error.contains("component.gni"), "{error}");
    let without_sdk_user = known.replace("    \"//third_party/sdk_user:user\",\n", "");
    let error = evaluate(linux(), &mut hosted(&without_sdk_user))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("assert: Unhandled value for current-cpu=s390x"),
        "{error}"
    );
}

/// For another platform, a name its build files never define for it reads
/// as unknown, with a note, and the target is kept (Chromium's
/// chrome_bundle_tmpl.gni reads `chrome_32_version_code` on Android
/// riscv64); on this machine it is still an error.
#[test]
fn another_platforms_undefined_name_is_unknown() {
    let hosted = || {
        let mut host = default_only();
        host.0.insert(
            PathBuf::from("/src/BUILD.gn"),
            "executable(\"app\") {\n  deps = [ \"//chrome:bundle\" ]\n}\n".to_string(),
        );
        host.0.insert(
            PathBuf::from("/src/chrome/BUILD.gn"),
            "group(\"bundle\") {\n  offset = chrome_32_version_code\n  \
             name = \"v$chrome_32_version_code\"\n}\n"
                .to_string(),
        );
        host
    };
    let mut settings = linux();
    settings.elsewhere = true;
    let graph = evaluate(settings.clone(), &mut hosted()).unwrap();
    assert_eq!(graph.targets["//:app"].deps, ["//chrome:bundle"]);
    assert!(graph.targets.contains_key("//chrome:bundle"));
    let unknown = graph.unknown.join("\n");
    for at in ["2:12", "3:10"] {
        let expected = format!(
            "//chrome/BUILD.gn:{at}: chrome_32_version_code is not defined for this platform: going on without it"
        );
        assert!(
            unknown.contains(&expected),
            "{expected:?} not in:\n{unknown}"
        );
    }
    let error = evaluate(linux(), &mut hosted()).unwrap_err().to_string();
    assert!(
        error.contains("chrome_32_version_code is not defined"),
        "{error}"
    );

    // Changing an undefined name leaves its directory out instead (Devin
    // on #266), and is still an error in the root of the build.
    let mut host = hosted();
    host.0.insert(
        PathBuf::from("/src/chrome/BUILD.gn"),
        "group(\"bundle\") {\n  never_set += [ 1 ]\n}\n".to_string(),
    );
    let graph = evaluate(settings.clone(), &mut host).unwrap();
    assert!(graph.targets["//:app"].deps.is_empty());
    assert!(!graph.targets.contains_key("//chrome:bundle"));
    let unknown = graph.unknown.join("\n");
    assert!(
        unknown.contains(
            "which stops at //chrome/BUILD.gn:2:3: never_set is not defined, so += cannot change it"
        ),
        "{unknown}"
    );
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "never_set += [ 1 ]\n".to_string(),
    );
    let error = evaluate(settings, &mut host).unwrap_err().to_string();
    assert!(error.contains("never_set is not defined"), "{error}");
}

/// The root of the build is never left out for another platform: without
/// it the platform would have nothing, so an assert there (or in a file it
/// imports) fails the platform as on this machine.
#[test]
fn another_platforms_root_is_not_left_out() {
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "executable(\"app\") {\n  import(\"//android.gni\")\n}\n".to_string(),
    );
    host.0.insert(
        PathBuf::from("/src/android.gni"),
        "assert(false, \"no Android SDK\")\n".to_string(),
    );
    let mut settings = linux();
    settings.elsewhere = true;
    let error = evaluate(settings.clone(), &mut host)
        .unwrap_err()
        .to_string();
    assert!(error.contains("assert: no Android SDK"), "{error}");
    // Nor when a config BUILDCONFIG.gn defines asked for the root's
    // directory before the root itself was queued (Devin on #263).
    host.0.insert(
        PathBuf::from("/src/build/BUILDCONFIG.gn"),
        "set_default_toolchain(\"//build/toolchain:host\")\n\
         config(\"common\") {\n  configs = [ \"//:root_config\" ]\n}\n"
            .to_string(),
    );
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "config(\"root_config\") {\n}\n\
         executable(\"app\") {\n  import(\"//android.gni\")\n}\n"
            .to_string(),
    );
    let error = evaluate(settings, &mut host).unwrap_err().to_string();
    assert!(error.contains("assert: no Android SDK"), "{error}");
}

/// Chromium's BUILDCONFIG.gn redefines `executable` as a template that
/// calls `target("executable", ...)` and adds the default deps every
/// program links (libc++ among them).
#[test]
fn a_template_named_for_a_target_type_adds_its_deps() {
    let mut host = default_only();
    host.0.insert(
        PathBuf::from("/src/build/BUILDCONFIG.gn"),
        r#"
foreach(_target_type, [ "executable", "shared_library" ]) {
  template(_target_type) {
    _target_name = target_name
    target(_target_type, _target_name) {
      forward_variables_from(invoker, "*", [ "no_default_deps" ])
      if (!defined(deps)) {
        deps = []
      }
      if (!defined(invoker.no_default_deps) || !invoker.no_default_deps) {
        deps += [ "//build:${_target_type}_deps" ]
      }
    }
  }
}
set_default_toolchain("//build/toolchain:host")
"#
        .into(),
    );
    host.0.insert(
        PathBuf::from("/src/build/BUILD.gn"),
        "group(\"executable_deps\") {\n}\n".into(),
    );
    host.0.insert(
        PathBuf::from("/src/BUILD.gn"),
        "executable(\"app\") {\n  sources = [ \"main.cc\" ]\n  deps = [ \":manifest\" ]\n}\ngroup(\"manifest\") {\n}\ntarget(\"executable\", \"tool\") {\n  sources = [ \"tool.cc\" ]\n}\n".into(),
    );
    let graph = evaluate(linux(), &mut host).unwrap();
    // target() with the type as a string reaches the template too.
    let tool = &graph.targets["//:tool"];
    assert_eq!(tool.kind, TargetKind::Executable);
    assert!(
        tool.deps.iter().any(|d| d == "//build:executable_deps"),
        "{:?}",
        tool.deps
    );
    let app = &graph.targets["//:app"];
    assert_eq!(app.kind, TargetKind::Executable);
    assert!(
        app.deps.iter().any(|d| d == "//build:executable_deps"),
        "{:?}",
        app.deps
    );
}

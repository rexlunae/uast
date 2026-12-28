//! Regression tests for the `git diff --check` step in
//! `scripts/pre-push-check.sh`.
//!
//! The step runs under `run_step`, which invokes the check function as an `if`
//! condition. Bash disables `set -e` there, so an unchecked first command can
//! fail while a later one succeeds and the whole step reports PASS. These tests
//! drive the real script in scratch git repositories with stub `cargo`.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

/// Whether the repository's pre-push gate sources ship beside this crate.
///
/// The published `uast-grammar` package includes `tests/**` but not `scripts/`
/// or `.githooks/`, so these tests only have a script and hook to drive in a
/// repository checkout. When they are absent, each test skips instead of
/// panicking.
fn gate_sources_available() -> bool {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    root.join("scripts/pre-push-check.sh").is_file() && root.join(".githooks/pre-push").is_file()
}

/// Skip the calling test with a note when run from an unpacked published crate.
macro_rules! skip_without_gate_sources {
    ($name:literal) => {
        if !gate_sources_available() {
            eprintln!(
                "skipping {}: scripts/pre-push-check.sh or .githooks/pre-push is not in this package",
                $name
            );
            return;
        }
    };
}

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

struct ScratchRepo {
    root: PathBuf,
    bin: PathBuf,
    tmp: PathBuf,
}

impl ScratchRepo {
    fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let root = base.join(format!("pre-push-check-{name}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("scripts")).expect("create scripts dir");
        let bin = root.join("bin");
        let tmp = root.join("tmp");
        fs::create_dir_all(&bin).expect("create bin dir");
        fs::create_dir_all(&tmp).expect("create tmp dir");

        let repo = Self { root, bin, tmp };
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/pre-push-check.sh");
        let script_contents = fs::read_to_string(script).expect("read pre-push script");
        repo.write_executable(
            &repo.root.join("scripts/pre-push-check.sh"),
            &script_contents,
        );
        repo.write_executable(&repo.bin.join("cargo"), "#!/usr/bin/env bash\nexit 0\n");
        for tool in ["cargo-audit", "gitleaks"] {
            repo.write_executable(&repo.bin.join(tool), "#!/usr/bin/env bash\nexit 0\n");
        }
        fs::write(repo.root.join("notes.txt"), "clean line\n").expect("write notes");

        repo.git(&["init", "-q"]);
        repo.git(&["config", "user.email", "test@example.com"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["checkout", "-q", "-b", "main"]);
        repo.git(&["add", "."]);
        repo.git(&["commit", "-q", "-m", "base"]);
        repo.git(&["checkout", "-q", "-b", "feature"]);
        repo
    }

    fn write_executable(&self, path: &Path, contents: &str) {
        fs::write(path, contents).expect("write executable");
        let mut perms = fs::metadata(path).expect("stat executable").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).expect("chmod executable");
    }

    fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("TMPDIR", &self.tmp)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {:?} failed:\n{}{}",
            args,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn run_gate_with_args(&self, args: &[&str]) -> Output {
        let path = format!("{}:/usr/bin:/bin", self.bin.display());
        Command::new(self.root.join("scripts/pre-push-check.sh"))
            .args(args)
            .current_dir(&self.root)
            .env("PATH", path)
            .env("TMPDIR", &self.tmp)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("PRE_PUSH_FAST")
            .output()
            .expect("run pre-push script")
    }

    fn run_gate(&self) -> Output {
        self.run_gate_with_args(&[])
    }

    fn run_fast_gate(&self) -> Output {
        self.run_gate_with_args(&["--fast"])
    }

    fn run_hook(&self, envs: &[(&str, &str)]) -> Output {
        let hook = self.root.join(".githooks/pre-push");
        fs::create_dir_all(hook.parent().expect("hook parent")).expect("create hooks dir");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(".githooks/pre-push");
        let contents = fs::read_to_string(source).expect("read pre-push hook");
        self.write_executable(&hook, &contents);
        let path = format!("{}:/usr/bin:/bin", self.bin.display());
        let mut command = Command::new(&hook);
        command
            .current_dir(&self.root)
            .env("PATH", path)
            .env("TMPDIR", &self.tmp)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("PRE_PUSH_FAST")
            .env_remove("PRE_PUSH_FULL")
            .env_remove("SPEC_FOLLOW_PRE_PUSH_HOOK")
            .stdin(Stdio::null());
        for (key, value) in envs {
            command.env(key, value);
        }
        command.output().expect("run pre-push hook")
    }

    fn write_trailing_whitespace(&self) {
        fs::write(self.root.join("notes.txt"), "bad line \n").expect("write notes");
    }
}

impl Drop for ScratchRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
fn report(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn assert_diff_step_fails(output: &Output) {
    let text = report(output);
    assert!(
        !output.status.success(),
        "pre-push gate should exit non-zero:\n{text}"
    );
    assert!(
        text.contains("FAIL  git diff --check"),
        "diff step should report FAIL:\n{text}"
    );
    assert!(
        !text.contains("PASS  git diff --check"),
        "diff step must not report PASS:\n{text}"
    );
    assert!(
        text.contains("Pre-push check: FAILED"),
        "summary should report failure:\n{text}"
    );
}

#[test]
fn unstaged_whitespace_fails_even_when_index_is_clean() {
    skip_without_gate_sources!("unstaged_whitespace_fails_even_when_index_is_clean");
    let repo = ScratchRepo::new("unstaged");
    repo.write_trailing_whitespace();
    // The working tree diff fails while the staged diff succeeds: the old
    // sequential `set -e`-disabled check let the second command mask the first.
    let staged = repo.git(&["diff", "--cached", "--check"]);
    assert!(staged.is_empty());
    assert_diff_step_fails(&repo.run_gate());
}

#[test]
fn staged_whitespace_fails() {
    skip_without_gate_sources!("staged_whitespace_fails");
    let repo = ScratchRepo::new("staged");
    repo.write_trailing_whitespace();
    repo.git(&["add", "notes.txt"]);
    assert_diff_step_fails(&repo.run_gate());
}

#[test]
fn committed_whitespace_fails_on_a_clean_tree() {
    skip_without_gate_sources!("committed_whitespace_fails_on_a_clean_tree");
    let repo = ScratchRepo::new("committed");
    repo.write_trailing_whitespace();
    repo.git(&["add", "notes.txt"]);
    repo.git(&["commit", "-q", "-m", "trailing whitespace"]);
    assert!(repo.git(&["status", "--porcelain"]).is_empty());
    assert_diff_step_fails(&repo.run_gate());
}

#[test]
fn clean_repository_passes_the_diff_step() {
    skip_without_gate_sources!("clean_repository_passes_the_diff_step");
    let repo = ScratchRepo::new("clean");
    let output = repo.run_gate();
    let text = report(&output);
    assert!(
        output.status.success(),
        "pre-push gate should pass:\n{text}"
    );
    assert!(
        text.contains("PASS  git diff --check"),
        "diff step should report PASS:\n{text}"
    );
    assert!(
        text.contains("Pre-push check: PASSED"),
        "summary should report success:\n{text}"
    );
}

#[test]
fn committed_whitespace_fails_when_tracking_a_published_upstream_branch() {
    skip_without_gate_sources!(
        "committed_whitespace_fails_when_tracking_a_published_upstream_branch"
    );
    let repo = ScratchRepo::new("upstream");
    let remote = repo.tmp.join("origin.git");
    let remote_str = remote.to_str().expect("remote path is utf8");
    repo.git(&["init", "-q", "--bare", remote_str]);
    repo.git(&["remote", "add", "origin", remote_str]);
    repo.git(&["push", "-q", "origin", "main"]);

    repo.write_trailing_whitespace();
    repo.git(&["add", "notes.txt"]);
    repo.git(&["commit", "-q", "-m", "trailing whitespace"]);
    repo.git(&["push", "-q", "-u", "origin", "feature"]);
    repo.git(&["fetch", "-q", "origin"]);

    assert_eq!(
        repo.git(&["rev-parse", "--abbrev-ref", "@{upstream}"])
            .trim(),
        "origin/feature"
    );
    // The published upstream sits at HEAD, so diffing against it sees nothing;
    // the gate must still compare against origin/main and catch the commit.
    assert!(
        repo.git(&["diff", "--check", "origin/feature", "HEAD"])
            .trim()
            .is_empty()
    );
    assert_diff_step_fails(&repo.run_gate());
}

#[test]
fn fast_mode_skips_cargo_audit_and_other_late_steps() {
    skip_without_gate_sources!("fast_mode_skips_cargo_audit_and_other_late_steps");
    let repo = ScratchRepo::new("fast-only");
    for tool in ["cargo-audit", "gitleaks"] {
        repo.write_executable(&repo.bin.join(tool), "#!/usr/bin/env bash\nexit 1\n");
    }
    // Trailing whitespace would fail the diff step in full mode; fast mode
    // must not run it either.
    repo.write_trailing_whitespace();
    let output = repo.run_fast_gate();
    let text = report(&output);
    assert!(
        output.status.success(),
        "fast gate should pass despite failing late steps:\n{text}"
    );
    assert!(
        text.contains("PASS  cargo fmt --all -- --check"),
        "fast gate should run fmt:\n{text}"
    );
    assert!(
        text.contains("PASS  cargo clippy --workspace --all-targets -- -D warnings"),
        "fast gate should run clippy:\n{text}"
    );
    for skipped in [
        "cargo test --workspace",
        "cargo audit",
        "gitleaks secret scan",
        "accessibility scan",
        "git diff --check",
    ] {
        assert!(
            text.contains(&format!("SKIP  {skipped}")),
            "fast gate should skip {skipped}:\n{text}"
        );
        assert!(
            !text.contains(&format!("FAIL  {skipped}")),
            "fast gate must not fail {skipped}:\n{text}"
        );
    }
    assert!(
        !text.contains("FAIL "),
        "fast gate should have no failures:\n{text}"
    );
    assert!(
        text.contains("Pre-push check: PASSED"),
        "fast summary should report success:\n{text}"
    );
}

#[test]
fn full_hook_does_not_inherit_fast_mode() {
    skip_without_gate_sources!("full_hook_does_not_inherit_fast_mode");
    let repo = ScratchRepo::new("full-hook");
    let output = repo.run_hook(&[("PRE_PUSH_FAST", "1"), ("PRE_PUSH_FULL", "1")]);
    let text = report(&output);
    assert!(output.status.success(), "full hook should pass:\n{text}");
    assert!(
        text.contains("PASS  cargo test --workspace"),
        "full hook must run the workspace tests:\n{text}"
    );
    assert!(
        !text.contains("SKIP  cargo test --workspace"),
        "full hook must not skip the workspace tests:\n{text}"
    );
    assert!(
        text.contains("PASS  git diff --check"),
        "full hook must run the diff check:\n{text}"
    );
}

#[test]
fn missing_merge_base_fails_the_diff_step() {
    skip_without_gate_sources!("missing_merge_base_fails_the_diff_step");
    let repo = ScratchRepo::new("orphan");
    repo.git(&["checkout", "-q", "--orphan", "unrelated"]);
    repo.git(&["commit", "-q", "-m", "unrelated root"]);
    let output = repo.run_gate();
    let text = report(&output);
    assert_diff_step_fails(&output);
    assert!(
        text.contains("no merge base between main and HEAD"),
        "diff step should explain the missing merge base:\n{text}"
    );
}

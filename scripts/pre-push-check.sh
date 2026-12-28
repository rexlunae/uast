#!/usr/bin/env bash
# Local pre-push quality gate for the uast workspace.
#
# Runs, in order:
#   1. cargo fmt --all -- --check
#   2. cargo clippy --workspace --all-targets -- -D warnings
#   3. cargo test --workspace
#   4. cargo audit                       (when cargo-audit is on PATH, else SKIP)
#   5. gitleaks secret scan              (when gitleaks is on PATH, else SKIP)
#   6. accessibility scan                (SKIP: no web/UI surface in this repo)
#   7. git diff --check                  (whitespace errors in working, staged,
#                                          and committed changes since the base)
#
# With --fast (or PRE_PUSH_FAST=1), only steps 1 and 2 run; steps 3-7 are
# reported as SKIP.
#
# Usage:
#   scripts/pre-push-check.sh [--fast]
#
# Exits non-zero if any step fails. Missing external tools are reported as
# non-fatal SKIPs: the script never installs tools. Steps that do run may use
# the network (cargo audit refreshes the RustSec database by default, and a
# cold cargo build can fetch crates).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

FAST="${PRE_PUSH_FAST:-0}"

usage() {
    cat <<'EOF'
Usage: scripts/pre-push-check.sh [--fast]

  --fast   run fmt + clippy only (skip tests, audit, gitleaks, accessibility, diff)
  -h, --help

Set PRE_PUSH_FAST=1 for the same effect as --fast.
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --fast) FAST=1 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done

# rustfmt writes temporary files through TMPDIR. If the default temp filesystem
# cannot accept writes (for example, a full tmpfs), fall back to a scratch
# directory under the gitignored target directory.
ensure_writable_tmpdir() {
    local probe tmpdir fallback
    tmpdir="${TMPDIR:-/tmp}"
    probe="$(mktemp 2>/dev/null || true)"
    if [ -n "$probe" ]; then
        if (printf 'x' > "$probe") 2>/dev/null; then
            rm -f "$probe"
            return 0
        fi
        rm -f "$probe"
    fi
    fallback="$ROOT/target/.tmp"
    mkdir -p "$fallback"
    export TMPDIR="$fallback"
    echo "note: default temp directory ($tmpdir) is not writable; using $TMPDIR"
}
ensure_writable_tmpdir

START_SECONDS="$SECONDS"

declare -a RESULT_NAMES=()
declare -a RESULT_STATUSES=()
declare -a RESULT_DETAILS=()
FAILURES=0

record() {
    local name="$1" status="$2" detail="${3:-}"
    RESULT_NAMES+=("$name")
    RESULT_STATUSES+=("$status")
    RESULT_DETAILS+=("$detail")
    if [ "$status" = "FAIL" ]; then
        FAILURES=$((FAILURES + 1))
    fi
}

run_step() {
    local name="$1"
    shift
    echo "==> $name"
    local status=0
    if "$@"; then
        record "$name" "PASS"
    else
        status=$?
        record "$name" "FAIL" "exit $status"
    fi
}

skip_step() {
    local name="$1" reason="$2"
    echo "==> $name"
    echo "    SKIP: $reason"
    record "$name" "SKIP" "$reason"
}

run_step "cargo fmt --all -- --check" cargo fmt --all -- --check
run_step "cargo clippy --workspace --all-targets -- -D warnings" \
    cargo clippy --workspace --all-targets -- -D warnings

if [ "$FAST" = "1" ]; then
    skip_step "cargo test --workspace" "--fast / PRE_PUSH_FAST=1"
    skip_step "cargo audit" "--fast / PRE_PUSH_FAST=1"
    skip_step "gitleaks secret scan" "--fast / PRE_PUSH_FAST=1"
    skip_step "accessibility scan" "--fast / PRE_PUSH_FAST=1"
    skip_step "git diff --check" "--fast / PRE_PUSH_FAST=1"
else
    run_step "cargo test --workspace" cargo test --workspace

    if command -v cargo-audit >/dev/null 2>&1; then
        run_step "cargo audit" cargo audit
    else
        skip_step "cargo audit" "cargo-audit not installed (non-fatal)"
    fi

    if command -v gitleaks >/dev/null 2>&1; then
        run_step "gitleaks secret scan" \
            gitleaks detect --source "$ROOT" --no-banner --redact
    else
        skip_step "gitleaks secret scan" "gitleaks not installed (non-fatal)"
    fi

    # This repository has no web/UI surface: no tracked HTML/JS/TS/JSX/TSX/Vue/
    # Svelte assets and no package.json. Do not run a scanner against nothing; if a
    # UI surface is ever added, this step fails until a scanner is wired in.
    UI_ASSETS="$(git ls-files | grep -Ei '(^|/)(package\.json|[^/]+\.(html?|jsx?|tsx?|vue|svelte))$' || true)"
    if [ -z "$UI_ASSETS" ]; then
        skip_step "accessibility scan" "no web/UI surface in repository (no HTML/JS/TS/JSX/TSX assets or package.json)"
    else
        echo "==> accessibility scan"
        echo "    web/UI assets detected:" >&2
        printf '%s\n' "$UI_ASSETS" | sed 's/^/      /' >&2
        echo "    error: add an accessibility scanner (e.g. @axe-core/playwright, pa11y, eslint-plugin-jsx-a11y) to scripts/pre-push-check.sh" >&2
        record "accessibility scan" "FAIL" "UI assets detected but no scanner configured"
    fi

    # Pick a base ref to compare HEAD against so committed whitespace errors are
    # caught even on a clean tree. Prefer the remote default branch (origin/main)
    # over the branch's upstream: a branch tracking its own published feature
    # branch would otherwise hide commits not yet on main. Fall back to local
    # main/master, then the upstream.
    diff_base_ref() {
        local candidate upstream
        for candidate in origin/main origin/master upstream/main upstream/master main master; do
            if git rev-parse --verify --quiet "$candidate" >/dev/null 2>&1; then
                printf '%s\n' "$candidate"
                return 0
            fi
        done
        upstream="$(git rev-parse --abbrev-ref --symbolic-full-name '@{upstream}' 2>/dev/null || true)"
        if [ -n "$upstream" ] && git rev-parse --verify --quiet "$upstream" >/dev/null 2>&1; then
            printf '%s\n' "$upstream"
            return 0
        fi
        return 1
    }

    # Aggregate every diff check's status explicitly. This function runs as an `if`
    # condition under run_step, where bash disables `set -e`.
    check_diff() {
        local status=0 base merge_base
        git diff --check || status=$?
        git diff --cached --check || status=$?
        if base="$(diff_base_ref)"; then
            if merge_base="$(git merge-base "$base" HEAD 2>/dev/null)" && [ -n "$merge_base" ]; then
                git diff --check "$merge_base" HEAD || status=$?
            else
                echo "error: no merge base between $base and HEAD; cannot check committed diff" >&2
                status=1
            fi
        elif git rev-parse --verify --quiet HEAD^ >/dev/null 2>&1; then
            git diff --check HEAD^ HEAD || status=$?
        fi
        return "$status"
    }
    run_step "git diff --check" check_diff
fi

ELAPSED=$((SECONDS - START_SECONDS))
echo
echo "==> Pre-push summary (${ELAPSED}s)"
for i in "${!RESULT_NAMES[@]}"; do
    detail="${RESULT_DETAILS[$i]}"
    if [ -n "$detail" ]; then
        printf '  %-4s  %s (%s)\n' "${RESULT_STATUSES[$i]}" "${RESULT_NAMES[$i]}" "$detail"
    else
        printf '  %-4s  %s\n' "${RESULT_STATUSES[$i]}" "${RESULT_NAMES[$i]}"
    fi
done

if [ "$FAILURES" -ne 0 ]; then
    echo "Pre-push check: FAILED ($FAILURES step(s))"
    exit 1
fi

echo "Pre-push check: PASSED"
exit 0

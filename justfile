set shell := ["bash", "-euo", "pipefail", "-c"]

# Run the full local pre-push gate (fmt, clippy, tests, cargo audit/gitleaks if
# installed, accessibility scan, git diff --check).
check:
    PRE_PUSH_FAST=0 scripts/pre-push-check.sh

# Run fmt and clippy only, skipping workspace tests, audit, gitleaks,
# accessibility, and git diff --check.
check-fast:
    PRE_PUSH_FAST=1 scripts/pre-push-check.sh

# Check formatting across the workspace.
fmt:
    cargo fmt --all -- --check

# Lint every workspace target, denying warnings.
clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Run the workspace test suite.
test:
    cargo test --workspace

#!/usr/bin/env bash
# Run everything that must pass before a commit.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd apps/web && npm run lint && npm run build)

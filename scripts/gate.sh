#!/usr/bin/env bash
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# why: a pre-commit hook exports GIT_DIR, GIT_INDEX_FILE and friends; a test that spawns git would
# inherit them and write to this repository (it once set core.bare=true). Tests get a clean env.
while IFS= read -r name; do unset "$name"; done < <(env | sed -n 's/^\(GIT_[A-Za-z0-9_]*\)=.*/\1/p')
cargo fmt --check
python3 scripts/check-cargo-rules.py
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked --quiet
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --locked --quiet
node --test src/studio/ui/test/*.test.js
# why: CI runs the UI tests on the runners' Node 22, whose EventTarget differs from newer Node; a
# local newer Node once passed a test that failed in CI.
npx --yes --prefer-offline node@22 --test src/studio/ui/test/*.test.js
cargo run --locked --quiet -- lint . --strict
echo "gate: PASS"

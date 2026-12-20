#!/bin/zsh
set -euo pipefail
cd "${0:A:h}/.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:$PATH"
export ONZY_DATA=$(mktemp -d "${TMPDIR:-/private/tmp}/onzy05-test.XXXXXXXX")
export ONZY_OFFLINE=1
if [[ -e .git ]]; then python3 scripts/check-history.py --git HEAD; fi
for manifest in Cargo.toml media/Cargo.toml; do
    cargo fmt --manifest-path "$manifest" --check
    cargo clippy --locked --manifest-path "$manifest" --all-targets -- -D warnings
done
export LC_ALL=C
for manifest in Cargo.toml media/Cargo.toml; do
    cargo tree --locked --manifest-path "$manifest" --edges normal --prefix none --format '{p}' |
        awk 'NR > 1 {print $1, $2}'
done | sort -u > "$ONZY_DATA/dependencies"
awk -F '\t' 'NR > 2 && !NF {exit} NR > 2 {print $1}' LICENCE-RUST.txt | sort -u > "$ONZY_DATA/notices"
diff -u "$ONZY_DATA/notices" "$ONZY_DATA/dependencies"
cargo test --locked --release "$@"
cargo build --manifest-path media/Cargo.toml --release --locked

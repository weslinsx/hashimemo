#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

rustup component add llvm-tools-preview >/dev/null
SYSROOT=$(rustc --print sysroot)
HOST=$(rustc -vV | sed -n 's/^host: //p')
LLVM="$SYSROOT/lib/rustlib/$HOST/bin/llvm-profdata"
[ -x "$LLVM" ] || { echo "llvm-profdata nao encontrado em $LLVM"; exit 1; }

PROF="$PWD/target/pgo"
rm -rf "$PROF"
mkdir -p "$PROF"

export RUSTFLAGS="-Cprofile-generate=$PROF"
cargo build --release --bins
./target/release/hashimemo list >/dev/null || true
./target/release/hashimemo search hashimemo >/dev/null || true
HASHIMEMO_PGO_SECONDS=6 ./target/release/hashimemo-app || true

"$LLVM" merge -o "$PROF/merged.profdata" "$PROF"

export RUSTFLAGS="-Cprofile-use=$PROF/merged.profdata -Cllvm-args=-pgo-warn-missing-function"
cargo build --release --bins
unset RUSTFLAGS
echo "PGO concluido"

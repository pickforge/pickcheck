#!/usr/bin/env bash
# Runs the coverage-guided parser fuzz target with deterministic defaults
# seeded from tests/fixtures/, instrumenting both Rust and tree-sitter C
# parsers with AddressSanitizer and libFuzzer coverage.
#
#   scripts/fuzz.sh [extra libFuzzer flags...]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TOOLCHAIN="${FUZZ_TOOLCHAIN:-nightly-2026-05-25}"
SEED="${FUZZ_SEED:-1592590420}"
RUNS="${FUZZ_RUNS:-1500}"
MAX_LEN="${FUZZ_MAX_LEN:-8192}"
TIMEOUT="${FUZZ_TIMEOUT:-30}"

CC="${CC:-clang}"
if ! command -v "$CC" >/dev/null 2>&1; then
  echo "error: C compiler '$CC' is required to instrument tree-sitter parsers (install clang or set CC)" >&2
  exit 1
fi
export CC
export CFLAGS="${CFLAGS:+${CFLAGS} }-fsanitize=address,fuzzer-no-link"

seed_dir="$(mktemp -d "${RUNNER_TEMP:-/tmp}/talanton-fuzz-corpus.XXXXXX")"
cleanup() {
  rm -rf "$seed_dir"
}
trap cleanup EXIT

# Selector byte matches LANGUAGES order in fuzz/fuzz_targets/parse_source.rs.
fixtures=(
  "0:tests/fixtures/javascript/fixture.js"
  "1:tests/fixtures/typescript/fixture.ts"
  "2:tests/fixtures/tsx/fixture.tsx"
  "3:tests/fixtures/svelte/fixture.svelte"
  "4:tests/fixtures/dart/fixture.dart"
  "5:tests/fixtures/rust/fixture.rs"
  "6:tests/fixtures/python/fixture.py"
  "7:tests/fixtures/go/fixture.go"
  "8:tests/fixtures/shell/fixture.sh"
  "9:tests/fixtures/kotlin/fixture.kt"
  "10:tests/fixtures/swift/fixture.swift"
  "11:tests/fixtures/java/fixture.java"
  "12:tests/fixtures/csharp/fixture.cs"
  "13:tests/fixtures/c/fixture.c"
  "14:tests/fixtures/cpp/fixture.cpp"
  "15:tests/fixtures/ruby/fixture.rb"
  "16:tests/fixtures/php/fixture.php"
)

for entry in "${fixtures[@]}"; do
  index="${entry%%:*}"
  rel="${entry#*:}"
  src="${ROOT}/${rel}"
  if [ ! -f "$src" ]; then
    echo "error: missing fixture $rel" >&2
    exit 1
  fi
  out="${seed_dir}/$(printf '%02d-%s' "$index" "$(basename "$rel")")"
  printf "\\$(printf '%03o' "$index")" > "$out"
  cat "$src" >> "$out"
done

cd "$ROOT"
cargo "+${TOOLCHAIN}" metadata --manifest-path fuzz/Cargo.toml --locked --format-version 1 >/dev/null
cargo "+${TOOLCHAIN}" fuzz run --fuzz-dir fuzz parse_source "$seed_dir" -- \
  "-seed=${SEED}" \
  "-runs=${RUNS}" \
  "-max_len=${MAX_LEN}" \
  "-timeout=${TIMEOUT}" \
  "$@"

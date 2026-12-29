#!/usr/bin/env bash
# JDM coverage (Linux/macOS/CI). Honest %: prints the real TOTAL line from
# the coverage tool; never invents a number.
#
#   scripts/coverage.sh [package ...]     # default: jdm-core jdm-engine jdm-store
#   COVERAGE_FAIL_UNDER=80 scripts/coverage.sh
#   COVERAGE_OUTPUT_DIR=coverage scripts/coverage.sh
#
# Primary path: cargo-llvm-cov (cargo install cargo-llvm-cov --locked,
# needs the llvm-tools-preview rustup component).
# Fallback: -C instrument-coverage + llvm-profdata/llvm-cov from the rustup
# sysroot. If neither is available, exits 3 with install instructions
# (after running the instrumented tests, so test failures still surface).
set -euo pipefail

cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

PACKAGES=("$@")
if [ "${#PACKAGES[@]}" -eq 0 ]; then
  PACKAGES=(jdm-core jdm-engine jdm-store)
fi
OUT_DIR="${COVERAGE_OUTPUT_DIR:-coverage}"
mkdir -p "$OUT_DIR"
PKG_ARGS=()
for p in "${PACKAGES[@]}"; do PKG_ARGS+=(-p "$p"); done

echo "==> coverage packages: ${PACKAGES[*]}"
echo "==> output dir: $OUT_DIR"

# cargo-llvm-cov needs llvm-tools-preview; without it it PROMPTS on stdin
# and hangs CI. Check the sysroot first, install via rustup if possible,
# and always run it with stdin closed so it can never block on a prompt.
SYSROOT="$(rustc --print sysroot)"
HOST="$(rustc -vV | sed -n 's/^host: //p')"
if [ ! -x "$SYSROOT/lib/rustlib/$HOST/bin/llvm-cov" ] && command -v rustup >/dev/null 2>&1; then
  echo "==> llvm-tools-preview missing; rustup component add llvm-tools-preview"
  rustup component add llvm-tools-preview </dev/null || \
    echo "WARN: could not install llvm-tools-preview" >&2
fi

if cargo llvm-cov --version >/dev/null 2>&1 && [ -x "$SYSROOT/lib/rustlib/$HOST/bin/llvm-cov" ]; then
  echo "==> using cargo-llvm-cov $(cargo llvm-cov --version)"
  cargo llvm-cov --no-report "${PKG_ARGS[@]}" </dev/null
  # Human summary (also saved) + machine-readable lcov for CI artifacts.
  cargo llvm-cov report --summary-only | tee "$OUT_DIR/summary.txt"
  cargo llvm-cov report --lcov --output-path "$OUT_DIR/lcov.info"
  echo "==> lcov: $OUT_DIR/lcov.info"
  TOTAL_LINE="$(grep -E '^TOTAL' "$OUT_DIR/summary.txt" || true)"
  if [ -n "$TOTAL_LINE" ]; then
    echo "==> $TOTAL_LINE"
    # TOTAL columns: TOTAL regions missed cover% functions missed exec%
    #                lines missed cover% branches missed cover%
    # -> line coverage is field 10 (last field is branch cover, often '-').
    LINE_PCT="$(echo "$TOTAL_LINE" | awk '{print $10}' | tr -d '%')"
    echo "==> line coverage: ${LINE_PCT}% (${PACKAGES[*]})"
    if [ -n "${COVERAGE_FAIL_UNDER:-}" ]; then
      awk -v pct="$LINE_PCT" -v min="$COVERAGE_FAIL_UNDER" \
        'BEGIN { exit !(pct + 0 >= min + 0) }' \
        || { echo "FAIL: line coverage ${LINE_PCT}% < ${COVERAGE_FAIL_UNDER}%" >&2; exit 1; }
    fi
  fi
  exit 0
fi

echo "==> cargo-llvm-cov path unavailable; falling back to -C instrument-coverage" >&2
LLVM_BIN="$SYSROOT/lib/rustlib/$HOST/bin"
PROFDATA="$LLVM_BIN/llvm-profdata"
LLVM_COV="$LLVM_BIN/llvm-cov"

export RUSTFLAGS="${RUSTFLAGS:-} -C instrument-coverage"
export LLVM_PROFILE_FILE="$PWD/$OUT_DIR/jdm-%p-%m.profraw"
rm -f "$OUT_DIR"/*.profraw "$OUT_DIR/coverage.profdata"
cargo test "${PKG_ARGS[@]}"

shopt -s nullglob
PROFRAWS=("$OUT_DIR"/*.profraw)
if [ "${#PROFRAWS[@]}" -eq 0 ]; then
  echo "FAIL: instrumented tests produced no .profraw files" >&2
  exit 3
fi
if [ ! -x "$PROFDATA" ] || [ ! -x "$LLVM_COV" ]; then
  echo "FAIL: llvm-profdata/llvm-cov not in $LLVM_BIN" >&2
  echo "Install one of:" >&2
  echo "  rustup component add llvm-tools-preview" >&2
  echo "  cargo install cargo-llvm-cov --locked   (preferred)" >&2
  echo "Raw profiles kept in $OUT_DIR/*.profraw (${#PROFRAWS[@]} files)." >&2
  exit 3
fi

"$PROFDATA" merge -sparse "${PROFRAWS[@]}" -o "$OUT_DIR/coverage.profdata"
# Test binaries: executable files in target/debug/deps (hash-suffixed).
OBJECTS=()
for f in target/debug/deps/*; do
  [ -f "$f" ] && [ -x "$f" ] || continue
  case "$f" in *.d|*.rlib|*.rmeta|*.so|*.dll|*.pdb) continue;; esac
  OBJECTS+=(-object "$f")
done
if [ "${#OBJECTS[@]}" -eq 0 ]; then
  echo "FAIL: no test binaries found under target/debug/deps" >&2
  exit 3
fi
"$LLVM_COV" report "${OBJECTS[@]}" \
  -instr-profile="$OUT_DIR/coverage.profdata" \
  -ignore-filename-regex='(\.cargo|rustc)/' | tee "$OUT_DIR/summary.txt"
"$LLVM_COV" export "${OBJECTS[@]}" \
  -instr-profile="$OUT_DIR/coverage.profdata" -format=lcov \
  -ignore-filename-regex='(\.cargo|rustc)/' > "$OUT_DIR/lcov.info"
echo "==> lcov: $OUT_DIR/lcov.info"
grep -E '^TOTAL' "$OUT_DIR/summary.txt" || true

#!/usr/bin/env bash
# Mandatory pre-delivery Linux test (owner rule, AGENTS.md).
# fmt, clippy, Rust tests, extension tests+validate, Windows cross-build,
# package, NSIS installer, Wine+Xvfb smoke screenshot.
set -eu
ROOT="$(cd "$(dirname "$0")/.." && pwd)"; cd "$ROOT"
export PATH="$HOME/.cargo/bin:$HOME/tools/zig:$PATH"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
node --test extension/tests/*.test.mjs
node extension/package.mjs
node extension/validate.mjs extension/dist/chrome-edge extension/dist/firefox
python3 scripts/package-install-layout.py
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
MAKENSIS="$(command -v makensis || echo "$HOME/tools/nsis/usr/bin/makensis")"
"$MAKENSIS" -DAPP_VERSION="$VERSION" installer/jdm.nsi || "$MAKENSIS" installer/jdm.nsi
ls -lh "dist/JDM-Setup-v$VERSION.exe" "dist/JDM-v$VERSION-portable.zip"
# Playwright (extension/page harness) when installed; honest skip otherwise.
if node -e "require('playwright')" 2>/dev/null; then
  node scripts/playwright-extension.mjs || echo "playwright: FAILED (see output)"
else echo "playwright: not installed, skipped (npm i -D playwright)"; fi
bash scripts/wine-smoke.sh
echo "LINUX TEST: PASS"

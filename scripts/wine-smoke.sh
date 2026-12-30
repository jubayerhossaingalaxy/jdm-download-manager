#!/usr/bin/env bash
# JDM Wine+Xvfb smoke test (mandatory before delivery, owner rule).
# Runs the built Windows JDM.exe headless, screenshots it, compares
# with ImageMagick when a reference exists, and reports honestly.
# Usage: scripts/wine-smoke.sh [path-to-JDM.exe] [out-dir]
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
EXE="${1:-$ROOT/dist/install-layout/JDM/JDM.exe}"
OUT="${2:-$ROOT/dist/wine-smoke}"
# Wine requires absolute WINEPREFIX; CI passes relative paths.
case "$EXE" in /*) ;; *) EXE="$PWD/$EXE" ;; esac
case "$OUT" in /*) ;; *) OUT="$PWD/$OUT" ;; esac
mkdir -p "$OUT"
WINE="$(command -v wine64 || command -v wine || true)"
if [ -z "$WINE" ]; then echo "FAIL: wine64/wine not installed (apt install wine64)"; exit 2; fi
if [ ! -f "$EXE" ]; then echo "FAIL: exe not found: $EXE"; exit 2; fi
export WINEPREFIX="${WINEPREFIX:-$OUT/prefix}" WINEDEBUG="${WINEDEBUG:--all}"
export DISPLAY="${DISPLAY:-:99}"
if ! xdotool getdisplaygeometry >/dev/null 2>&1; then
  Xvfb "$DISPLAY" -screen 0 1366x900x24 >"$OUT/xvfb.log" 2>&1 &
  echo $! > "$OUT/xvfb.pid"; sleep 2
fi
echo "wine: $($WINE --version 2>/dev/null) exe: $EXE"
timeout 60 "$WINE" "$EXE" >"$OUT/wine.log" 2>&1 &
WPID=$!
sleep 20
if kill -0 "$WPID" 2>/dev/null; then echo "process: ALIVE after 20s"; ALIVE=1; else echo "process: EXITED early"; ALIVE=0; fi
if command -v xdotool >/dev/null; then
  xdotool search --name "Jubayer Download Manager" getwindowname %@ >"$OUT/windows.txt" 2>&1 || true
  echo "windows: $(cat "$OUT/windows.txt")"
fi
# Screenshot: ImageMagick import, else xwd+convert, else scrot.
if command -v import >/dev/null; then import -window root "$OUT/jdm-wine.png" 2>>"$OUT/wine.log" || true;
elif command -v scrot >/dev/null; then scrot "$OUT/jdm-wine.png" || true; fi
[ -f "$OUT/jdm-wine.png" ] && echo "screenshot: $OUT/jdm-wine.png" || echo "screenshot: FAILED"
REF="$ROOT/tests/visual/reference-main.png"
if [ -f "$REF" ] && [ -f "$OUT/jdm-wine.png" ] && command -v compare >/dev/null; then
  compare -metric RMSE "$REF" "$OUT/jdm-wine.png" "$OUT/diff.png" 2>"$OUT/compare.txt" || true
  echo "imagemagick compare RMSE: $(cat "$OUT/compare.txt")"
else echo "imagemagick compare: skipped (no reference or compare)"; fi
# SSIM + pixel-diff (tests/visual/compare.py): vs reference if present,
# else self-test only and honest "not measured".
python3 "$ROOT/tests/visual/compare.py" --self-test >"$OUT/ssim-selftest.txt" 2>&1   && echo "ssim self-test: PASS" || echo "ssim self-test: FAIL"
if [ -f "$REF" ] && [ -f "$OUT/jdm-wine.png" ]; then
  python3 "$ROOT/tests/visual/compare.py" "$OUT/jdm-wine.png" "$REF"     --json --diff-out "$OUT/diff.png" | tee "$OUT/ssim.json"
else echo "ssim vs reference: not measured (no tests/visual/reference-main.png)"; fi
for f in startup.log crash.log; do
  found="$(find "$WINEPREFIX" -name "$f" 2>/dev/null | head -1)"
  [ -n "$found" ] && { echo "--- $f ($found)"; tail -20 "$found"; }
done
tail -20 "$OUT/wine.log" || true
kill "$WPID" 2>/dev/null; timeout 10 wineserver -k 2>/dev/null || true
[ "$ALIVE" = 1 ] && [ -f "$OUT/jdm-wine.png" ] && { echo "SMOKE: PASS"; exit 0; }
echo "SMOKE: FAIL (see $OUT)"; exit 1

#!/bin/sh
# Smoke test of the built Mac app (docs/macos.md), run by .github/workflows/macos.yml:
#
#   sh scripts/smoke-macos.sh <bundle folder> <folder for screenshots>
#
# Checks what a compiler cannot: the signature, the libraries inside the bundle, and that the app
# starts, stays up and keeps a copied text. The shortcut and the screenshots are for a person to
# look at: a runner may lack the permissions, so they never fail the run.
set -eu

bundle=$1
shots=$2
app="$bundle/macos/Liqlip.app"
data="$HOME/Library/Application Support/com.liqlip.app"
mkdir -p "$shots"

fail() {
  echo "::error::$1"
  cat "$data/logs/liqlip.log" 2>/dev/null || true
  exit 1
}

echo "== bundle"
codesign --verify --deep --strict --verbose=2 "$app" || fail "the signature does not verify"
exe="$app/Contents/MacOS/liqlip"
lipo -archs "$exe"
otool -L "$exe" | grep rpath
for lib in $(otool -L "$exe" | awk '/@rpath/ { print $1 }'); do
  [ -f "$app/Contents/Frameworks/${lib#@rpath/}" ] || fail "${lib} is not in the bundle"
done
[ -f "$app/Contents/Resources/stt/silero_vad.onnx" ] || fail "silero_vad.onnx is not in the bundle"
/usr/libexec/PlistBuddy -c Print "$app/Contents/Info.plist"
ls -l "$bundle/dmg"

echo "== start"
if [ -d "$data" ]; then fail "$data exists: this script is for a clean machine"; fi
open -n "$app"
sleep 12
pid=$(pgrep -f "$exe" | head -1) || fail "the app is not running"
screencapture -x "$shots/1-start.png" || true

echo "== a copy gets into the history"
printf 'liqlip smoke %s' "$pid" | pbcopy
sleep 3
found=$(sqlite3 "$data/liqlip.db" "SELECT count(*) FROM clips WHERE text = 'liqlip smoke $pid'") || fail "no database"
[ "$found" = 1 ] || fail "the copied text is not in the history ($found)"

echo "== Option + V"
osascript -e 'tell application "System Events" to key code 9 using option down' || true
sleep 3
screencapture -x "$shots/2-shelf.png" || true
osascript -e 'tell application "System Events" to key code 53' || true
sleep 1

kill -0 "$pid" 2>/dev/null || fail "the app crashed"
if grep -i panic "$data/logs/liqlip.log"; then fail "a panic in the log"; fi
cat "$data/logs/liqlip.log"
kill "$pid"

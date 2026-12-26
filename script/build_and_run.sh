#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root="$(pwd -P)"
mode="${1:-run}"
case "$mode" in
  run|--verify|--build|--logs|--telemetry|--debug) ;;
  *) echo "Usage: $0 [--build|--verify|--debug|--logs|--telemetry]" >&2; exit 2 ;;
esac
system=$(uname -s)
case "$system" in
  Darwin) export MACOSX_DEPLOYMENT_TARGET=14.0 ;;
  Linux) ;;
  *) echo "Build on macOS or Linux." >&2; exit 1 ;;
esac

# Stop only a previous development copy launched from this checkout.
if [[ "$mode" != "--build" ]]; then
  if [[ "$system" == Darwin ]]; then
    for pid in $(pgrep -x Keyloom || true); do
      if [[ "$(ps -p "$pid" -o comm=)" == "$root/dist/Keyloom.app/Contents/MacOS/Keyloom" ]]; then
        kill -TERM "$pid"
      fi
    done
  else
    for pid in $(pgrep -x keyloom || true); do
      if [[ "$(readlink "/proc/$pid/exe" || true)" == "$root/target/release/keyloom" ]]; then
        kill -TERM "$pid"
      fi
    done
  fi
fi
if [[ "$mode" == "--verify" ]]; then cargo test --locked; fi
cargo build --release --locked --target-dir "$root/target"
binary="$root/target/release/keyloom"
if [[ "$system" == Linux ]]; then
  case "$mode" in
    --build) echo "$binary" ;;
    --verify)
      "$binary" &
      pid=$!
      sleep 2
      kill -0 "$pid"
      echo "Keyloom is running (PID $pid)." ;;
    --debug) exec gdb --args "$binary" ;;
    *) exec "$binary" ;;
  esac
  exit 0
fi

mkdir -p dist
stage=$(mktemp -d "$root/dist/keyloom.XXXXXX")
bundle="$stage/Keyloom.app"
contents="$bundle/Contents"
icons="$stage/Keyloom.iconset"
mkdir -p "$contents/MacOS" "$contents/Resources" "$icons"
install -m 755 "$binary" "$contents/MacOS/Keyloom"
cp macos/Info.plist "$contents/"
plutil -lint "$contents/Info.plist"
for size in 16 32 128 256 512; do
  base="$icons/icon_${size}x${size}"
  sips -z "$size" "$size" Assets/AppIcon.png --out "$base.png" >/dev/null
  sips -z "$((size*2))" "$((size*2))" Assets/AppIcon.png --out "$base@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$contents/Resources/Keyloom.icns"
cp LICENSE Assets/OpenSans-*.txt "$contents/Resources/"
sdk=$(xcrun --sdk macosx --show-sdk-version)
if [[ "${sdk%%.*}" -ge 26 ]]; then
  helper="$contents/MacOS/KeyloomSuggestions"
  xcrun swiftc -O -parse-as-library macos/KeyloomSuggestions.swift -o "$helper"
  codesign --force --sign - "$helper"
else
  echo "Built-in suggestions only. Xcode 26 or newer adds Apple Intelligence."
fi
codesign --force --sign - "$bundle"
codesign --verify --deep --strict "$bundle"
app="$root/dist/Keyloom.app"
if [[ -e "$app" ]]; then mv "$app" "$stage/previous.app"; fi
mv "$bundle" "$app"
# Remove generated staging files only.
if [[ "$stage" == "$root"/dist/keyloom.?????? ]]; then rm -rf -- "$stage"; fi
case "$mode" in
  --build) echo "$app" ;;
  --debug) exec lldb -- "$app/Contents/MacOS/Keyloom" ;;
  --logs|--telemetry)
    /usr/bin/open -n "$app"
    /usr/bin/log stream --info --style compact --predicate 'process == "Keyloom"' ;;
  --verify)
    /usr/bin/open -n "$app"
    sleep 2
    pgrep -x Keyloom >/dev/null
    echo "Keyloom launched." ;;
  run) /usr/bin/open -n "$app" ;;
esac

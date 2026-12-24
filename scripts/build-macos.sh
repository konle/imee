#!/usr/bin/env bash
# Build a self-contained macOS InputMethodKit bundle for Imee.
#
# Requirements on macOS:
#   - Xcode Command Line Tools (swiftc, codesign, python3)
#   - Rust toolchain for the host architecture (or universal builds via lipo)
#   - scripts/prepare-rime.sh (invoked automatically)
#
# Usage:
#   scripts/build-macos.sh [--release] [--skip-rust] [--sign IDENTITY]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PROFILE="debug"
SKIP_RUST=0
SIGN_IDENTITY="${MAC_APP_SIGN:-}"
CARGO_ARGS=()

while [ "$#" -gt 0 ]; do
  case "$1" in
    --release) PROFILE="release"; CARGO_ARGS+=("--release"); shift ;;
    --skip-rust) SKIP_RUST=1; shift ;;
    --sign) SIGN_IDENTITY="$2"; shift 2 ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
done

if [ "$(uname -s)" != "Darwin" ]; then
  echo "scripts/build-macos.sh must run on macOS." >&2
  exit 1
fi

VERSION="$(sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
if [ -z "$VERSION" ]; then VERSION="0.0.0"; fi

RUNTIME_DIR="$(bash "$ROOT/scripts/prepare-rime.sh" | tail -n 1)"
if [ ! -d "$RUNTIME_DIR" ]; then
  echo "prepare-rime.sh did not produce a runtime directory." >&2
  exit 1
fi

if [ "$SKIP_RUST" -eq 0 ]; then
  echo "Building Rust engine/CLI for macOS ($PROFILE) ..."
  (cd "$ROOT" && cargo build -p imee-core -p imee-engine -p imee-cli -p imee-gui "${CARGO_ARGS[@]}")
  TARGET_DIR="$ROOT/target/$PROFILE"
else
  TARGET_DIR="$ROOT/target/$PROFILE"
fi

STAGE="$ROOT/dist/macos/Imee.app"
rm -rf "$STAGE"
mkdir -p "$STAGE/Contents/MacOS" "$STAGE/Contents/Helpers" \
         "$STAGE/Contents/Frameworks" "$STAGE/Contents/Resources/rime-data"

echo "Compiling InputMethodKit bundle ..."
xcrun swiftc -O \
  -framework Cocoa -framework InputMethodKit \
  -o "$STAGE/Contents/MacOS/imee-inputmethod" \
  "$ROOT/macos/InputMethod/EngineClient.swift" \
  "$ROOT/macos/InputMethod/Panels.swift" \
  "$ROOT/macos/InputMethod/MenuBarController.swift" \
  "$ROOT/macos/InputMethod/ImeeInputController.swift" \
  "$ROOT/macos/InputMethod/main.swift"

cp "$ROOT/macos/InputMethod/Info.plist" "$STAGE/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VERSION" "$STAGE/Contents/Info.plist" >/dev/null 2>&1 || true
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $VERSION" "$STAGE/Contents/Info.plist" >/dev/null 2>&1 || true

for bin in imee-engine imee-cli; do
  if [ -f "$TARGET_DIR/$bin" ]; then
    # Engine helpers live in Contents/Helpers (resolved by the Swift front-end
    # and by imee-core::runtime::engine_daemon_path).
    cp "$TARGET_DIR/$bin" "$STAGE/Contents/Helpers/$bin"
  fi
done
if [ -f "$TARGET_DIR/imee" ]; then
  # Rune settings app: ordinary GUI executable inside Contents/MacOS.
  cp "$TARGET_DIR/imee" "$STAGE/Contents/MacOS/imee"
fi
if [ -f "$TARGET_DIR/imee-ai-host" ]; then
  cp "$TARGET_DIR/imee-ai-host" "$STAGE/Contents/MacOS/imee-ai-host"
fi

# Librime universal dylibs/plugins and shared Rime presets/OpenCC data.
cp -R "$RUNTIME_DIR/lib/." "$STAGE/Contents/Frameworks/"
cp -R "$ROOT/runtime/rime-data/." "$STAGE/Contents/Resources/rime-data/"

# Record provenance for diagnostics and manual verification.
{
  echo "Imee $VERSION"
  echo "Channel: macOS InputMethodKit MVP"
  echo "Runtime: librime pinned in runtime/rime-runtime.json"
} > "$STAGE/Contents/Resources/BUILD-INFO.txt"

# Fix install names for the non-system dylibs. librime and its plugins already
# use @rpath/@loader_path on official builds; re-signing below preserves them.
ENTITLEMENTS="$ROOT/macos/entitlements.plist"
if [ -n "$SIGN_IDENTITY" ]; then
  echo "Signing Imee.app with $SIGN_IDENTITY ..."
  codesign --force --deep --options runtime --timestamp \
    --entitlements "$ENTITLEMENTS" --sign "$SIGN_IDENTITY" "$STAGE"
else
  echo "Ad-hoc signing Imee.app (development only) ..."
  codesign --force --deep --sign - "$STAGE"
fi

# Package a portable zip for manual verification/distribution.
PACKAGE="$ROOT/dist/macos/Imee-${VERSION}-macOS.zip"
rm -f "$PACKAGE" "$PACKAGE.sha256"
ditto -c -k --keepParent "$STAGE" "$PACKAGE"
HASH="$(shasum -a 256 "$PACKAGE" | awk '{print $1}')"
printf '%s  %s\n' "$HASH" "$(basename "$PACKAGE")" > "$PACKAGE.sha256"
echo "Packaged $PACKAGE"
echo "SHA256 $HASH"

echo "Built $STAGE"

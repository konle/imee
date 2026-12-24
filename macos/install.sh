#!/usr/bin/env bash
# Install the built Imee.app into the current user's Input Methods directory.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="${1:-$ROOT/dist/macos/Imee.app}"
DEST_DIR="$HOME/Library/Input Methods"
DEST_APP="$DEST_DIR/Imee.app"

if [ "$(uname -s)" != "Darwin" ]; then
  echo "macos/install.sh must run on macOS." >&2
  exit 1
fi
if [ ! -d "$APP" ]; then
  echo "Imee.app not found at $APP. Run scripts/build-macos.sh first." >&2
  exit 1
fi

mkdir -p "$DEST_DIR"
rm -rf "$DEST_APP"
cp -R "$APP" "$DEST_APP"
# Register the bundle with LaunchServices/InputMethodKit.
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST_APP" || true
open "$DEST_APP" || true

echo "Installed $DEST_APP"
echo "Open System Settings > Keyboard > Input Sources, add Imee, then switch to it from the input menu."
echo "The Imee menu bar item 万 should also appear once the input method process is running."

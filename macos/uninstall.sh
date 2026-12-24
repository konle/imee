#!/usr/bin/env bash
# Remove the user-installed Imee macOS input method bundle.
set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
  echo "macos/uninstall.sh must run on macOS." >&2
  exit 1
fi

DEST_APP="$HOME/Library/Input Methods/Imee.app"
pkill -f "Imee.app/Contents/MacOS/imee" 2>/dev/null || true
rm -rf "$DEST_APP"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST_APP" 2>/dev/null || true
echo "Removed $DEST_APP"
echo "User settings and Wanxiang files under ~/Library/Application Support/Imee were left untouched."

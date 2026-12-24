#!/usr/bin/env bash
# Fetch and verify the pinned official librime runtime for macOS builds.
# The binary is intentionally kept out of Git; see runtime/rime-runtime.json.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MANIFEST="$ROOT/runtime/rime-runtime.json"
VERSION=""
PLATFORM=""
CACHE_DIR=""
DATA_DIR="$ROOT/runtime/rime-data"
ARCHIVE_PATH=""
FORCE=0

usage() {
  cat <<'EOF'
Usage: scripts/prepare-rime.sh [options]
  --manifest PATH      Runtime manifest (default: runtime/rime-runtime.json)
  --version VERSION    Pinned librime version (default: selected_version)
  --platform ID        Runtime platform id (default: macos-universal on macOS)
  --cache-dir PATH     Target runtime directory
  --data-dir PATH      Shared Rime data source (default: runtime/rime-data)
  --archive PATH       Use a local archive instead of downloading
  --force              Replace an existing prepared runtime
EOF
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --manifest) MANIFEST="$2"; shift 2 ;;
    --version) VERSION="$2"; shift 2 ;;
    --platform) PLATFORM="$2"; shift 2 ;;
    --cache-dir) CACHE_DIR="$2"; shift 2 ;;
    --data-dir) DATA_DIR="$2"; shift 2 ;;
    --archive) ARCHIVE_PATH="$2"; shift 2 ;;
    --force) FORCE=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if ! command -v python3 >/dev/null 2>&1; then
  echo "python3 is required to read $MANIFEST (install Xcode Command Line Tools or Python 3)." >&2
  exit 1
fi
if [ ! -f "$MANIFEST" ]; then
  echo "Rime runtime manifest not found: $MANIFEST" >&2
  exit 1
fi
if [ ! -f "$DATA_DIR/default.yaml" ]; then
  echo "Shared Rime data directory is incomplete: $DATA_DIR" >&2
  exit 1
fi
if [ -z "$PLATFORM" ]; then
  case "$(uname -s)" in
    Darwin) PLATFORM="macos-universal" ;;
    *) echo "This preparer currently supports macOS only. Use scripts/prepare-rime.ps1 on Windows." >&2; exit 1 ;;
  esac
fi

FIELDS="$(python3 - "$MANIFEST" "$VERSION" "$PLATFORM" <<'PY'
import json, sys
manifest_path, version, platform = sys.argv[1:4]
with open(manifest_path, encoding="utf-8") as f:
    manifest = json.load(f)
if not version:
    version = str(manifest.get("selected_version", ""))
entry = next((v for v in manifest.get("versions", []) if str(v.get("version")) == version), None)
if entry is None:
    raise SystemExit(f"librime version '{version}' is not pinned in {manifest_path}")
plat = next((p for p in entry.get("platforms", []) if str(p.get("id")) == platform), None)
if plat is None:
    raise SystemExit(f"Platform '{platform}' is not pinned for librime {version}")
fields = [
    str(entry.get("version", "")),
    str(plat.get("asset", "")),
    str(plat.get("url", "")),
    str(plat.get("size", "")),
    str(plat.get("sha256", "")).lower(),
    str(plat.get("archive", "")),
    str(plat.get("library_from", "")),
    str(plat.get("library_to", "")),
]
if any("\t" in x or "\n" in x for x in fields):
    raise SystemExit("manifest fields must not contain tabs or newlines")
print("\t".join(fields))
PY
)"
IFS=$'\t' read -r VERSION ASSET URL EXPECTED_SIZE EXPECTED_SHA ARCHIVE_KIND LIBRARY_FROM LIBRARY_TO <<<"$FIELDS"

if [ -z "$VERSION" ]; then
  echo "Could not resolve pinned librime version/platform from $MANIFEST" >&2
  exit 1
fi
if [ -z "$CACHE_DIR" ]; then
  CACHE_DIR="$ROOT/target/rime-runtime/$VERSION/$PLATFORM"
fi
CACHE_PARENT="$(dirname "$CACHE_DIR")"
mkdir -p "$CACHE_PARENT"
MARKER="$CACHE_DIR/.imee-rime-runtime"
EXPECTED_MARKER="$(printf 'version=%s\nplatform=%s\nasset=%s\nsha256=%s\nlibrary_from=%s\nlibrary_to=%s' \
  "$VERSION" "$PLATFORM" "$ASSET" "$EXPECTED_SHA" "$LIBRARY_FROM" "$LIBRARY_TO")"

if [ "$FORCE" -eq 0 ] && [ -f "$MARKER" ] && [ -e "$CACHE_DIR/$LIBRARY_TO" ] && [ -f "$CACHE_DIR/data/default.yaml" ]; then
  if [ "$(cat "$MARKER")" = "$EXPECTED_MARKER" ]; then
    echo "Using cached librime $VERSION ($PLATFORM): $CACHE_DIR"
    echo "$CACHE_DIR"
    exit 0
  fi
fi

sha256_of() {
  if command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  elif command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    echo "Neither shasum nor sha256sum is available." >&2
    exit 1
  fi
}
verify_archive() {
  local file="$1"
  if [ -n "$EXPECTED_SIZE" ]; then
    local actual_size
    actual_size="$(wc -c <"$file" | tr -d ' ')"
    if [ "$actual_size" != "$EXPECTED_SIZE" ]; then
      echo "Archive size mismatch for $ASSET: expected $EXPECTED_SIZE bytes, got $actual_size." >&2
      exit 1
    fi
  fi
  local actual_sha
  actual_sha="$(sha256_of "$file")"
  if [ "$actual_sha" != "$EXPECTED_SHA" ]; then
    echo "SHA-256 mismatch for $ASSET: expected $EXPECTED_SHA, got $actual_sha." >&2
    exit 1
  fi
}

if [ -n "$ARCHIVE_PATH" ]; then
  ARCHIVE_FILE="$ARCHIVE_PATH"
  if [ ! -f "$ARCHIVE_FILE" ]; then
    echo "Archive not found: $ARCHIVE_FILE" >&2
    exit 1
  fi
else
  DOWNLOADS="$ROOT/target/rime-runtime/downloads"
  mkdir -p "$DOWNLOADS"
  ARCHIVE_FILE="$DOWNLOADS/$ASSET"
  if [ ! -f "$ARCHIVE_FILE" ] || [ "$(sha256_of "$ARCHIVE_FILE")" != "$EXPECTED_SHA" ]; then
    echo "Downloading $ASSET ..."
    PARTIAL="$ARCHIVE_FILE.partial"
    rm -f "$PARTIAL"
    curl -fL --retry 3 --connect-timeout 30 -o "$PARTIAL" "$URL"
    mv -f "$PARTIAL" "$ARCHIVE_FILE"
  else
    echo "Using cached archive: $ARCHIVE_FILE"
  fi
fi
verify_archive "$ARCHIVE_FILE"
echo "Verified $ASSET ($EXPECTED_SHA)"

EXTRACT_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/imee-rime-extract.XXXXXX")"
STAGE="$CACHE_PARENT/.rime-stage-$$"
cleanup() {
  rm -rf "$EXTRACT_ROOT" "$STAGE"
}
trap cleanup EXIT

case "$ARCHIVE_KIND" in
  tar.bz2)
    tar -xjf "$ARCHIVE_FILE" -C "$EXTRACT_ROOT"
    ;;
  *)
    echo "Unsupported archive kind '$ARCHIVE_KIND' for $ASSET." >&2
    exit 1
    ;;
esac

mkdir -p "$STAGE"
SOURCE_LIBRARY="$EXTRACT_ROOT/$LIBRARY_FROM"
if [ ! -e "$SOURCE_LIBRARY" ]; then
  echo "Expected librime payload '$LIBRARY_FROM' is missing from $ASSET." >&2
  exit 1
fi
if [ -d "$SOURCE_LIBRARY" ]; then
  mkdir -p "$STAGE/$LIBRARY_TO"
  cp -R "$SOURCE_LIBRARY/." "$STAGE/$LIBRARY_TO/"
else
  mkdir -p "$(dirname "$STAGE/$LIBRARY_TO")"
  cp "$SOURCE_LIBRARY" "$STAGE/$LIBRARY_TO"
fi
if [ -f "$EXTRACT_ROOT/version-info.txt" ]; then
  cp "$EXTRACT_ROOT/version-info.txt" "$STAGE/version-info.txt"
fi
mkdir -p "$STAGE/data"
cp -R "$DATA_DIR/." "$STAGE/data/"
printf '%s\n' "$EXPECTED_MARKER" >"$STAGE/.imee-rime-runtime"

rm -rf "$CACHE_DIR"
mv "$STAGE" "$CACHE_DIR"
trap - EXIT
rm -rf "$EXTRACT_ROOT"
echo "Prepared librime $VERSION ($PLATFORM): $CACHE_DIR"
echo "$CACHE_DIR"

# Rime runtime inputs

This directory replaces the previously tracked Windows `rime.dll` binary.
It contains:

- `rime-runtime.json` — pinned official librime release metadata, asset URLs,
  SHA-256 digests and platform layouts.
- `rime-data/` — shared Rime presets, OpenCC configuration/data and OpenCC
  dictionaries used by deployments and packaged installs.
- `WEASEL-LICENSE.txt` — license notice for the copied runtime data set.

The librime binary itself (`rime.dll` on Windows, `librime*.dylib` and
`rime-plugins/*.dylib` on macOS) is **not stored in Git**. Builds fetch the
pinned official release archive into `target/rime-runtime/<version>/<platform>/`
and verify its SHA-256 before use.

## Preparing the runtime

On Windows:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\prepare-rime.ps1
```

On macOS:

```bash
bash scripts/prepare-rime.sh
```

Both scripts print the prepared runtime directory. They are idempotent and
keep downloaded archives/cache under `target/` (ignored by Git). Pass `--force`
(PowerShell: `-Force`) to re-download or `--version` / `--platform` to inspect
another pinned entry.

`scripts/build-release.ps1` invokes `prepare-rime.ps1` automatically when no
explicit `-RimeRuntimeDir` or `IMEE_RIME_RUNTIME_DIR` override is provided.
An explicit runtime directory is still accepted for advanced/local-override
builds; it must contain `rime.dll` (Windows) and the shared `data/` directory
(or `runtime/rime-data` is used as the data source).

## Updating librime

1. Edit `runtime/rime-runtime.json` with a new pinned version entry and its
   official GitHub Release asset URL, size and SHA-256.
2. Change `selected_version`.
3. Run the real Wanxiang deployment/probe regression against the new runtime
   on Windows and macOS before publishing.
4. Update `THIRD_PARTY_NOTICES.md` if plugin versions or licenses changed.

Version 1.19.0 is the selected runtime. The manifest also retains 1.17.0 for
rollback (matching the previously vendored `rime.dll` SHA-256
`86b4c7357d4c6d293ce5589b234d8859ca2ac30923a03bedfa3926eeaf97fb0b`).
The official release archive includes librime-lua, librime-octagram and
librime-predict; on macOS the plugins are loaded from `lib/rime-plugins/`
relative to `librime.dylib`.

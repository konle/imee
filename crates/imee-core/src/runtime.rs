use crate::config::{AppPaths, Settings};
use crate::error::{ImeeError, Result};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct RimeRuntime {
    /// librime dynamic library path (`rime.dll` on Windows, `librime*.dylib`
    /// or `librime.so` on Unix).
    pub dll: PathBuf,
    pub shared_data_dir: PathBuf,
    pub origin: String,
    pub version: Option<String>,
}

#[cfg(windows)]
fn version_key(name: &str) -> Vec<u64> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

#[cfg(windows)]
fn library_filename() -> &'static str {
    "rime.dll"
}

#[cfg(target_os = "macos")]
fn library_filename() -> &'static str {
    "librime.dylib"
}

#[cfg(all(unix, not(target_os = "macos")))]
fn library_filename() -> &'static str {
    "librime.so"
}

#[cfg(target_os = "macos")]
fn library_alternates() -> &'static [&'static str] {
    &["librime.dylib", "librime.1.dylib"]
}

#[cfg(not(target_os = "macos"))]
fn library_alternates() -> &'static [&'static str] {
    &[]
}

/// Find installed Weasel runtimes, newest version first. Only read-only discovery.
#[cfg(windows)]
fn installed_runtimes() -> Vec<RimeRuntime> {
    let mut roots = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        if let Some(v) = std::env::var_os(var) {
            roots.push(PathBuf::from(v));
        }
    }
    roots.push(PathBuf::from(r"C:\Program Files"));
    let mut found = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for root in roots {
        let rime_dir = root.join("Rime");
        let Ok(entries) = std::fs::read_dir(&rime_dir) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort_by(|a, b| {
            let ka = a
                .file_name()
                .and_then(|s| s.to_str())
                .map(version_key)
                .unwrap_or_default();
            let kb = b
                .file_name()
                .and_then(|s| s.to_str())
                .map(version_key)
                .unwrap_or_default();
            kb.cmp(&ka)
        });
        dirs.push(rime_dir.clone());
        for dir in dirs {
            let dll = dir.join("rime.dll");
            let data = dir.join("data");
            if dll.is_file() && data.join("default.yaml").is_file() {
                let key = dll.to_string_lossy().to_lowercase();
                if seen.insert(key) {
                    found.push(RimeRuntime {
                        dll,
                        shared_data_dir: data,
                        origin: "detected-weasel".into(),
                        version: None,
                    });
                }
            }
        }
    }
    found
}

#[cfg(not(windows))]
fn installed_runtimes() -> Vec<RimeRuntime> {
    Vec::new()
}

fn unique_push(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !path.as_os_str().is_empty() && !list.iter().any(|p| p == &path) {
        list.push(path);
    }
}

fn push_library_candidates(list: &mut Vec<PathBuf>, dir: &Path) {
    unique_push(list, dir.join(library_filename()));
    for alternate in library_alternates() {
        unique_push(list, dir.join(alternate));
    }
}

fn push_shared_data_candidates(list: &mut Vec<PathBuf>, dir: &Path) {
    for candidate in [
        dir.join("data"),
        dir.join("runtime").join("data"),
        dir.join("Resources").join("rime-data"),
        dir.join("resources").join("rime-data"),
        dir.join("share").join("rime-data"),
    ] {
        unique_push(list, candidate);
    }
}

/// Resolve librime + its shared data directory.
///
/// Precedence: explicit settings → environment → files shipped beside Imee →
/// installed Weasel runtimes (Windows). This means a manually specified
/// Wanxiang directory automatically reuses the user's existing Rime runtime
/// if present.
pub fn detect_runtime(settings: &Settings, paths: &AppPaths) -> Result<RimeRuntime> {
    let mut libraries = Vec::new();
    if let Some(p) = &settings.engine_path {
        unique_push(&mut libraries, p.clone());
    }
    for var in ["IMEE_RIME_DLL", "IMEE_RIME_LIBRARY"] {
        if let Some(p) = std::env::var_os(var) {
            unique_push(&mut libraries, PathBuf::from(p));
        }
    }
    let mut executable_dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            executable_dirs.push(dir.to_path_buf());
            push_library_candidates(&mut libraries, dir);
            unique_push(&mut libraries, dir.join("runtime").join(library_filename()));
            push_library_candidates(&mut libraries, &dir.join("runtime"));
            // macOS .app layout: Contents/MacOS/<exe>, Contents/Frameworks/*
            if let Some(contents) = dir.parent() {
                push_library_candidates(&mut libraries, &contents.join("Frameworks"));
                push_library_candidates(&mut libraries, &contents.join("Resources").join("runtime"));
            }
        }
    }
    push_library_candidates(&mut libraries, &paths.home.join("runtime"));
    let installed = installed_runtimes();

    let explicit_library = settings.engine_path.is_some();
    if explicit_library {
        let requested = libraries.first().cloned().unwrap_or_default();
        if !requested.is_file() {
            return Err(ImeeError::RimeMissing(format!(
                "显式指定的 engine_path 不存在：{}",
                requested.display()
            )));
        }
    }

    let mut chosen: Option<(PathBuf, Option<PathBuf>)> = None;
    for candidate in &libraries {
        if candidate.is_file() {
            chosen = Some((candidate.clone(), None));
            break;
        }
    }
    if chosen.is_none() {
        if let Some(rt) = installed.first() {
            chosen = Some((rt.dll.clone(), Some(rt.shared_data_dir.clone())));
        }
    }
    let Some((library, installed_data)) = chosen else {
        return Err(ImeeError::RimeMissing(format!(
            "未找到 {}（librime）。请安装运行库，或在 settings.json 的 engine_path 指定路径。",
            library_filename()
        )));
    };

    // Shared data candidates, in order. Only accept directories that look like a Rime data dir.
    let mut shared_candidates = Vec::new();
    if let Some(p) = &settings.shared_data_dir {
        unique_push(&mut shared_candidates, p.clone());
    }
    for var in ["IMEE_RIME_SHARED_DATA", "IMEE_RIME_DATA"] {
        if let Some(p) = std::env::var_os(var) {
            unique_push(&mut shared_candidates, PathBuf::from(p));
        }
    }
    if let Some(parent) = library.parent() {
        push_shared_data_candidates(&mut shared_candidates, parent);
        if let Some(grandparent) = parent.parent() {
            push_shared_data_candidates(&mut shared_candidates, grandparent);
        }
    }
    for dir in &executable_dirs {
        push_shared_data_candidates(&mut shared_candidates, dir);
        if let Some(parent) = dir.parent() {
            push_shared_data_candidates(&mut shared_candidates, parent);
        }
    }
    for candidate in [
        paths.home.join("data"),
        paths.home.join("runtime").join("data"),
        paths.home.join("rime-data"),
    ] {
        unique_push(&mut shared_candidates, candidate);
    }
    if let Some(data) = &installed_data {
        unique_push(&mut shared_candidates, data.clone());
    }
    for rt in &installed {
        unique_push(&mut shared_candidates, rt.shared_data_dir.clone());
    }
    let shared_data_dir = shared_candidates
        .iter()
        .find(|dir| {
            dir.join("default.yaml").is_file()
                || dir.join("pinyin.yaml").is_file()
                || dir.join("opencc").is_dir()
        })
        .cloned()
        .ok_or_else(|| {
            ImeeError::RimeMissing(format!(
                "找到 {}，但未找到配套的 Rime 共享数据目录（需要包含 data/default.yaml 等预设文件）。请设置 shared_data_dir。",
                library.display()
            ))
        })?;

    let origin = if explicit_library {
        "manual".into()
    } else if installed.iter().any(|rt| rt.dll == library) {
        "detected-weasel".into()
    } else {
        "bundled".into()
    };
    Ok(RimeRuntime {
        dll: library,
        shared_data_dir,
        origin,
        version: None,
    })
}

/// Locate the engine daemon beside the currently running executable.
pub fn engine_daemon_path() -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os("IMEE_ENGINE_EXE") {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return Some(p);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let names: &[&str] = if cfg!(windows) {
        &["imee-engine.exe"]
    } else {
        &["imee-engine"]
    };
    for name in names {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
        // macOS application bundle: helper tools next to the main executable.
        if let Some(contents) = dir.parent() {
            let bundle_helper = contents.join("Helpers").join(name);
            if bundle_helper.is_file() {
                return Some(bundle_helper);
            }
        }
    }
    None
}

pub fn runtime_summary(rt: &RimeRuntime) -> String {
    format!("{}  ·  {}", rt.dll.display(), rt.shared_data_dir.display())
}

pub fn copy_runtime_tree(dll: &Path, shared: &Path, dest_runtime: &Path) -> Result<()> {
    std::fs::create_dir_all(dest_runtime).map_err(|e| ImeeError::Other(e.to_string()))?;
    let dest_dll = dest_runtime.join(library_filename());
    std::fs::copy(dll, &dest_dll)
        .map_err(|e| ImeeError::Other(format!("复制 librime 失败: {e}")))?;
    if let Some(parent) = dll.parent() {
        let plugins = parent.join("rime-plugins");
        if plugins.is_dir() {
            copy_dir(&plugins, &dest_runtime.join("rime-plugins"))?;
        }
    }
    let dest_data = dest_runtime.join("data");
    copy_dir(shared, &dest_data)?;
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)
        .map_err(|e| ImeeError::Other(format!("{}: {e}", dst.display())))?;
    for entry in std::fs::read_dir(src)
        .map_err(|e| ImeeError::Other(e.to_string()))?
        .flatten()
    {
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if sp.is_dir() {
            copy_dir(&sp, &dp)?;
        } else if sp.is_file() {
            std::fs::copy(&sp, &dp)
                .map_err(|e| ImeeError::Other(format!("复制 {} 失败: {e}", sp.display())))?;
        }
    }
    Ok(())
}

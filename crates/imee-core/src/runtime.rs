use crate::config::{AppPaths, Settings};
use crate::error::{ImeeError, Result};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct RimeRuntime {
    pub dll: PathBuf,
    pub shared_data_dir: PathBuf,
    pub origin: String,
    pub version: Option<String>,
}

fn version_key(name: &str) -> Vec<u64> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

/// Find installed Weasel runtimes, newest version first. Only read-only discovery.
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

fn unique_push(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !path.as_os_str().is_empty() && !list.iter().any(|p| p == &path) {
        list.push(path);
    }
}

/// Resolve librime + its shared data directory.
///
/// Precedence: explicit settings → environment → files shipped beside Imee →
/// installed Weasel runtimes. This means a manually specified Wanxiang directory
/// automatically reuses the user's existing Rime runtime if present.
pub fn detect_runtime(settings: &Settings, paths: &AppPaths) -> Result<RimeRuntime> {
    let mut dlls = Vec::new();
    if let Some(p) = &settings.engine_path {
        unique_push(&mut dlls, p.clone());
    }
    if let Some(p) = std::env::var_os("IMEE_RIME_DLL") {
        unique_push(&mut dlls, PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            unique_push(&mut dlls, dir.join("rime.dll"));
            unique_push(&mut dlls, dir.join("runtime").join("rime.dll"));
        }
    }
    unique_push(&mut dlls, paths.home.join("runtime").join("rime.dll"));
    let installed = installed_runtimes();

    let explicit_dll = settings.engine_path.is_some();
    if explicit_dll {
        let requested = dlls.first().cloned().unwrap_or_default();
        if !requested.is_file() {
            return Err(ImeeError::RimeMissing(format!(
                "设置指定的 engine_path 不存在：{}",
                requested.display()
            )));
        }
    }

    let mut chosen: Option<(PathBuf, Option<PathBuf>)> = None;
    for candidate in &dlls {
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
    let Some((dll, installed_data)) = chosen else {
        return Err(ImeeError::RimeMissing(
            "未找到 rime.dll。请安装小狼毫 / librime，或在 Imee 设置中手动选择 rime.dll。".into(),
        ));
    };

    // Shared data candidates, in order. Only accept directories that look like a Rime data dir.
    let mut shared_candidates = Vec::new();
    if let Some(p) = &settings.shared_data_dir {
        shared_candidates.push(p.clone());
    }
    if let Some(p) = std::env::var_os("IMEE_RIME_SHARED_DATA") {
        shared_candidates.push(PathBuf::from(p));
    }
    if let Some(parent) = dll.parent() {
        shared_candidates.push(parent.join("data"));
        shared_candidates.push(parent.join("runtime").join("data"));
    }
    if let Some(data) = &installed_data {
        shared_candidates.push(data.clone());
    }
    for rt in &installed {
        shared_candidates.push(rt.shared_data_dir.clone());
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
                "找到 {}，但未找到配套的 Rime 共享数据目录（需要包含 data/default.yaml 等预设文件）。请在设置中指定 shared_data_dir。",
                dll.display()
            ))
        })?;

    let origin = if explicit_dll {
        "manual".into()
    } else if installed.iter().any(|rt| rt.dll == dll) {
        "detected-weasel".into()
    } else {
        "bundled".into()
    };
    Ok(RimeRuntime {
        dll,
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
    for name in ["imee-engine.exe", "imee-engine"] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn runtime_summary(rt: &RimeRuntime) -> String {
    format!("{}  ·  {}", rt.dll.display(), rt.shared_data_dir.display())
}

pub fn copy_runtime_tree(dll: &Path, shared: &Path, dest_runtime: &Path) -> Result<()> {
    std::fs::create_dir_all(dest_runtime).map_err(|e| ImeeError::Other(e.to_string()))?;
    let dest_dll = dest_runtime.join("rime.dll");
    std::fs::copy(dll, &dest_dll)
        .map_err(|e| ImeeError::Other(format!("复制 rime.dll 失败: {e}")))?;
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

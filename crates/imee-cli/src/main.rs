use imee_core::IME_NAME;
use imee_core::catalog::{Catalog, build_catalog};
use imee_core::client::{ensure_daemon, restart_daemon, stop_daemon, try_ping};
use imee_core::config::{AppPaths, Settings};
use imee_core::deploy::{DeployOptions, deploy, load_catalog_cached, load_report};
use imee_core::instance::DeploymentGuard;
use imee_core::ipc::connect_pipe;
use imee_core::options::OptionStore;
use imee_core::protocol::{Request, Response};
use imee_core::runtime::{detect_runtime, runtime_summary};
use imee_core::workspace::inspect_source;
use std::path::PathBuf;
use std::time::Duration;

struct Args {
    command: String,
    flags: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse() -> Self {
        let mut it = std::env::args().skip(1);
        let command = it.next().unwrap_or_else(|| "help".into());
        let mut flags = Vec::new();
        while let Some(arg) = it.next() {
            if let Some(rest) = arg.strip_prefix("--") {
                if let Some((k, v)) = rest.split_once('=') {
                    flags.push((k.to_string(), Some(v.to_string())));
                } else {
                    // Boolean flags; consume the next token as value only for known value flags.
                    let takes_value = matches!(
                        rest,
                        "wanxiang"
                            | "engine"
                            | "shared"
                            | "schemas"
                            | "home"
                            | "text"
                            | "schema"
                            | "dll"
                            | "wav"
                            | "dir"
                            | "edition"
                            | "scheme"
                    );
                    if takes_value {
                        flags.push((rest.to_string(), it.next()));
                    } else {
                        flags.push((rest.to_string(), None));
                    }
                }
            }
        }
        Self { command, flags }
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(k, _)| k == name)
            .and_then(|(_, v)| v.as_deref())
    }

    fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(k, _)| k == name)
    }

    fn paths(&self) -> AppPaths {
        self.value("home")
            .map(AppPaths::new)
            .unwrap_or_else(AppPaths::discover)
    }
}

fn print_json<T: serde::Serialize>(value: &T) {
    match serde_json::to_string_pretty(value) {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("JSON 输出失败: {e}"),
    }
}

fn print_help() {
    println!(
        "{IME_NAME}  v{}\n\n用法：imee-cli <命令> [选项]\n\n命令：\n  deploy        停用旧引擎 → 镜像词库 → 由 Rime 部署 → 生成菜单 → 试打验证\n  inspect       只读检查指定的万象词库目录\n  doctor        检查配置、运行时、编译产物、菜单与引擎状态\n  start / stop  启动或停止引擎服务\n  restart       优雅重启引擎（保留学习数据与固化开关，前端自动重连）\n  status        查看引擎服务、词库与菜单摘要\n  menu          从运行中的引擎获取根据 YAML 生成的实时菜单\n  probe         通过真实引擎试打（默认 nihao），可加 --schema、--text、--json\n  saved-options 查看已固定保存的 Rime/万象开关状态（可加 --json）\n  reset-options 清除已固定状态并恢复 YAML 默认值（可加 --schema，自动重启引擎）\n  path          打印配置与工作目录\n  wanxiang-check    查询官方仓库最新稳定版与 LTS 语法模型（不修改文件）\n  wanxiang-install  校验并安装/更新官方万象到 --dir；--edition 选版本；--scheme 选基础方案\n  wanxiang-scheme   不联网，为已托管目录应用基础方案（如 小鹤双拼、自然码、全拼）并更新清单\n\n常用选项：\n  --wanxiang <目录>   手动指定万象词库根目录\n  --engine <文件>     手动指定 rime.dll\n  --shared <目录>     手动指定 Rime 共享 data 目录\n  --schemas a,b       启用方案及菜单顺序（默认沿用 default.yaml）\n  --no-probe          部署后不加载引擎试打（仅调试）\n  --dir <目录>        官方托管词库的目标目录（不会覆盖非托管目录）
  --edition <id>      官方发行版本：zrm-fuzhu（默认）、flypy-fuzhu、wx-fuzhu、base、lite、pure 等
  --scheme <name>     基础映射：小鹤双拼、自然码、全拼、微软双拼等（flypy-fuzhu 默认小鹤双拼）
  --json              机器可读输出",
        imee_core::VERSION
    );
}

fn print_snapshot(snapshot: &imee_core::protocol::EngineSnapshot, show_options: bool) {
    let s = &snapshot.status;
    println!(
        "方案：{}（{}）  中文={}  全角={}  中文标点={}",
        s.schema_name, s.schema_id, !s.ascii_mode, s.full_shape, !s.ascii_punct
    );
    if let Some(c) = &snapshot.composition {
        println!("预编辑：{}", c.preedit);
    }
    if let Some(m) = &snapshot.menu {
        for (i, c) in m.candidates.iter().enumerate() {
            let marker = if i == m.highlighted { "▶" } else { " " };
            let comment = if c.comment.is_empty() {
                String::new()
            } else {
                format!("  〔{}〕", c.comment.replace('\n', " "))
            };
            println!(" {marker} {}. {}{}", c.label, c.text, comment);
        }
        println!(
            "  第 {} 页{}",
            m.page_no + 1,
            if m.is_last_page { "（末页）" } else { "" }
        );
    }
    if show_options && !snapshot.options.is_empty() {
        println!("由 YAML 生成的开关：");
        for o in &snapshot.options {
            let id = o
                .name
                .clone()
                .unwrap_or_else(|| o.options.first().cloned().unwrap_or_default());
            println!("  • {id:<18} [{}] {}", o.active, o.labels.join(" / "));
        }
    }
}

fn cmd_inspect(args: &Args) -> bool {
    let paths = args.paths();
    let settings = paths.load_settings().unwrap_or_default();
    let source = args
        .value("wanxiang")
        .map(PathBuf::from)
        .or(settings.wanxiang_path)
        .or_else(|| Settings::default().wanxiang_path);
    let Some(source) = source else {
        eprintln!("尚未配置万象目录，请传入 --wanxiang <目录>。");
        return false;
    };
    match inspect_source(&source) {
        Ok(info) => {
            if args.has("json") {
                print_json(&info);
            } else {
                println!("目录：{}", info.path.display());
                println!(
                    "识别：{} · {}（{}）",
                    info.kind,
                    info.edition,
                    if info.valid { "有效" } else { "无效" }
                );
                println!(
                    "方案：{} 个；词库文件 {} 个（{} MiB）；Lua {} 个；语法模型 {} 个（{} MiB）",
                    info.counts.schema_files,
                    info.counts.dict_files,
                    info.counts.dict_bytes / 1048576,
                    info.counts.lua_files,
                    info.counts.grammar_files,
                    info.counts.grammar_bytes / 1048576
                );
                for s in &info.schemas {
                    println!(
                        "  - {:<22} {}  [{}，{} 个开关]",
                        s.id,
                        s.name,
                        if s.role == "primary" {
                            "主方案"
                        } else {
                            "组件"
                        },
                        s.switches
                    );
                }
                for w in &info.warnings {
                    println!("提示：{w}");
                }
                for e in &info.errors {
                    println!("错误：{e}");
                }
            }
            info.valid
        }
        Err(e) => {
            eprintln!("{e}");
            false
        }
    }
}

fn cmd_deploy(args: &Args) -> bool {
    let paths = args.paths();
    let mut settings = match paths.load_settings() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return false;
        }
    };
    if let Some(v) = args.value("wanxiang") {
        settings.wanxiang_path = Some(PathBuf::from(v));
    }
    if let Some(v) = args.value("engine") {
        settings.engine_path = Some(PathBuf::from(v));
    }
    if let Some(v) = args.value("shared") {
        settings.shared_data_dir = Some(PathBuf::from(v));
    }
    let enabled = args.value("schemas").map(|s| {
        s.split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect()
    });
    // Hold the per-home deployment lock before stopping the engine so TSF,
    // tray or another frontend cannot spawn a new engine against the same
    // workspace while librime is writing build artifacts and probing.
    let deploy_guard = match DeploymentGuard::acquire(&paths.home) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            eprintln!("另一个部署任务正在进行，请稍后再试。");
            return false;
        }
        Err(e) => {
            eprintln!("无法创建部署锁：{e}");
            return false;
        }
    };
    // Never write build artifacts while another librime process owns them.
    match stop_daemon(&paths, Duration::from_secs(15)) {
        Ok(true) => println!("已停止旧引擎服务。"),
        Ok(false) => {}
        Err(e) => {
            eprintln!("{e}");
            return false;
        }
    }
    let opts = DeployOptions {
        enabled_schemas: enabled,
        persist_settings: true,
        skip_probe: args.has("no-probe"),
        ..Default::default()
    };
    match deploy(&paths, &mut settings, &opts) {
        Ok(report) => {
            if args.has("json") {
                print_json(&report);
            } else {
                println!("部署成功（{} ms）", report.duration_ms);
                println!("词库来源：{}（保持只读）", report.source.display());
                println!("Imee 工作区：{}", report.workspace.display());
                println!("Rime 运行时：{}", report.runtime);
                println!(
                    "镜像：{} 个文件，复用 {}，硬链接 {}，复制 {}，清理 {}",
                    report.mirror.total_files,
                    report.mirror.reused_files,
                    report.mirror.linked_files,
                    report.mirror.copied_files,
                    report.mirror.removed_files
                );
                println!("已启用方案：{}", report.enabled_schemas.join(", "));
                println!("菜单方案：{} 个", report.catalog.schemas.len());
                for s in &report.catalog.schemas {
                    if report.enabled_schemas.contains(&s.id) {
                        println!(
                            "  ◆ {}（{}）{} 个开关，来源={}",
                            s.name,
                            s.id,
                            s.switches.len(),
                            s.source
                        );
                        for sw in &s.switches {
                            println!("      {}: {}", sw.id(), sw.labels().join(" / "));
                        }
                    }
                }
                if let Some(p) = &report.probe {
                    println!("试打「{}」→ {}", p.sample_input, p.candidates.join(" / "));
                    println!(
                        "Lua 扩展：{}",
                        if p.lua_loaded {
                            "已加载并返回 /wx 候选"
                        } else {
                            "未确认（可能为非 Pro 方案，详见 doctor）"
                        }
                    );
                }
                for w in &report.warnings {
                    println!("提示：{w}");
                }
            }
            if !report.errors.is_empty() {
                for e in &report.errors {
                    eprintln!("{e}");
                }
            }
            drop(deploy_guard);
            if !args.has("no-start") {
                match ensure_daemon(&paths, Duration::from_secs(45)) {
                    Ok(()) => {
                        if !args.has("json") {
                            println!("引擎服务已启动，可以开始输入。");
                        }
                    }
                    Err(e) => {
                        eprintln!("引擎服务未启动：{e}");
                        return false;
                    }
                }
            }
            true
        }
        Err(e) => {
            eprintln!("部署失败：{e}");
            if let Some(report) = load_report(&paths) {
                for line in &report.errors {
                    if !line.is_empty() && !e.to_string().contains(line.as_str()) {
                        eprintln!("  {line}");
                    }
                }
            }
            false
        }
    }
}

fn cmd_doctor(args: &Args) -> bool {
    let paths = args.paths();
    let settings = paths.load_settings().unwrap_or_default();
    let source = args
        .value("wanxiang")
        .map(PathBuf::from)
        .or_else(|| settings.wanxiang_path.clone());
    let inspection = source.as_ref().map(|p| inspect_source(p));
    let runtime = detect_runtime(&settings, &paths);
    let catalog = load_catalog_cached(&paths).or_else(|_| build_catalog(&paths.workspace));
    let report = load_report(&paths);
    let ping = try_ping(&paths);
    let build = paths.workspace.join("build");
    let artifacts: Vec<String> = std::fs::read_dir(&build)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    if args.has("json") {
        let (inspect_ok, inspect_err) = match &inspection {
            Some(Ok(info)) => (Some(info), None),
            Some(Err(e)) => (None, Some(e.to_string())),
            None => (None, None),
        };
        let value = serde_json::json!({
            "home": paths.home, "settings": settings, "workspace": paths.workspace,
            "inspection": inspect_ok, "inspection_error": inspect_err,
            "runtime": runtime.as_ref().ok().map(|r| serde_json::json!({"dll": r.dll, "shared": r.shared_data_dir, "origin": r.origin})),
            "runtime_error": runtime.as_ref().err().map(|e| e.to_string()),
            "catalog": catalog.as_ref().ok(), "catalog_error": catalog.as_ref().err().map(|e| e.to_string()),
            "daemon_pid": ping.map(|p| p.0), "report_success": report.as_ref().map(|r| r.success),
            "probe": report.as_ref().and_then(|r| r.probe.clone()), "build_artifacts": artifacts,
        });
        print_json(&value);
        return runtime.is_ok() && catalog.is_ok();
    }
    println!("Imee 诊断");
    println!("  用户目录：{}", paths.home.display());
    println!("  设置文件：{}", paths.settings.display());
    match &source {
        Some(_s) => match &inspection {
            Some(Ok(info)) => println!(
                "  万象词库：{} · {} · {} 个方案 · {} 个开关合计",
                info.path.display(),
                info.edition,
                info.counts.schema_files,
                info.schemas.iter().map(|s| s.switches).sum::<usize>()
            ),
            Some(Err(e)) => println!("  万象词库：✗ {e}"),
            None => {}
        },
        None => println!("  万象词库：尚未配置"),
    }
    match &runtime {
        Ok(rt) => println!("  Rime 运行时：✓ {}", runtime_summary(rt)),
        Err(e) => println!("  Rime 运行时：✗ {e}"),
    }
    match &catalog {
        Ok(c) => {
            println!("  方案目录：✓ {} 个方案", c.schemas.len());
            let enabled = settings
                .enabled_schemas
                .clone()
                .unwrap_or_else(|| c.default_enabled.clone());
            for s in &c.schemas {
                println!(
                    "    {} {:<22} {:<16} {} 个开关 [{}]",
                    if enabled.contains(&s.id) {
                        "◆"
                    } else {
                        "◇"
                    },
                    s.id,
                    s.name,
                    s.switches.len(),
                    s.source
                );
            }
        }
        Err(e) => println!("  方案目录：✗ {e}"),
    }
    match &ping {
        Some((pid, _, _)) => println!("  引擎服务：● 运行中 pid={pid}"),
        None => println!("  引擎服务：○ 未运行"),
    }
    if let Some(r) = &report {
        println!(
            "  最近部署：{}（{} ms）",
            if r.success { "成功" } else { "失败" },
            r.duration_ms
        );
        for s in &r.warnings {
            println!("    ⚠ {s}");
        }
    }
    runtime.is_ok() && catalog.is_ok()
}

fn open_session(
    paths: &AppPaths,
    timeout: Duration,
) -> imee_core::Result<(imee_core::ipc::PipeEndpoint, u64)> {
    let mut endpoint = connect_pipe(&paths.pipe_name(), timeout)
        .map_err(|e| imee_core::ImeeError::Ipc(format!("无法连接引擎服务：{e}")))?;
    let response: Response = endpoint.request(&Request::CreateSession)?;
    match response {
        Response::Session { session } => Ok((endpoint, session)),
        Response::Error { message } => Err(imee_core::ImeeError::Other(message)),
        _ => Err(imee_core::ImeeError::Ipc("创建会话时收到意外响应".into())),
    }
}

fn cmd_probe(args: &Args) -> bool {
    let paths = args.paths();
    if let Err(e) = ensure_daemon(&paths, Duration::from_secs(45)) {
        eprintln!("{e}");
        return false;
    }
    let text = args.value("text").unwrap_or("nihao");
    let result = (|| -> imee_core::Result<(imee_core::protocol::EngineSnapshot, String)> {
        let (mut ep, _session) = open_session(&paths, Duration::from_secs(2))?;
        if let Some(schema) = args.value("schema") {
            let resp: Response = ep.request(&Request::SelectSchema { id: schema.into() })?;
            if let Response::Error { message } = resp {
                return Err(imee_core::ImeeError::Other(message));
            }
        }
        let mut last: Option<Response> = None;
        let mut committed = String::new();
        for ch in text.chars() {
            // ASCII characters map directly to X11 keysyms accepted by RimeProcessKey.
            let resp: Response = ep.request(&Request::ProcessKey {
                keycode: ch as i32,
                mask: 0,
            })?;
            match &resp {
                Response::Error { message } => {
                    return Err(imee_core::ImeeError::Other(message.clone()));
                }
                Response::Key(outcome) => {
                    if let Some(c) = &outcome.commit {
                        committed.push_str(c);
                    }
                }
                _ => return Err(imee_core::ImeeError::Ipc("ProcessKey 收到意外响应".into())),
            }
            last = Some(resp);
        }
        let snapshot = match last {
            Some(Response::Key(outcome)) => outcome.snapshot,
            _ => match ep.request::<_, Response>(&Request::GetState)? {
                Response::State(s) => s,
                Response::Error { message } => return Err(imee_core::ImeeError::Other(message)),
                _ => return Err(imee_core::ImeeError::Ipc("GetState 收到意外响应".into())),
            },
        };
        Ok((snapshot, committed))
    })();
    match result {
        Ok((snapshot, committed)) => {
            if args.has("json") {
                print_json(
                    &serde_json::json!({"input": text, "snapshot": snapshot, "committed": committed}),
                );
            } else {
                println!("实时试打：{text}");
                print_snapshot(&snapshot, true);
                if !committed.is_empty() {
                    println!("已上屏：{committed}");
                }
            }
            snapshot
                .menu
                .as_ref()
                .map(|m| !m.candidates.is_empty())
                .unwrap_or(false)
                || !committed.is_empty()
        }
        Err(e) => {
            eprintln!("试打失败：{e}");
            false
        }
    }
}

fn cmd_menu(args: &Args) -> bool {
    let paths = args.paths();
    let result = (|| -> imee_core::Result<imee_core::protocol::MenuModel> {
        let (mut ep, _session) = open_session(&paths, Duration::from_secs(2))?;
        match ep.request::<_, Response>(&Request::GetMenu)? {
            Response::Menu(m) => Ok(m),
            Response::Error { message } => Err(imee_core::ImeeError::Other(message)),
            _ => Err(imee_core::ImeeError::Ipc("GetMenu 收到意外响应".into())),
        }
    })();
    match result {
        Ok(menu) => {
            if args.has("json") {
                print_json(&menu);
            } else {
                println!(
                    "{}  ·  当前：{}（{}）",
                    menu.title, menu.schema_name, menu.schema_id
                );
                println!("── 输入方案 ──");
                for s in &menu.schemas {
                    println!(
                        "  {} {:<12} {}",
                        if s.active { "●" } else { "○" },
                        s.id,
                        s.name
                    );
                }
                println!("── 方案开关（由 YAML 生成）──");
                for (i, o) in menu.switches.iter().enumerate() {
                    let id = o.name.clone().unwrap_or_else(|| o.options.join("/"));
                    let shortcut = o
                        .shortcut
                        .as_ref()
                        .map(|s| format!("  快捷键：{s}（可用时自动记住）"))
                        .unwrap_or_default();
                    println!(
                        "  {:>2}. {:<22} 当前：{:<8} 可选：{}{}",
                        i + 1,
                        id,
                        o.active_label,
                        o.labels.join(" / "),
                        shortcut
                    );
                }
            }
            true
        }
        Err(e) => {
            eprintln!("{e}");
            false
        }
    }
}

fn cmd_status(args: &Args) -> bool {
    let paths = args.paths();
    let ping = try_ping(&paths);
    let catalog: Option<Catalog> = load_catalog_cached(&paths).ok();
    let settings = paths.load_settings().unwrap_or_default();
    let report = load_report(&paths);
    if args.has("json") {
        print_json(&serde_json::json!({
            "daemon_pid": ping.map(|p| p.0), "home": paths.home, "settings": settings,
            "catalog": catalog, "last_deploy_success": report.as_ref().map(|r| r.success),
            "probe": report.as_ref().and_then(|r| r.probe.clone()),
        }));
        return true;
    }
    println!("{} v{}", imee_core::IME_NAME, imee_core::VERSION);
    println!("配置目录：{}", paths.home.display());
    match ping {
        Some((pid, _, _)) => println!("引擎服务：运行中（pid {pid}）"),
        None => println!("引擎服务：未运行"),
    }
    match &settings.wanxiang_path {
        Some(p) => println!("手动指定的词库路径：{}", p.display()),
        None => println!("手动指定的词库路径：未设置"),
    }
    if let Some(c) = &catalog {
        let enabled = settings
            .enabled_schemas
            .clone()
            .unwrap_or_else(|| c.default_enabled.clone());
        println!("可用方案：{} 个", c.schemas.len());
        for s in &c.schemas {
            if enabled.contains(&s.id) {
                println!(
                    "  ◆ {}（{}）{} 个开关，[{}]",
                    s.name,
                    s.id,
                    s.switches.len(),
                    s.source
                );
            }
        }
    } else {
        println!("尚未生成菜单目录，请先运行 deploy。");
    }
    if let Some(r) = &report {
        println!(
            "最近部署：{}（{} ms）",
            if r.success { "成功" } else { "失败" },
            r.duration_ms
        );
        if let Some(p) = &r.probe {
            println!("试打「{}」→ {}", p.sample_input, p.candidates.join(" / "));
            println!(
                "Lua：{}",
                if p.lua_loaded {
                    "已加载"
                } else {
                    "未确认"
                }
            );
        }
        for w in &r.warnings {
            println!("提示：{w}");
        }
    }
    ping.is_some()
}

fn main() {
    let args = Args::parse();
    let ok = match args.command.as_str() {
        "help" | "--help" | "-h" => {
            print_help();
            true
        }
        "version" => {
            println!("{} {}", imee_core::IME_NAME, imee_core::VERSION);
            true
        }
        "inspect" => cmd_inspect(&args),
        "configure-wanxiang" => {
            let Some(dir) = args.value("dir").map(PathBuf::from) else {
                eprintln!("请使用 --dir <词库安装位置> 保存推荐目录。");
                std::process::exit(1);
            };
            let paths = args.paths();
            match paths.load_settings() {
                Ok(mut settings) => {
                    settings.wanxiang_path = Some(dir.clone());
                    match paths.save_settings(&settings) {
                        Ok(()) => {
                            println!("已保存万象词库位置：{}（尚未下载词库）", dir.display());
                            true
                        }
                        Err(e) => {
                            eprintln!("保存万象词库位置失败：{e}");
                            false
                        }
                    }
                }
                Err(e) => {
                    eprintln!("读取现有设置失败，未覆盖配置：{e}");
                    false
                }
            }
        }
        "deploy" => cmd_deploy(&args),
        "doctor" => cmd_doctor(&args),
        "probe" => cmd_probe(&args),
        "menu" => cmd_menu(&args),
        "status" => cmd_status(&args),
        "wanxiang-check" => match imee_core::github_auth::load_saved_token(&args.paths())
            .and_then(|token| imee_core::upstream::check_upstream_with_token(token.as_deref()))
        {
            Ok(release) => {
                if args.has("json") {
                    print_json(&release);
                } else {
                    println!(
                        "万象官方最新稳定版：{}（{}）",
                        release.tag, release.published_at
                    );
                    for a in &release.assets {
                        println!(
                            "  {} · {:.1} MiB · {}",
                            a.name,
                            a.size as f64 / 1048576.0,
                            a.digest.as_deref().unwrap_or("-")
                        );
                    }
                    println!(
                        "必装语法模型：{} · {} · {:.1} MiB",
                        release.grammar.name,
                        release.grammar_tag,
                        release.grammar.size as f64 / 1048576.0
                    );
                }
                true
            }
            Err(e) => {
                eprintln!("{e}");
                false
            }
        },
        "wanxiang-install" => {
            let Some(dir) = args.value("dir").map(PathBuf::from) else {
                eprintln!("请使用 --dir <配置目录> 指定托管词库目录。");
                std::process::exit(1);
            };
            let edition = args.value("edition").unwrap_or("zrm-fuzhu");
            let scheme = args
                .value("scheme")
                .unwrap_or_else(|| imee_core::upstream::suggested_scheme(edition));
            match imee_core::github_auth::load_saved_token(&args.paths()).and_then(|token| {
                imee_core::upstream::install_or_update_with_scheme_and_token(
                    &dir,
                    edition,
                    scheme,
                    token.as_deref(),
                )
            }) {
                Ok(report) => {
                    if args.has("json") {
                        print_json(&report);
                    } else {
                        println!(
                            "官方万象 {}（{} · 基础方案 {}）已安装到 {}：更新 {} 个文件，未变 {} 个，保留用户修改 {} 个；语法包{}。",
                            report.release_tag,
                            report.edition,
                            report.scheme,
                            report.target.display(),
                            report.files_installed,
                            report.files_unchanged,
                            report.user_modified_preserved.len(),
                            if report.grammar_downloaded {
                                "已下载并校验"
                            } else {
                                "已是最新"
                            }
                        );
                    }
                    true
                }
                Err(e) => {
                    eprintln!("安装官方万象失败：{e}");
                    false
                }
            }
        }
        "wanxiang-scheme" => {
            let (Some(dir), Some(scheme)) =
                (args.value("dir").map(PathBuf::from), args.value("scheme"))
            else {
                eprintln!(
                    "用法：imee-cli wanxiang-scheme --dir <托管目录> --scheme <小鹤双拼|自然码|全拼|...>"
                );
                std::process::exit(1);
            };
            match imee_core::upstream::apply_input_scheme(&dir, scheme) {
                Ok(log) => {
                    if args.has("json") {
                        print_json(&serde_json::json!({
                            "target": dir, "scheme": scheme, "actions": log
                        }));
                    } else {
                        println!(
                            "已为托管目录 {} 应用输入方案「{scheme}」：{}。请重新部署或重启引擎后生效。",
                            dir.display(),
                            log.join(", ")
                        );
                    }
                    true
                }
                Err(e) => {
                    eprintln!("应用输入方案失败：{e}");
                    false
                }
            }
        }
        "voice-check" => match imee_core::voice::recognizer_status() {
            Ok(info) => {
                println!("离线语音识别器就绪（本地 Windows Speech，不联网）：{info}");
                true
            }
            Err(e) => {
                eprintln!("{e}");
                false
            }
        },
        "voice-listen" => match imee_core::voice::recognize_once(12) {
            Ok(text) => {
                println!("{text}");
                true
            }
            Err(e) => {
                eprintln!("{e}");
                false
            }
        },
        "voice-transcribe" => match args.value("wav") {
            Some(path) => {
                match imee_core::voice::transcribe_wave(std::path::Path::new(&path), 15) {
                    Ok(text) => {
                        println!("{text}");
                        true
                    }
                    Err(e) => {
                        eprintln!("{e}");
                        false
                    }
                }
            }
            None => {
                eprintln!("用法：imee-cli voice-transcribe --wav <PCM WAV 文件>");
                false
            }
        },
        "start" => {
            let paths = args.paths();
            match ensure_daemon(&paths, Duration::from_secs(45)) {
                Ok(()) => {
                    if !args.has("json") {
                        println!("引擎服务已就绪。");
                    }
                    true
                }
                Err(e) => {
                    eprintln!("{e}");
                    false
                }
            }
        }
        "stop" => {
            let paths = args.paths();
            match stop_daemon(&paths, Duration::from_secs(15)) {
                Ok(true) => {
                    if !args.has("json") {
                        println!("引擎服务已停止。");
                    }
                    true
                }
                Ok(false) => {
                    if !args.has("json") {
                        println!("引擎服务本来就没有运行。");
                    }
                    true
                }
                Err(e) => {
                    eprintln!("{e}");
                    false
                }
            }
        }
        "restart" => {
            let paths = args.paths();
            match restart_daemon(&paths, Duration::from_secs(15), Duration::from_secs(45)) {
                Ok((old, new)) => {
                    if args.has("json") {
                        print_json(&serde_json::json!({
                            "restarted": true,
                            "old_pid": old,
                            "new_pid": new
                        }));
                    } else {
                        println!(
                            "引擎已重启并就绪（旧 pid={}，新 pid={new}）。",
                            old.unwrap_or(0)
                        );
                    }
                    true
                }
                Err(e) => {
                    eprintln!("重启引擎失败：{e}");
                    false
                }
            }
        }
        "path" => {
            let paths = args.paths();
            if args.has("json") {
                print_json(
                    &serde_json::json!({"home": paths.home, "settings": paths.settings, "workspace": paths.workspace, "logs": paths.logs, "catalog": paths.catalog}),
                );
            } else {
                println!(
                    "home={}\nsettings={}\nworkspace={}\nlogs={}",
                    paths.home.display(),
                    paths.settings.display(),
                    paths.workspace.display(),
                    paths.logs.display()
                );
            }
            true
        }
        "saved-options" => {
            let paths = args.paths();
            match OptionStore::load(&paths.options) {
                Ok(store) => {
                    if args.has("json") {
                        print_json(&store);
                    } else {
                        println!("开关记忆：{}", paths.options.display());
                        if store.schemas.is_empty() {
                            println!("（尚无已固定状态；通过菜单或万象快捷键切换后会自动保存）");
                        }
                        for (schema, values) in &store.schemas {
                            println!("  {schema}");
                            for (switch, state) in values {
                                println!("    {switch} = {state}");
                            }
                        }
                    }
                    true
                }
                Err(e) => {
                    eprintln!("{e}");
                    false
                }
            }
        }
        "reset-options" => {
            let paths = args.paths();
            let schema = args.value("schema");
            let was_running = try_ping(&paths).is_some();
            let result = (|| -> std::result::Result<usize, String> {
                if was_running {
                    stop_daemon(&paths, Duration::from_secs(15))
                        .map_err(|e| format!("停止引擎以重置开关失败：{e}"))?;
                }
                let mut store = OptionStore::load(&paths.options).map_err(|e| e.to_string())?;
                let removed = store.clear(schema);
                store.save(&paths.options).map_err(|e| e.to_string())?;
                if was_running {
                    ensure_daemon(&paths, Duration::from_secs(45))
                        .map_err(|e| format!("状态已清除，但引擎未自动重启：{e}"))?;
                }
                Ok(removed)
            })();
            match result {
                Ok(removed) => {
                    println!("已清除 {removed} 项固定的开关状态，下次会话将回到万象 YAML 默认值。");
                    if was_running {
                        println!("引擎已自动重启，新会话使用 YAML 默认值。");
                    }
                    true
                }
                Err(e) => {
                    eprintln!("{e}");
                    false
                }
            }
        }
        #[cfg(windows)]
        "register-tsf" => {
            let dll = args.value("dll").map(PathBuf::from).unwrap_or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|d| d.join("imee_tsf.dll")))
                    .unwrap_or_else(|| PathBuf::from("imee_tsf.dll"))
            });
            if imee_core::tsf_install::is_elevated() {
                match imee_core::tsf_install::register_system(&dll) {
                    Ok(info) => {
                        if args.has("json") {
                            print_json(&info);
                        } else {
                            println!("已注册到 Windows 输入法：{}", info.dll.display());
                            println!(
                                "TSF 语言配置：已登记；键盘分类：{} 组",
                                info.categories_registered
                            );
                            println!(
                                "加入当前用户输入法列表：{}（{}）",
                                if info.added_to_input_list {
                                    "成功"
                                } else {
                                    "未确认"
                                },
                                info.tip
                            );
                            println!("使用 Win+Space 切换输入法；Ctrl+` 打开万象状态菜单。");
                        }
                        true
                    }
                    Err(e) => {
                        eprintln!("注册输入法失败：{e}");
                        false
                    }
                }
            } else {
                match imee_core::tsf_install::register_tsf(&dll) {
                    Ok(()) => {
                        eprintln!(
                            "TSF 语言配置注册需要管理员权限；仅写入当前用户 COM 信息不会出现在系统输入法列表。\n请双击 Imee-Setup 安装程序，或从“以管理员身份运行”的终端执行。"
                        );
                    }
                    Err(e) => eprintln!("{e}"),
                }
                false
            }
        }
        #[cfg(windows)]
        "unregister-tsf" => {
            let _ = imee_core::tsf_install::unregister();
            if imee_core::tsf_install::is_elevated() {
                match imee_core::tsf_install::unregister_system() {
                    Ok(info) => {
                        if args.has("json") {
                            print_json(&info);
                        } else {
                            println!("已从 Windows 输入法列表和系统 TSF 注销 Imee。");
                        }
                        true
                    }
                    Err(e) => {
                        eprintln!("注销输入法失败：{e}");
                        false
                    }
                }
            } else {
                eprintln!("已清理当前用户的 Imee COM 信息；系统语言栏条目需要管理员权限才能移除。");
                false
            }
        }
        #[cfg(not(windows))]
        "register-tsf" | "unregister-tsf" => {
            eprintln!("TSF 注册仅适用于 Windows；macOS 请使用输入法应用包安装入口。");
            false
        }
        other => {
            eprintln!("未知命令：{other}\n");
            print_help();
            false
        }
    };
    if !ok {
        std::process::exit(1);
    }
}

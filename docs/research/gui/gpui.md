# GPUI 调研报告（Imee GUI 选型）

- 调研对象：`zed-industries/gpui`（GPUI）及 `longbridge/gpui-kit`（`gpui-component` / `gpui-base` / `gpui-kit`）
- 调研日期：**2026-12-22**（Asia/Shanghai）。以下所有 URL 的访问日期均为 2026-12-22，除非另有说明。
- 委托任务：`task-1`（GPUI 深度调研）。本文只做调研，不改应用代码。
- 证据标记：**【已核实】**= 本轮实时抓取的一手页面/API/crate 源码直接看到；**【推断】**= 基于已核实事实的工程判断，不是官方结论；**【官方声明】**= 项目方自述/营销口径，未经独立验证；**【未核实】**= 本轮没查完或配额受限。

> 取证方式：crates.io API 与 `static.crates.io` 的 `.crate` 源码包（下载到本机临时目录只读分析，未 `cargo build`、未污染 `target`）、`raw.githubusercontent.com`、`github.com` HTML（含内嵌 JSON）、`gpui.rs` / `gpui-kit.com` 官方文档、GitHub Search API。GitHub 未认证 API 的 core 配额在调研期间被全队消耗到仅剩 2 次，因此 **GitHub Languages 百分比与仓库级 contributor 统计未取得**，以 crates.io 发布源码的实测行数替代（见 §2.4）。

---

## 0. 结论摘要（先看这里）

| 问题 | 结论 |
|---|---|
| 是否推荐用 GPUI 替换 Imee 的 egui 表面 | **仅观察，暂不推荐替换**。设置应用与 AI 面板继续用 egui 的成本/风险明显更低；若团队有明确战略动机，值得做一个 **限时 PoC**（建议 2–3 周，只覆盖 AI 面板或设置的一个真实页面，绝不合入主干）。 |
| 候选窗 / 菜单 / 托盘 / 语音浮窗 | **明确不推荐 GPUI**。继续用原生 Win32+GDI。GPUI 在 Windows 上没有 `WS_EX_NOACTIVATE`、没有 owner 窗口选项、没有鼠标穿透、没有光标锚定 API，原生 `AnchoredPopup` 在 Windows 上直接返回 `PopupNotSupportedError`（0.3.0 源码已核实）。 |
| GPUI 当前成熟度 | 预发布（pre-1.0），**0.3.0 于 2026-12-09 发布，距今仅 13 天**；0.2.2 → 0.3.0 隔了约 14 个月，期间发生平台后端/渲染器大拆分。0.3.0 之后 `main` 的 Unreleased 已积累 20+ 项 breaking changes。**版本新、变动大、Windows 后端年轻**。 |
| gpui-component 生态 | 补齐控件的关键：75+ 文档化组件与基础件（README 口径；crates.io 描述写 60+），`gpui-component 1.1.0`、`gpui-kit 1.1.0` 于 2026-12-21 发布，每周一版；`gpui-kit` GitHub 23,725 stars；但同样 pre-1.0、1.0 才一周、且依赖体积巨大（`gpui-base` 单 crate 实测 240 个 `.rs`、186,744 行）。 |
| 最大风险 | ① Windows 后端仍有 open 的高影响缺陷（焦点/前台窗口 #260、UI Automation #826、显存/私有字节增长 #110、DirectWrite 热路径 #877）；② **中文/Rime IME 有多个 Windows open issue（#218、#165、#135、#118）**，其中 #135 明确复现 Rime/Weasel；③ 预发布 API 高频 breaking + 两层生态（gpui 与 gpui-kit）都在动；④ 重写约 5,400 行 UI + 状态/文本缓冲/后台桥接，收益主要是观感与长期组件能力，短期无硬收益。 |
| 重新评估触发条件 | 见 §7。核心信号：Windows 稳定版连续 2 个季度无 P0 IME/前台/崩溃问题；gpui 发布 1.0 或明确稳定策略；Imee 确实需要复杂桌面组件（代码编辑器/停靠布局/数据表/图表）或 egui 出现不可绕过的瓶颈；PoC 达到 §6 验收线。 |

---

## 1. 版本、发布节奏与许可证

### 1.1 当前版本与发布时间 【已核实】

来源：crates.io API `https://crates.io/api/v1/crates/gpui`、`/gpui_platform`、`/gpui_platform_windows`、`/gpui_renderer_d3d11`、`/gpui_renderer_wgpu`、`/gpui-component`、`/gpui-base`、`/gpui-kit`、`/gpui-kit-assets`、`/gpui_renderer_metal`（访问 2026-12-22）；页面 `https://crates.io/crates/gpui` 等。

| crate | 最新版 | 发布时间（UTC） | 许可证（crates.io） | 总下载 / 近期下载 |
|---|---|---|---|---|
| `gpui` | **0.3.0** | 2026-12-09 17:39 | Apache-2.0 | 972,671 / 675,231 |
| `gpui_platform` | **0.3.0** | 2026-12-09 18:37（crate 创建同日） | Apache-2.0 | 209,187 / 209,187 |
| `gpui_platform_windows` | 0.3.0 | 2026-12-09 18:28 | Apache-2.0 | 122,240 |
| `gpui_renderer_d3d11` | 0.3.0 | 2026-12-09 18:17 | Apache-2.0 | 122,204 |
| `gpui_renderer_wgpu` | 0.3.0 | 2026-12-09 17:43 | Apache-2.0 | 148,797 |
| `gpui_renderer_metal` | **未发布到 crates.io（API 404）**，仅存在于仓库 workspace | — | — | — |
| `gpui-component` | **1.1.0** | 2026-12-21 03:06 | Apache-2.0 | 1,489,525 / 1,355,778 |
| `gpui-base` | **1.1.0** | 2026-12-21 03:04 | Apache-2.0 | 1,341,028 / 1,320,432 |
| `gpui-kit` | **1.1.0** | 2026-12-21 03:08 | Apache-2.0 | 1,124,555 / 1,106,986 |
| `gpui-kit-assets` | 1.1.0 | 2026-12-21 03:03 | Apache-2.0 | 1,394,243 |

> 下载量口径说明：crates.io 的 `downloads` 是历史累计，`recent_downloads` 是近期口径，包含 CI、镜像、重复拉取，**不能等同于独立用户数**；此处仅用于量级对比（gpui-component 的下载量高于 gpui 本体）。

### 1.2 发布节奏 【已核实】

- `gpui` 全部 crates.io 版本：`0.1.0`（2022-06-23，MIT，已 yank）→ `0.2.0`（2025-10-09）→ `0.2.1`（2025-10-14）→ `0.2.2`（2025-10-22）→ **`0.3.0`（2026-12-09）**；中间若干 `-test` 版本均已 yank。即 **0.2.2 → 0.3.0 间隔约 14 个月**，不是高频小步发布，而是"长时间积累后一次大版本"。
- `gpui` 的 GitHub Releases **不是版本发布渠道**：`https://github.com/zed-industries/gpui/releases` 上只有 6 个 "GPUI Precompiled Metal/D3D11 Shaders" 制品发布；`/tags` 里版本 tag 只有 `v0.3.0`（另有 6 个 shader tag）。`RELEASING.md` 明确写道：合并 GPUI PR 只会部署文档，不会发布 crate；发版由 **Zed 仓库的 Actions `publish_gpui.yml`** 完成，创建 tag 而不是 GitHub Release。来源：`https://raw.githubusercontent.com/zed-industries/gpui/main/RELEASING.md`、`https://github.com/zed-industries/gpui/tags`、`https://github.com/zed-industries/gpui/releases`。
- 发版流程要求每个 breaking change 在 PR 里附 `release_notes/{breaking,added,changed,fixed}/` 片段；`RELEASING.md` 示例里下一个版本写作 `0.4.0 / 2027-01-15`（只是示例，不代表已排期）。说明 **breaking 是流程化、被预期的**，不是偶发。
- `gpui-component` 节奏完全不同：从 crates.io 版本序列看是 **每周一发版**——0.7.0（2026-09-28）、0.7.1（10-05）、0.7.3（10-12）、0.8.0（10-19）、0.8.1（10-26）、0.9.0（11-02）、0.9.1（11-09）、0.10.0（11-16）、0.11.0（11-23）、0.12.0（11-30）、0.13.0（12-07）、**1.0.0（12-14）**、**1.1.0（12-21）**。可见 1.0 是 gpui 0.3.0 发布（12-09）后的对齐版本，1.1.0 紧随其后。

### 1.3 0.2 → 0.3 的变化，`gpui_platform` 拆分意味着什么 【已核实 + 推断】

一手依据：对比 crates.io 上 `gpui 0.2.2` 与 `gpui 0.3.0` 的 `Cargo.toml.orig`/依赖列表/源码目录；`gpui.rs` 的 Installation、Versioning、Windows 文档；仓库根 `Cargo.toml`。

**已核实的结构变化：**

1. **`gpui` 本体变成平台无关的核心库。** 0.2.2 的 `gpui` 直接在 `[target.'cfg(...)'.dependencies]` 里带 `cocoa`/`core-text`/`metal`/`objc2`、`calloop`/`blade-graphics`/`x11rb`/`wayland-*`/`cosmic-text`、`windows 0.61`（启用 `Direct3D11`、`DirectWrite`、`Input_Ime` 等 40+ 特性）；0.3.0 的 `gpui` 依赖表只剩 89 条（含 dev/optional/target 特定，0.2.2 为 109 条），Windows 仅保留少量系统能力（`Win32_System_Power`、`RemoteDesktop`、`WindowsProgramming`、`UI_Shell` 等），不再含 D3D11/DirectWrite/IME 特性。
2. **平台后端拆成独立 crate**：`gpui_platform_windows`、`gpui_platform_macos`、`gpui_platform_linux`、`gpui_platform_ios`、`gpui_platform_apple`、`gpui_platform_web`；**渲染器也拆出**：`gpui_renderer_d3d11`、`gpui_renderer_wgpu`、仓库内 `gpui_renderer_metal`。仓库根 `Cargo.toml` 的 workspace 共 20 个成员（含 `gpui_macros`、`gpui_scheduler`、`gpui_shared_string`、`gpui_util`、`http_client`、`refineable`、`sum_tree`、`bench_metrics` 等）。来源：`https://raw.githubusercontent.com/zed-industries/gpui/main/Cargo.toml`。
3. **`gpui_platform` 是"选择当前目标平台后端"的便利 crate**：其 `src/gpui_platform.rs` 文档写明 "Convenience crate that re-exports GPUI's platform traits and the `current_platform` constructor so consumers don't need `#[cfg]` gating"；提供 `gpui_platform::application()`、`current_platform()`、`headless()`、`background_executor()`。在 Windows 上它依赖 `gpui_platform_windows` 并给 `gpui` 打开 `windows-manifest` 特性。来源：`gpui_platform-0.3.0/src/gpui_platform.rs`、`gpui_platform-0.3.0/Cargo.toml.orig`。
4. **应用接入方式因此改变**：Installation 文档要求 `cargo add gpui gpui_platform ...`，"用 `gpui_platform::application()` 启动独立应用"；Versioning 文档强调 **`gpui` 与 `gpui_platform` 必须成对升级**，"混用不兼容的 `gpui` 副本会在同一个 build 里出现两个不同的 `App` 类型，用 `cargo tree -d` 检查重复版本"。来源：`https://gpui.rs/docs/installation/`、`https://gpui.rs/docs/reference/versioning/`。
5. **Linux 渲染器由 blade 换为 wgpu**（`gpui_renderer_wgpu` 由 `gpui_platform` 在 `target_os = "linux"` 时作为可选依赖启用；`gpui_platform_linux` 默认带它）。macOS 继续用 Metal，Windows 继续用 D3D11。
6. **其他可核实的版本差**：workspace edition 升至 `2024`；`taffy` 0.9 → 0.16.1；`windows` 0.61 → 0.62；`resvg/usvg` 0.45 → 0.49；`gpui` 新增 `gpui_scheduler`、`gpui_shared_string`、`gpui_http_client` 等内部 crate；`gpui_platform`/`gpui_scheduler` 等为 0.3.0 当日新建 crate。

**含义（推断）：** 拆分是想把"UI 框架核心 / 平台集成 / 渲染后端"解耦，让平台后端和渲染器可以独立演进（例如 Linux 换 wgpu、社区可接自定义 platform），也方便独立发版。对 Imee 的直接含义是：**依赖坐标变复杂**（必须锁 `gpui` + `gpui_platform` 同一补丁版本，或改用 `gpui-kit` 这个 umbrella crate 来 pin），且 0.2→0.3 没有平滑升级路径（Cargo 语义：`0.2` 不兼容 `0.3.0`；`https://gpui.rs/docs/reference/versioning/`）。目前 gpui.rs 的 Release Notes / Migration Guide 页面**只展示 Unreleased 段**，0.2→0.3 的完整逐条迁移清单未在官网保留；上面的变化来自 manifest/源码对比，**不保证穷尽**。

**0.3.0 之后（Unreleased）的 breaking 量级 【已核实】**：`https://gpui.rs/docs/reference/release-notes/` 的 Unreleased / Breaking changes 已列出约 20+ 条，覆盖 `accesskit` 0.24→0.25、`ApplicationHandle`/`AsyncApp` 关闭语义、菜单模型重做、`BackgroundExecutor::timer`、截图/headless 返回 `BgraImage`、凭据 key、线程优先级、测试上下文 API、`ImageFormat` 不再 Copy、`FontFeatures`、`GroupStyle` 弃用、`HeadlessAppContext` 移除、`WindowParams::bounds` → `window_bounds`、`PlatformWindow::draw` 返回 `DrawOutcome` 等；对应 Migration Guide 也有 30+ 小节。**0.3.0 发布仅 13 天，下一版已在积累大量破坏性变更**——这是"跟踪最新版本"的真实成本。【官方声明：GPUI pre-1.0，releases can include breaking API changes；README、Versioning 页面】

### 1.4 许可证与 `NOASSERTION` 【已核实事实 + 推断原因】

- **crates.io 元数据**：`gpui`、`gpui_platform*`、`gpui_renderer*`、`gpui-component`、`gpui-base`、`gpui-kit`、`gpui-kit-assets` 全部声明 `Apache-2.0`（crates.io API）。`gpui 0.1.0`（2022，已 yank）当时是 MIT，现行版本均为 Apache-2.0。
- **仓库实际 LICENSE 文件**：`zed-industries/gpui` 根目录只有 **`LICENSE-APACHE`** 一个许可文件（根目录 25 项已逐项核对；没有 `LICENSE`、`LICENSE-GPL`、`LICENSE-MIT`、`NOTICE`）。文件正文是 Apache License 2.0 条款，但开头是 `Copyright 2022 - 2025 Zed Industries, Inc.`，且缺少标准模板的 `APPENDIX` 段（逐项检测：`Apache License`、`Version 2.0, January 2004`、`TERMS AND CONDITIONS FOR USE` 存在，`APPENDIX` 不存在）。来源：`https://raw.githubusercontent.com/zed-industries/gpui/main/LICENSE-APACHE`、`https://github.com/zed-industries/gpui`。
- **GitHub 侧栏许可证识别为 `NOASSERTION` / `Other`**（仓库页内嵌 JSON `"license":{"spdxId":"NOASSERTION","name":"Other"}`）；`longbridge/gpui-kit` 的 GitHub 侧栏同样是 `NOASSERTION` / `Other`（其 README 声明代码 Apache-2.0、文档散文 CC BY 4.0、`gpui-pre-*` 是上游快照、图标来自 Lucide 且有单独 `LICENSE-LUCIDE`）。
- **原因判断（推断）**：GitHub 的 licensee 检测依赖标准许可证文本的精确/近似匹配；gpui 把 Apache-2.0 文本改写为带自定义版权头、去掉 APPENDIX 的形式，导致自动识别失败。**这是元数据识别问题，不是许可证冲突**：README 徽章/正文、Cargo `license = "Apache-2.0"`、crates.io 字段、LICENSE-APACHE 正文四方一致指向 Apache-2.0。但仅凭本报告不能替代法务意见；若 Imee 采用，建议把 `LICENSE-APACHE` 原文纳入 `THIRD_PARTY_NOTICES.md`，并让法务确认该改写文本的效力。
- **其他许可注意点**：README 说明 bundled fonts 各有自己的许可证；SVG 示例 `dragon.svg` 为 CC BY-SA 3.0；`color.svg` 有 Lucide 声明。`gpui-kit` 文档散文 CC BY 4.0（复制/改编文档才触发署名；使用代码/事实不触发）。`gpui-kit-assets` 的 Lucide 图标有单独 `LICENSE-LUCIDE`（具体条款本轮未逐字核实）。

### 1.5 源码/依赖规模与构建要求

**实测源码规模（从 `static.crates.io` 下载 `.crate` 解包统计；§ 为 `.rs` 行数，含 crate 内测试/示例/注释，非 GitHub 语言统计）【已核实】**

| crate | `.rs` 文件数 | `.rs` 行数 | `.rs` 字节 | 整个 crate 包大小 |
|---|---:|---:|---:|---:|
| `gpui 0.3.0`（核心） | 152 | **116,156** | 4.2 MB | 9.0 MB |
| `gpui_platform 0.3.0` | 9 | 5,359 | 0.2 MB | 0.4 MB |
| `gpui_platform_windows 0.3.0` | 18 | **11,219** | 0.4 MB | 0.5 MB |
| `gpui_renderer_d3d11 0.3.0` | 5（另有 53.7 KB `shaders.hlsl`） | 2,835 | 0.1 MB | 0.3 MB |
| `gpui_renderer_wgpu 0.3.0` | 6 | 7,279 | 0.3 MB | 0.5 MB |
| `gpui-base 1.1.0` | 240 | **186,744** | 6.9 MB | 7.2 MB |
| `gpui-component 1.1.0` | 272 | **150,373** | 5.5 MB | 5.9 MB |
| `gpui-kit 1.1.0` | 72 | 32,017 | 1.2 MB | 1.5 MB |
| `gpui-kit-assets 1.1.0` | 9 | 570 | — | 1.0 MB（含大量 SVG 图标） |

对照：Imee 的 `crates/imee-gui/src/main.rs` 为 182,140 字节、3,923 行（`Measure-Object -Line`；按换行符计 3,978）；`crates/imee-ai-host/src/main.rs` 64,803 字节、1,486 行（按换行符 1,534），整个 `imee-ai-host` 7 个 `.rs` 合计 3,150 行（含 `clipboard.rs` 217、`context.rs` 400、`diagnostics.rs` 36、`hotkeys.rs` 188、`image_input.rs` 421、`provider.rs` 402）。**GPUI 核心 + Windows 后端 + D3D11 渲染器本身约 13 万行；要补齐表单控件再叠加 gpui-base + gpui-component 约 33.7 万行（两者含大量测试）。** 这些行数不等于编译进二进制的代码量，但足以说明依赖体量与编译时间量级（推断：首次全量编译"数分钟"级；gpui-kit 文档也自述 "The first build compiles all dependencies and takes a few minutes"，`https://gpui-kit.com/docs/getting-started`）。

**依赖数量（crates.io `/dependencies` 记录数，含 dev/optional/target 特定，不等于 Windows 实际编译数）【已核实】**：`gpui 0.3.0` 89 条（0.2.2 为 109 条）；`gpui_platform` 11 条；`gpui-component 1.1.0` 92 条（其中大量 tree-sitter/syntect 是 optional）；`gpui-kit 1.1.0` 24 条（多数 optional）。

值得注意的重量级依赖（`gpui 0.3.0` `Cargo.toml` + crates.io 依赖）【已核实】：
- `image 0.25` 默认启用 **bmp/dds/exr/ff/gif/hdr/ico/jpeg/png/pnm/qoi/rayon/tga/tiff/webp** 等一堆编解码器（0.3.0 依赖表如此；Unreleased 说明默认 `image` 特性仍在，可用 `Application::with_image_decoder` 替换或关默认特性，届时需要按文档配置）；Imee 目前只用 `image` 的 png/jpeg。
- `resvg` + `usvg` + `ttf-parser`（SVG 与文本转路径）、`taffy 0.16.1`（flexbox/grid/block 布局）、`lyon_path` + `tiny-skia-path`（矢量路径）、`icu_segmenter`（分词）、`accesskit 0.24`、`http_client`、`schemars`、`regex`、`jiff`、`uuid`、`parking_lot`、`futures` 等。
- **没有 vendored crates**：仓库没有把第三方源码整包塞进 `vendor/`；而是 20 个内部 workspace crate + 依赖 crates.io 与少量 Zed fork 的 git 依赖（根 `Cargo.toml` 中 `font-kit` 指向 `github.com/zed-industries/font-kit`、`wasm_thread` 指向 fork；README 另列可选 `[patch.crates-io]`：`calloop`、`khronos-egl`、`windows-capture`、`wasm_thread`）。对 Windows 桌面应用：不启用 `screen-capture` 时不需要 `windows-capture` patch；`font-kit` 在 Windows "has no effect"（Windows 文档）。【已核实】

**构建要求（Windows）【已核实】**
- 官方 Windows 平台文档 `https://gpui.rs/docs/platforms/windows/`：
  - 安装 **MSVC C++ 构建工具 + Windows 10/11 SDK**（Visual Studio Installer 选 "Desktop development with C++" 或 Build Tools；命令 `vs_BuildTools.exe --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended`）。
  - 安装/更新 **stable Rust**，目标为 `x86_64-pc-windows-msvc` 或 `aarch64-pc-windows-msvc`；用 Developer PowerShell / Native Tools Command Prompt，确认 `where.exe link.exe` 指向 Visual Studio/Build Tools，而非 Git/MSYS；文档明确"不覆盖 GNU 工具链"。
  - **不需要 nightly** 用于 Windows 桌面（Installation 文档：`rustup update stable && rustup default stable`；`rust-toolchain.toml` 固定 stable `1.100.0`，profile minimal + rustfmt/clippy；仅 wasm 的 `multithreaded` 特性注释说需要 nightly + cross-origin-isolated 页面）。
  - `gpui_platform` 在 Windows 上**不需额外 features**："Use gpui_platform without extra features for Win32 windows, Direct3D 11 graphics, and DirectWrite text. font-kit has no effect on Windows."
  - 运行需支持 **Direct3D 11** 的 GPU/驱动。
  - **着色器**：原生 `--release` 构建使用 Windows SDK 的 `fxc.exe` 把 HLSL 编译并嵌入；可用 `GPUI_FXC_PATH` 指定路径。文档称"默认 debug 构建在构建期不使用 fxc.exe"；但 **0.3.0 发布包 `gpui_renderer_d3d11/build.rs` 实际在 Windows 主机上 debug 也会调用 fxc.exe（`/Od /Zi`），release 用 `/O3`**；从非 Windows 主机交叉编译时需 `GPUI_SHADERS_DIR` 提供 `.cso`，release 交叉编译没有会直接 panic，debug 交叉编译写占位空 shader（生成的二进制无法创建 D3D11 renderer）。这是 **文档与 0.3.0 crate 源码的已知不一致**，以 crate 源码为准做 CI 预算。来源：`gpui_renderer_d3d11-0.3.0/build.rs`（`https://static.crates.io/crates/gpui_renderer_d3d11/gpui_renderer_d3d11-0.3.0.crate`）。
- 对 Imee 的含义【推断】：现有 Rust MSVC workspace 已有 `link.exe`；GPUI 额外要求 **fxc.exe（Windows SDK 组件）** 与 release 构建的 HLSL 编译步骤。如果 CI/打包机装的是精简 Build Tools 或 MinGW/GNU 工具链，需要补装；这是可解决的工程项，不是阻塞项，但会改 `build.cmd`/CI 文档，且交叉编译/签名流水线要验证。

---

## 2. Windows 后端、维护者与已知问题

### 2.1 Windows 后端实现与渲染路径 【已核实】

- 官方口径（Windows 文档、README）：**Win32 窗口 + Direct3D 11 图形 + DirectWrite 文本**；README 写 "Draws directly on each platform's graphics API (`Metal`, `DirectX 11`, `wgpu`, WebAssembly) at 120fps"。
- **`wgpu` 在 Windows 上不是默认/受支持的平台选项**：`gpui_platform_windows 0.3.0` 的 `[features] default = ["gpui/default", "d3d11"]`，`d3d11 = ["dep:gpui_renderer_d3d11"]`；其 `src/graphics.rs` 在启用 `d3d11` 时固定 `pub(crate) use gpui_renderer_d3d11::{D3D11Renderer as GraphicsRenderer, ...}`，禁用时窗口创建返回错误 `"Windows windowing requires the d3d11 feature"`。`gpui_platform` 的可选 `gpui_renderer_wgpu` 依赖只挂在 `cfg(target_os = "linux")`。`gpui_renderer_wgpu` crate 本身在非 Linux 目标也会拉 `wgpu` 默认特性且有 shader 文件，但 0.3.0 没有通过 `gpui_platform`/`gpui_platform_windows` 暴露 Windows 的 wgpu 选择路径。**结论：README 的 "wgpu" 指 Linux 等目标；Windows 默认且事实上只走 DX11/DirectComposition。** 来源：`gpui_platform_windows-0.3.0/Cargo.toml.orig`、`src/graphics.rs`；`gpui_platform-0.3.0/Cargo.toml.orig`；`gpui_renderer_wgpu-0.3.0/Cargo.toml.orig`。
- **D3D11 渲染器**：`gpui_renderer_d3d11` 启用 `Win32_Graphics_Direct3D`、`Direct3D11`、`DirectComposition`、`Dxgi_Common`，构建期用 `fxc` 编译 `shaders.hlsl`（8 个 shader module × vs/ps，profile `vs_4_1`/`ps_4_1`）；`graphics.rs` 中 `WS_EX_NOREDIRECTIONBITMAP` 与 `uses_direct_composition()` 说明使用 DirectComposition swapchain（issue #221 也描述 "first DirectX frame is presented via DirectComposition swapchain (`CreateSwapChainForComposition`)"）。VSync 由后端 `vsync.rs` 管理（`VsyncWindows::request_frames` 在每个 `DwmFlush` 后调用 `RedrawWindow(RDW_INVALIDATE)`，见 #740）。
- **DirectWrite 文本**：`gpui_platform_windows/src/direct_write.rs`（约 173 处 DWrite/DirectWrite 关键字命中；含 `IDWriteTextFormat`、`DWRITE_GLYPH_IMAGE_FORMATS_PNG` 等）、`direct_write::FontRenderingParams` 被渲染器使用；后端还包含 `direct_manipulation.rs`、`vsync.rs`、`clipboard.rs`、`dialog.rs`、`system_notifications.rs`、`system_settings.rs`、`destination_list.rs`。
- **IME**：走 Win32 IMM32（`Win32_UI_Input_Ime`）：`WM_IME_STARTCOMPOSITION` / `WM_IME_COMPOSITION`、`ImmSetCompositionWindow`、`ImmSetCandidateWindow`、`ImmAssociateContextEx`、`ImmNotifyIME`。详见 §3.2。本 crate 中未见 TSF/ITf 文本服务实现（不排除 Zed 其他层有 TSF 相关逻辑；#118 标题提到 TSF，未深究）。

### 2.2 谁在维护 【已核实 + 推断】

- 仓库归属 **Zed Industries**（`github.com/zed-industries/gpui`，org `zed-industries`，2022-06-20 创建）；README："GPUI is the work of the team at Zed alongside everyone in the community who has contributed code, platform fixes, bug reports, and ecosystem crates."；发布由 Zed 仓库 Actions 的 `publish_gpui.yml` 执行（`RELEASING.md`）；issue 标签使用 `platform:windows`、`area:controls/ime`、`meta:moved_from_zed`。**推断**：Windows 后端由 Zed 团队主导 + 社区贡献，很多 Windows issue 是从 Zed 主仓库迁来的（#1–#2xx 大量 `meta:moved_from_zed`，迁移发生在 2026-12 初）；具体 Windows 后端 owner/CODEOWNERS 本轮未核实。`gpui-component/gpui-kit` 由 **Longbridge（长桥）** 维护（`github.com/longbridge/gpui-kit`，README 称其支撑商业桌面应用 Longbridge Pro，属官方声明，未独立验证）。
- 维护活跃度的直接证据：Windows 相关 issue 在 2026-12-17～12-20 仍在密集提交与关闭（如 #877 12-20 新开、#272 12-09 当天修、#740 12-17 开 12-18 关、#826 12-18 新开），说明后端有人在修；但 open 的高影响问题也真实存在。

### 2.3 Zed 的 Windows 版是否已正式发布 【已核实】

- **是。** `https://zed.dev/windows` 官方页面标题 "Zed on Windows / Zed for Windows — It's here—fast, native, and ready for your team."，并列出 "WSL & Remoting"、"Full Extension Parity" 等卖点；`https://zed.dev/download` 提供 macOS/Windows/Linux 平台选择。
- `https://github.com/zed-industries/zed/releases`（访问 2026-12-22）列出稳定 tag：`v1.34.0-pre`、`v1.33.0`、`v1.33.0-pre`、`v1.32.0`、`v1.31.0`、`v1.30.2`、`v1.29.3` 等；稳定版发布说明含大量 "Windows" 修复条目（例如 Windows 窗口边框/间距、Windows 下 devcontainer、Git Bash 等）。`https://zed.dev/stable-releases.rss` 的频道日期为 **2026-12-20**，本期说明为当周稳定版更新。
- 旁证：issue #260（2026-12-08）报告者环境写明 "Zed 1.31.0 (official Windows build, default install to `%LOCALAPPDATA%\Programs\Zed`), Windows 10 Pro 22H2"。
- 结论：Zed on Windows 已正式稳定发布并持续发版（不是 beta/预览）；GPUI 的 Windows 后端因此有真实生产负载，但距离"成熟无重大缺陷"仍有差距（见下表）。

### 2.4 已知 Windows 问题实例（来自 `repo:zed-industries/gpui is:issue` 搜索 + 各 issue 正文，访问 2026-12-22）【已核实】

> 说明：gpui 仓库现有 **252 个 open issues、129 个 open PRs**（仓库页导航计数，2026-12-22）。以下 issue 编号均为 `https://github.com/zed-industries/gpui/issues/<编号>`；`meta:moved_from_zed` 表示由 Zed 主仓库迁移而来，创建日期是原报告日期。

**A. Windows 输入法 / 中文 / CJK（与 Imee 用户场景最相关）**

| 编号 | 状态 | 创建 / 关闭 | 标题与要点 |
|---|---|---|---|
| **#218** | **open** | 2026-11-19 / — | *Windows: no way to cancel an active IME composition when an input loses focus (`PlatformWindow::cancel_ime`)*。同一窗口内焦点从文本输入移到别处（或失焦）时，正在进行的 IME 组合不会结束：下划线 preedit 与候选窗留在旧输入框，重新聚焦也不清除；`PlatformWindow` 没有取消组合的 API。标签 `platform:windows area:controls/ime area:api`。 |
| **#165** | **open** | 2026-09-28 / — | *IME candidate window is misplaced relative to the composition text (overlaps it in the terminal)*。Windows 11 + Microsoft 日文 IME（预测输入开启），终端输入行贴近屏幕底部时候选窗翻到上方，底边压住组合文本；报告者指出根因是 Windows 上只给 IME 一个点（`CFS_CANDIDATEPOS`）而非完整矩形。标签 `platform:windows area:controls/ime`。 |
| **#135** | **open** | 2026-08-17 / — | *Pending multi-stroke keybindings (`Ctrl+K`) are intercepted by IME*。Windows 上启用 IME（**明确举例 Rime/Weasel 中文模式**）时，多段快捷键 `Ctrl+K M` 的第二个键被 IME 吞掉。标签 `platform:windows area:controls/keybinds area:controls/ime`。对 Rime 系输入法用户是直接命中。 |
| **#118** | **open** | 2026-06-20 / — | *TSF GetTextExt returns caret-like rectangle for full active composition range*。Windows IME 相关，涉及 TSG/GetTextExt 返回范围；本轮未读正文细节（仅标题与标签 `platform:windows area:controls/ime`）。 |
| #253 | closed | 2026-06-12 / **2026-12-11** | *Text shifts vertically when using Chinese IME on Windows*。Windows 11 + Zed 1.6.3 + 中文 IME 输入汉字时文本垂直跳动；已关闭（说明已修/已处理，具体修复版本未核实）。标签含 `area:text area:controls/ime`。 |
| #151 | closed | 2026-09-17 / **2026-12-13** | *gpui: examples/input.rs misplaces the IME composition selection; copy can then panic*。官方 919 行输入示例 `TextInput::replace_and_mark_text_in_range` 把 IME 组合选区算错（Windows 后端会把组合串内 caret 传进来），随后 copy 可能 panic；报告者说"很多应用把它当文本框起点，bug 会扩散"。已关闭，但说明**自己照抄示例写输入框风险高**。 |

**B. Windows 稳定性 / 性能 / 焦点 / 图形 / 无障碍**

| 编号 | 状态 | 日期 | 要点 |
|---|---|---|---|
| #260 | **open** | 2026-12-08 | *[GPUI Windows] Opening a Zed window can foreground an unrelated application's window*。启动/新建 Zed 窗口可能让无关应用（报告例：企业微信托盘主窗）变可见并停留。`platform:windows area:windowing`。**与"不抢焦点"诉求直接冲突的实例。** |
| #826 | **open** | 2026-12-18 | *Windows: UI Automation Invoke does not reach on_a11y_action or on_click (Action::Click never handled)*。UIA Invoke 对客户端报成功但 handler 不执行；环境 `gpui 0.3.0 + gpui_platform_windows 0.3.0 + accesskit_windows 0.35.3 (via gpui-kit 1.0.0)`，Windows 11 build 26300；`impact:high`。 |
| #85 | closed | 2025-10-24 / 2026-12-09 | *Windows: Screen reader accessibility missing completely*（JAWS/NVDA 无反馈，13 条评论）。已关闭，说明 Windows 无障碍从"完全缺失"到"有 AccessKit 接入"阶段性推进，但 #826 显示仍有高影响缺口。 |
| #110 | **open** | 2026-05-10 | *(gpui) Windows DirectX glyph atlas performs per-glyph UpdateSubresource calls causing large Private Bytes growth*。报告者：Windows ARM64（Surface Laptop 7，Adreno X1-85）、GPUI 0.2.2；空 GPUI shell 基线约 60 MB，绘制文本后 DirectX 路径增加约 150 MB；空启动屏稳定在约 216 MiB Private Bytes / 202 MiB Working Set。属用户测量，非官方基准。`area:graphics area:performance`。 |
| #877 | **open** | 2026-12-20 | *gpui_platform_windows: avoid recreating DirectWrite text formats*。每行 layout 都新建 `IDWriteTextFormat`，滚动文本热路径重复创建；提议按 `(FontId, font_size_bits)` 缓存。报告者给出特定应用 320 Hz 门限下 p50 3.11–3.12 ms 的数据（该数据是该应用启用缓存后的，不是通用基准）。`area:text area:performance`。 |
| #515 | **open** | 2026-12-11 | *Windows: each Application lifecycle leaks threads/handles/memory*。GPUI 0.2.2；最小复现（空 root、debug）五次 `Application::new().run()` 后 Private Bytes `162→218→277→335→390 MB`（约 +55–59 MB/周期），drop 后不归还；在"每次窗口会话新建 Application 的托盘式应用"中也观察到。**提示：若用 GPUI，AI 面板必须复用单一 Application，不能每次显示重建。** |
| #740 | closed | 2026-12-17 / 2026-12-18 | *Windows: a visible idle window is still invalidated on every vblank (backend doesn't implement `frame_waker`)*。可见空闲窗口每个 vblank 仍收到 `WM_PAINT`（`VsyncWindows::request_frames` → `RedrawWindow(RD_INVALIDATE)`），很快被关闭修复。 |
| #191 | closed | 2026-10-27 | *Windows: a minimized GPUI window keeps redrawing on every vsync (~3% of a core)*。已关闭。 |
| #193 | closed | 2026-11-01 / 2026-12-09 | *Windows: process never exits after the last window is removed; main thread blocked in `Rc<AppCell>::drop_slow` → `Mutex::lock_contended`*。报告环境为 **gpui-pre 0.3.10 + gpui-pre-windows 0.3.10（经 gpui-kit 0.8.1）**、Windows 11、Rust 1.99.1、release thin LTO；偶发。已关闭。 |
| #272 | closed | 2026-12-09 当天 | *Windows: DirectWrite index out of bounds (index 2147483647) panic*。`direct_write.rs` 用 `i32::MAX` 索引 panic；当天关闭。 |
| #217 | closed | 2026-11-18（12-09 迁入） | *gpui (Windows): `RefCell already borrowed` panic when WM_POWERBROADCAST is delivered during a COM call inside an app*。 |
| #221 | **open** | 2026-11-21 | *GPUI (Windows): Acrylic blur broken on Windows 11 (DirectComposition cancellation) and teardown race on window close*。`WindowBackgroundAppearance::Blurred` 首帧后模糊消失；关窗存在 teardown race。 |
| #866 | **open** | 2026-12-19 | *Windows 10: a Mica background leaves the window black*。低于 build 22621 时 `MicaBackdrop`/`MicaAltBackdrop` 窗口全黑。 |
| #865 | **open** | 2026-12-19 | *Windows: clicking a button in a custom title bar starts a window move instead of a click*。自定义标题栏（`appears_transparent`）按钮点击被当成拖窗。 |
| #420 | **open** | 2026-12-12 | *gpui_platform_windows: Variable fonts draw only their named instances*。可变字体只按命名实例绘制。 |
| #595 / #597 / #580 | open / open / open | 2026-12-15 | 多显示器/最大化窗口位置类：`Window::display()` 跨屏后过期；全屏恢复时若原显示器断开可能跑到屏外；`WindowBounds::Maximized` 从 Explorer 启动时未最大化。 |
| #375 | **open** | 2026-12-11 | *Linux (wgpu): Allow releasing shared WgpuContext when all windows are closed for tray/background apps*。Linux 问题，但标题直接说明 GPUI 对"托盘/后台应用"的生命周期支持仍是缺口（Windows 无托盘 API，见 §4.2）。 |

**C. 其他平台 IME（仅作对照，非 Windows）**：#63 macOS IME 模式切换快捷键失效（open，2025-01-14，10 评论）、#186 macOS 中文 IME ASCII 模式下 Option-only 快捷键不触发（open）、#160 macOS Google 日文输入崩溃（open）、#134 macOS 非激活面板中 IME 组合失败（open，"IME composition fails in nonactivating panels"——macOS 特定问题，Windows 无对应能力）、#47 Linux 非拉丁布局快捷键（open，61 评论）、#124/#220 X11/Wayland IME 问题（open）。**没有查到 Windows 上专门的 CJK 字体回退 open issue**（只查到 #164/#111 等 macOS/Linux 或通用问题；#253 中文 IME 垂直跳动已关闭）；但这不等于 Windows CJK 回退无问题，仅说明本轮搜索未命中。

**D. 非 Windows 的正面信号**：#375 之外，核心有 `#[gpui::test]`、headless 渲染测试；`gpui-base` 源码内有 2,315 处 `#[test]`/`#[gpui::test]` 属性；但**这些测试大多是逻辑/组件/headless 层，不能代替真实 Windows + 真实中文 IME 的端到端验证**（推断）。

---

## 3. 文本编辑、IME 与迁移（egui → GPUI）

### 3.1 GPUI 输入模型 【已核实】

- **核心 gpui 不提供开箱即用的文本框控件**。`src/elements/` 只有 `anchored, animation, canvas, container_query, deferred, div, image_cache, img, list, mod, surface, svg, text, uniform_list` 这些元素/基础件；没有 `TextEdit`/`Input`/`Button`。
- 核心只定义输入协议：`EntityInputHandler` trait + `InputHandler`（平台侧）+ `ElementInputHandler<V>`；视图在 paint 时调用 `window.handle_input(...)` 注册 handler。`src/input.rs` 中 `EntityInputHandler` 的方法包括：`text_for_range`、`selected_text_range`、`marked_text_range`、`unmark_text`、`paste(&mut self, item: ClipboardItem, ...)`（默认实现只取 `item.text()` 并调用 `replace_text_in_range`）、`replace_text_in_range`、`replace_and_mark_text_in_range`、`bounds_for_range`、`selection_bounds_for_range`、`character_index_for_point`、`set_selected_text_range`、`text_length_utf16`、`accepts_text_input`、`text_input_configuration`、`text_input_editable_range`。来源：`gpui-0.3.0/src/input.rs`（919 行的官方示例 `examples/input.rs` 就是一个完整手写 `TextInput` 实现 `EntityInputHandler`，含 `marked_range`、选区、copy/cut/paste、backspace/delete/left/right/shift-left/shift-right/home/end 等 KeyBinding；**它是示例而非可复用组件**）。`https://gpui.rs/docs/examples/` 对 `input` 示例的描述是 "implement text editing, selection, and clipboard actions"。
- **IME preedit 在协议层是一等公民**：`replace_and_mark_text_in_range(range, new_text, new_selected_range)` 承载"被标记的临时文本（preedit）+ 组合内选区"；`marked_text_range`/`unmark_text` 管理下划线范围；`bounds_for_range` 提供光标位置给系统候选窗定位；`text_for_range`/`selected_text_range` 供系统查询上下文。框架本身不画 preedit 下划线——由视图根据 marked range 自绘（示例里 `marked_range` 用于不同颜色/下划线 style）。
- **多行文本**：核心无内置多行控件；协议层与换行无关，需自绘/自行处理 Enter、软换行、滚动、选区。生产可用实现见 §3.4 的 `gpui-base` `Textarea`/`Editor`。
- **快捷键**：核心有 `KeyBinding`、`actions!`、`Keymap`、`on_action`、`on_key_down`、`on_click`、焦点系统（`Focusable`/`FocusHandle`/`tab_stop`），可绑定 `ctrl-enter`、`ctrl-v`、`escape` 等；示例 `examples/input.rs` 已绑定 `cmd-v`/`cmd-c`/`cmd-x`（GPUI 的 `cmd` 在 Windows 映射为 Ctrl，具体映射未逐条核实）。**推断**：Ctrl+Enter 提交、Esc 取消、Ctrl+V 粘贴在技术上完全可行；但 Ctrl+V 需决定是走平台 `paste`（`InputHandler::paste` 收到 `ClipboardItem`，图片粘贴才能拿到 `ClipboardEntry::Image`）还是走 keybinding，二者混用容易重复粘贴或拿不到图片——需要按 gpui-base/gpui-component 的 `on_paste`/`InputEvent` 设计接入，不能照搬 egui 的 `consume_key`。

### 3.2 Windows 后端 IME 实现（0.3.0 源码）【已核实】

来源：`gpui_platform_windows-0.3.0/src/events.rs`（行号为 0.3.0 发布包；GitHub 对应 `crates/gpui_platform_windows/src/events.rs`）。

- 消息分发：`WM_IME_STARTCOMPOSITION => handle_ime_position(handle)`（取 `selected_text_range` + `bounds_for_range` 算物理像素 caret，`ImmSetCompositionWindow(CFS_POINT)` + `ImmSetCandidateWindow(CFS_CANDIDATEPOS)`）；`WM_IME_COMPOSITION => handle_ime_composition(handle, lparam)`；`WM_CHAR => replace_text_in_range(None, &input)`；`WM_INPUTLANGCHANGE`、`WM_SETTINGCHANGE` 也有处理。
- 组合处理 `handle_ime_composition_inner`：`lparam == 0`（日文 IME 可能发）→ `replace_text_in_range(None, "")`；`GCS_RESULTSTR` → 取结果串 `replace_text_in_range(None, result)`；`GCS_COMPSTR` → 取组合串，若带 `GCS_CURSORPOS` 则读取组合内光标位置（`retrieve_composition_cursor_position`/`should_use_ime_cursor_position`，否则用串长），调用 `replace_and_mark_text_in_range(None, &comp_string, caret_pos)`；`GCS_RESULTSTR | GCS_COMPSTR` 任一存在即返回 `Some(0)` 表示已处理。
- 启用/禁用：`update_ime_enabled` 根据 `input_handler.query_accepts_text_input()` 调用 `ImmAssociateContextEx(handle, HIMC::default(), IACE_DEFAULT)` 或 `0`；禁用时若焦点在本窗口先 `ImmNotifyIME(NI_COMPOSITIONSTR, CPS_COMPLETE, 0)`，并注释"IME context 是 per-thread 的，不检查会把另一个窗口的组合作废"。**但这是"输入框不再接受文本"路径；焦点在窗口内转移到另一个输入框时没有 cancel composition 的公开 API → #218。**
- **局限**：使用传统 IMM32 消息与单点定位（`CFS_POINT`/`CFS_CANDIDATEPOS`），未使用 TSF 的完整范围矩形（与 #165 报告吻合）；没有应用自绘候选窗（正好符合"输入法自己的候选窗由 IME 自己画"的架构）；对 Rime 等第三方 IME 的兼容性问题集中在"快捷键被 IME 拦截"（#135）与候选窗定位/失焦取消（#165/#218）。
- **对 Imee 的意义（推断）**：Imee 自己的候选窗/语音浮窗是独立 Win32+GDI 进程，不依赖 GPUI 的 IME 路径；但 **用户在 Imee 的设置搜索框、AI 面板提示词输入框里打字时，走的是 GPUI 的 IME 路径**，会直接暴露在上述 open issue 下，且 Imee 用户高度集中使用 Rime/万象——#135 的复现条件就是 Rime/Weasel。若做 PoC，必须把"微软拼音 + Rime/Weasel 中文模式"作为硬验收场景。

### 3.3 与 egui `TextEdit` 的迁移对比 【已核实局部 + 推断】

| 能力 | 当前 egui（0.31） | GPUI 核心 | GPUI + gpui-base/gpui-component |
|---|---|---|---|
| 文本缓冲所有权 | `&mut String` 直接给 `TextEdit::multiline`（Imee `ai-host/src/main.rs:1146` 即 `egui::TextEdit::multiline(&mut self.context_text)`） | 无控件 | `Entity<TextareaState>`/`Entity<InputState>` 持有内部状态（gpui-base `InputBaseState<TextareaMode>` 等，`input/textarea/mod.rs`、`input/input/mod.rs`）；通过 state API 读写与订阅变更，**不能直接拿 `&mut String`**。精确的 `value/set_value/placeholder` 方法与事件枚举本轮未逐项核实（待查）。 |
| 中文 IME / preedit | eframe/winit 负责 IME，`TextEdit` 内建 IME 处理（实际质量未在本轮实测） | 仅协议（`EntityInputHandler`）与 Windows IMM32 后端；无现成控件 | gpui-base 的 `src/input/base/state.rs` 中实现 `EntityInputHandler`（相关符号命中 290 处），有 marked text、光标闪烁、选区、撤销、mask、拼写、inline token、无障碍文本、触摸选区等；gpui-component 的 `Input`/`Textarea`/`Editor` 封装样式与交互；但 Windows 端仍受 §2.4 IME open issues 约束。 |
| 多行 | `TextEdit::multiline` | 需自写 | `Textarea`（`gpui-base`、`gpui-component::input::textarea`）；`Editor` 面向代码编辑（LSP、tree-sitter、软化换行、诊断等，可选且重）。 |
| 选区/光标/编辑快捷键 | egui 内建（复制、粘贴、撤销、全选、方向键等） | 示例手写 | gpui-base 内建：undo_manager、selection、movement、rope、word/line 级移动、双击/三击选择、拖选、触摸选区；`Input`/`Textarea` 的 context menu/copy/paste。 |
| 剪贴板图片粘贴 | 自研 Win32 剪贴板读取（`imee-ai-host/src/clipboard.rs`：`OpenClipboard/EnumClipboardFormats/GetClipboardData` 等） | **核心原生支持图片剪贴板**：`ClipboardEntry::{String(ClipboardString), Image(Image), ExternalPaths}`；`ClipboardItem`（`gpui-0.3.0/src/platform.rs:3332-3430`）；`App::read_from_clipboard` / `read_from_clipboard_async`；Windows 后端 `clipboard.rs` 注册 `PNG` 格式并处理 `CF_DIB`、`CF_HDROP`、`CF_UNICODETEXT`，`ImageFormat::Png` 等；`EntityInputHandler::paste` 默认只处理文本，图片需在自定义 `paste`/`on_paste` 中取 `ClipboardEntry::Image`。可继续保留现有 Win32 clipboard 代码（推断两者可共存，未实测）。 | 同左；gpui-component `Input`/`Textarea` 提供 `on_paste` 钩子（`gpui-component/src/input/textarea.rs:163`、`input.rs:542`），但默认粘贴行为是否会把图片交给自定义逻辑需 PoC 验证。 |
| 后台 HTTP / 流式更新 | `ureq` 阻塞请求 + 线程/channel + `ctx.request_repaint()`/`request_repaint_after`（`ai-host/src/main.rs:197-198`、`imee-gui` 也有 `ctx.request_repaint_after`） | 有 `BackgroundExecutor`（`gpui_scheduler`）、`cx.spawn`/`background_executor().spawn`、`cx.notify()`；阻塞 `ureq` 需放到后台线程/dedicated executor，再回主线程更新 Entity（推断标准做法；具体 API 名未在本轮深挖）。 | 同左。需把 `wake_ctx.request_repaint()` 模式改为 Entity/`cx.notify()`；egui 的"每帧轮询 channel"可保留但需在 GPUI 的上下文中调用 `cx.notify()` 触发重绘。 |
| 原生文本提交（WM_COPYDATA）、全局热键（RegisterHotKey）、截图/选区捕获 | 独立 Win32 线程/消息循环（`hotkeys.rs:12` 使用 `RegisterHotKey/UnregisterHotKey`；`clipboard.rs` 枚举格式；`main.rs` 里 `SetForegroundWindow` 等） | 与 UI 框架无关，理论上保留；但 GPUI 接管主线程事件循环后，需确认全局热键线程、`WM_COPYDATA` 接收窗口、`SetForegroundWindow`/显示面板的跨线程协作方式。 | 推断：可保留现有模块，桥接成本中等；需 PoC 验证热键唤醒/隐藏显示/AI 面板定位。 |
| 字体/主题 | `egui::FontDefinitions`/`FontData` 加载预览字体与自定义字体（`imee-gui` `ui_font_definitions`/`install_fonts`/`install_preview_font`，`ctx.set_fonts`）+ 自定义色板（BG/CARD/NAVY/ACCENT… 17 个常量） | `TextStyle`/`Font`/`FontWeight`/`FontFamily`、`Window::add_fonts`?、系统字体由 DirectWrite 枚举与回退；自绘主题用 `Styled` 方法链 | gpui-component 提供 Theme token/预设主题（官方比较页称 38 套：36 variants + Light/Dark，属官方声明）；Imee 的暖色纸感主题需整体重写为 GPUI 样式（无自动转换）。 |
| 文件对话框 | `rfd::FileDialog::new` 3 处（`imee-gui`） | 核心有原生路径提示（`prompt_for_paths`/`prompt_for_new_path` 等，Windows `dialog.rs` 为原生实现）；**`rfd 0.15` 可继续保留**（独立 Win32 对话框库，不依赖 egui；推断与 GPUI 共存无冲突，未实测） | 同左。 |

**迁移要点（推断）：**
1. egui 的 `self.context_text: String` 与 `TextEdit` 紧耦合；GPUI 需改为 `Entity<TextareaState>` + 事件订阅（`InputEvent::Change` 之类，名称待核实），`edit_text_in_place`/`apply_native_edit`/`recapture_selection` 等对缓冲/光标直接操作逻辑要重写为 state API。
2. AI 面板的图片附件预览当前用 `egui::TextureHandle`/`ColorImage`/`Image`；GPUI 用 `img(...)`/`Image`/`ImageSource` 或自绘，需把 `image::RgbaImage` 转成 GPUI 图像来源（推断可用 `Image::from_bytes`/asset 或自定义 paint；本轮未核实具体 API）。
3. 快捷键：Ctrl+Enter 提交、Esc 取消、Ctrl+V 文本/图片粘贴都可实现，但需按 GPUI 的 action/keybinding + `InputHandler::paste` 双通道重新设计；egui 的 `consume_key` 逻辑不能平移。
4. 文本提交给外部应用（WM_COPYDATA）与全局热键不随 GUI 框架变化，继续用 Win32 模块；迁移时要重新理顺主线程消息循环与面板显示/隐藏（尤其不能每次显示重建 `Application`，见 #515）。

---

## 4. 控件、组件与生态

### 4.1 gpui 核心自带什么 【已核实】

- **核心控件 = 0**：没有内置 Button / Checkbox / Slider / ComboBox / TextEdit / 文件选择器控件 / 菜单组件 / 托盘。只有：
  - 元素与布局：`div`、`text!`、`Styled`/`ParentElement`、`img`、`svg`、`canvas`（自绘）、`anchored`、`deferred`、`list`、`uniform_list`、`animation`、`surface`、`img` 等；
  - 交互与状态：`Entity`/`Context`/`Render`、`on_click`/`on_mouse_down`/hover/active/focus、`Focusable`/`tab_stop`、`KeyBinding`/`actions!`/`on_action`、拖拽、滚动区域（自定义）、`AccessKit`（`role`、`aria_label`、`on_a11y_action`）、测试框架；
  - 窗口能力：`WindowOptions`（见 §4.2）、应用菜单 `set_menus`（`examples/set_menus.rs`；Unreleased 正在把菜单重做为 `Menu`/`MenuItem`/`OsMenu` 并由 `App` 持有）、系统通知（`examples/system_notifications.rs`，Windows `system_notifications.rs`）、原生路径对话框（`dialog.rs`）；
  - 自动补全/浮层：`anchored`、`examples/popover.rs` 可在窗口内做浮层；原生带锚点弹窗 `WindowKind::AnchoredPopup` 在 **Windows 上未实现**（见 §4.2）。
- 即：核心更像"Tailwind + React 式声明视图 + GPU 渲染"，控件层留给应用或 gpui-component。如果只用核心 gpui 重写 Imee，Button/Checkbox/Slider/ComboBox/TextEdit 全都要自己实现——工作量远大于重写页面本身；**实际选型必须连同 gpui-component 一起评估**。

### 4.2 窗口、无激活浮窗、自定义标题栏、菜单/托盘/通知/全局热键 【已核实】

来源：`gpui-0.3.0/src/platform.rs`（`WindowOptions` 2827–2914、`WindowKind` 3065–3094、`TitlebarOptions` 3051–3063、`WindowBackgroundAppearance` 3125–3147）、`gpui_platform_windows-0.3.0/src/window.rs`（`WindowsWindow::new` 446–605、`activate` 835–887）、`events.rs`。

- **`WindowOptions` 字段**：`window_bounds`、`titlebar`（`title`、`appears_transparent`——隐藏系统标题栏以自绘，**macOS 与 Windows 支持**、`traffic_light_position`）、`focus`、`show`、`kind`、`is_movable`、`app_owns_titlebar_drag`（仅 macOS）、`inactive_frame_interval`/`low_power_frame_interval`/`thermal_frame_interval`、`is_resizable`、`is_minimizable`、`display_id`、`window_background`（`Opaque`/`Transparent`/`Blurred`/`MicaBackdrop`/`MicaAltBackdrop`）、`app_id`、`window_min_size`、`window_decorations`（X11/Wayland）、`icon`（X11 only）、`tabbing_identifier`（macOS）、`use_display_p3`（macOS）。**没有 `owner`、`no_activate`、`skip_taskbar`、`click_through`、`always_on_top`（普通窗口）等字段。**
- **`WindowKind`**：`Normal`、`PopUp`（"appears above all other windows, usually alerts/popups, use sparingly"）、`AnchoredPopup(PopupOptions)`（原生父窗口锚定弹出层，用于菜单/下拉/右键菜单/tooltip；不支持的原生平台返回 `PopupNotSupportedError`）、`Floating`、`LayerShell`（Linux）、`Dialog`（模态子窗）。
- **Windows 后端实现细节**：
  - `PopUp` → `WS_EX_TOOLWINDOW | WS_EX_TOPMOST`，`WINDOW_STYLE(0)`（无边框，不出现在任务栏/Alt-Tab）；`Normal` → `WS_EX_APPWINDOW` + `WS_SYSMENU`/`WS_THICKFRAME` 等；`Dialog` → `WS_POPUP | WS_CAPTION | WS_EX_DLGMODALFRAME`，owner 取 `GetActiveWindow()`，并 `EnableWindow(parent, false)` 禁用父窗；`AnchoredPopup` → **`return Err(popup::PopupNotSupportedError.into())`**，注释明写 "Native popups are not implemented on Windows yet. Rejecting lets callers fall back to gpui's in-window popovers."。
  - `focus: false` 仅在创建时把 `placement.showCmd` 设为 `SW_SHOWNOACTIVATE`（`window.rs:590-595`）；**没有设置 `WS_EX_NOACTIVATE`**。`WS_EX_*` 全部命中只有 4 处（none 含 NOACTIVATE/LAYERED）。没有 owner 窗口参数（除 Dialog 取当前活动窗）。
  - `PlatformWindow::activate()` 显式 `SetActiveWindow(hwnd)`、`SetFocus(hwnd)`、注入一次 `SendInput(VK_MENU down/up)`（注释称 Windows 要求窗口先收到输入事件才能置前台），再 `SetForegroundWindow(hwnd)`。这解释了 #260 那类"打开窗口却把无关应用带到前台"的副作用风险。
  - 当前屏幕光标位置、把窗口放到光标附近：核心 `WindowOptions` 只有 `window_bounds`/`display_id`，没有"按光标锚定"的一等 API；需应用自己算坐标再设 bounds（推断可行但不属于浮窗/不抢焦点语义）。
  - 透明/背景：`Transparent`/`Blurred`/Mica 在 Windows 上分别有 #221（Acrylic 在 Win11 首帧后消失 + teardown race）与 #866（Win10 下 Mica 全黑）等 open issue；透明/无边框自定义标题栏可用但 #865（标题栏按钮被识别成拖窗）等仍在修。
- **菜单**：应用级菜单栏 API 存在（`App::set_menus`/`get_menus`，`examples/set_menus.rs`；`app_menu.rs` 约 11 KB；Unreleased 正重做菜单类型并改为 `App` 持有、`Platform::install_menus`）。gpui-component 另有 `menu`（窗口内菜单/右键菜单）与 `native_menu` 模块。Windows 原生菜单栏的完整行为（快捷键、与 IME 的交互等）本轮未逐项验证（待查）；但即使原生菜单不满足，gpui-component 的窗口内菜单/弹出层可补齐。**推断：菜单不是阻塞项。**
- **托盘**：在 `gpui-0.3.0/src` 与 `gpui_platform_windows-0.3.0/src` 全量 grep `tray|notify.?icon|Shell_NotifyIcon|RegisterHotKey|global.?hotkey` **零命中**（仅 `WM_GPUI_FORCE_UPDATE_WINDOW` 这类无关命中）。**GPUI 没有系统托盘/通知区图标 API，也没有全局热键 API。** Imee 的托盘（`crates/imee-tray`、`imee-ui-host` 等原生 Win32 模块）必须继续保留；AI 面板全局热键（`imee-ai-host/src/hotkeys.rs` 用 `RegisterHotKey/UnregisterHotKey`）也必须继续用 Win32 实现。结合 #375/#515，GPUI 对"托盘常驻 + 按需显示面板"这类后台应用生命周期并不成熟。
- **系统通知**：有 API/示例，Windows 有 `system_notifications.rs`；历史 issue #183（Windows 系统通知触发 `RefCell already borrowed`、丢窗口回调）已 closed（2026-10-18 报告、12-09 迁入关闭），说明曾有问题。
- **文件对话框**：核心有原生路径提示；Imee 已有 `rfd 0.15`（3 处 `rfd::FileDialog::new`），**推断可以原样保留**，不必换成 GPUI 的路径提示；`rfd` 不依赖 egui。PoC 需验证在 GPUI 主循环下调用 rfd 的模态行为。
- **多窗口**：GPUI 支持多窗口、窗口间移动 Entity（`examples/move_entity_between_windows.rs`）、`Dialog` 模态；但拖拽不能跨窗口（#265 open）。对 Imee 的 AI 面板 + 设置双窗足够。
- **AccessKit / 无障碍**：核心依赖 `accesskit 0.24`（0.3.0；main 已到 0.25.2），Windows 后端依赖 `accesskit_windows`（main 0.35；#826 报 0.35.3）；`https://gpui.rs/docs/app/accessibility/` 要求开发者给每个控件显式设 `ElementId`、`role`、`aria_label`、状态与 action，示例 `examples/a11y.rs`。**GPUI 的 AccessKit 是"低层语义 API"**：UI 要自己声明 role/name/state 才有无障碍树；gpui-base/gpui-component 在交互层内置了 role/name/state/actions（README 声明）。Windows 端仍有 #85（已关闭）→ #826（open，高影响）表明实际可用性尚未闭环。
- **测试**：`#[gpui::test]`、`TestAppContext`、`VisualTestContext`、headless 渲染与 `test-support` 特性；文档 `https://gpui.rs/docs/concepts/testing/`；`gpui-base` 源码 2,315 处测试属性；`gpui-kit` 提供 `#[gpui_kit::test]`、headless 窗口、指针/键盘输入、焦点/布局/无障碍断言（README/TESTING.md）。测试能力是 GPUI 相对 egui 的明显优势之一；但 Unreleased 正在大规模改测试 API（见 §1.2）。

### 4.3 gpui-component / gpui-kit / gpui-base 【已核实 + 官方声明】

- **仓库与生态更名**：`gpui-component` 的仓库已变为 **`longbridge/gpui-kit`**（crates.io repository 字段；README 顶部是 "GPUI Kit" logo、文档站 `https://gpui-kit.com`）。当前分三层：`gpui-kit`（应用唯一依赖，pin 住 GPUI 并 re-export）→ `gpui-base`（无样式行为/状态/基础设施）→ `gpui-component`（有样式完整组件）；另 `gpui-kit-assets`（Lucide 图标等）、`gpui-component-macros`、可选 `gpui-shell`（JavaScript 扩展运行时，本轮未查）。来源：`gpui-component-1.1.0/README.md`、`gpui-kit-1.1.0/README.md`、`gpui-base-1.1.0/README.md`。
- **规模与版本**：`gpui-component 1.1.0`（2026-12-21）依赖 `gpui-base ^1.1.0`、`gpui-pre-macros =0.3.16`、`gpui-kit-assets ^1.1.0`；可选/开发依赖 `gpui =0.3.0`。`gpui-base 1.1.0` 的 features：`default = ["gpui-pre"]`、`gpui-pre = ["dep:gpui"]`、`gpui-fast = ["dep:gpui-fast"]`。`gpui-kit 1.1.0` 依赖 `gpui =0.3.0`（optional，经 `gpui-pre` 默认启用）、`gpui_platform 0.3.0`（optional，带 `font-kit, wayland, runtime_shaders` features）、`gpui-component ^1.1.0`、`gpui-base ^1.1.0`、`gpui-kit-assets ^1.1.0`、`gpui-fast ^0.1.24`（另一引擎，Longbridge 的 GPUI 渲染/布局优化 fork，`github.com/longbridge/gpui-fast`，独立发版 0.1.x，2026-12-21 为 0.1.24）。**结论：gpui-component 1.x / gpui-kit 1.x 当前对齐官方 `gpui 0.3.0` + `gpui_platform 0.3.0`；三者版本必须整套 pin。** 来源：crates.io `/dependencies`、各 crate `Cargo.toml.orig`。
- **历史兼容坑**：gpui-kit 在 1.0 之前长期通过自己发布的 `gpui-pre-*` 快照跟踪上游 main（如 issue #193 报告者用的 "gpui-pre 0.3.10 via gpui-kit 0.8.1"，而官方 crates.io 当时还是 0.2.2）。**1.0/1.1 才改为直接依赖官方 gpui 0.3.0**（依据：1.1.0 依赖表与 gpui 0.3.0 的日期对应；gpui-pre-macros 0.3.16 仍作为宏依赖存在）。这意味着 2026-12 之前社区大量 issue/教程针对的是 `gpui-pre` 快照而非官方 0.3.0，搜索资料时要区分版本（推断/已核实混合）。
- **组件清单**：crates.io 描述 "60+ desktop UI components"；README 1.1.0 称 "75+ documented components and primitives"，并列出表单、导航、浮层、数据展示、编辑、反馈、布局等。源码目录（`gpui-component-1.1.0/src/`）实测存在：`accordion, alert, attachment, avatar, badge, breadcrumb, bubble, button, calendar, carousel, chart, checkbox, collapsible, color_picker, combobox, command, date/time, description_list, dialog, diff, dock, empty, form, grid_layout, group_box, history, hover_card, icon, input(input/textarea/editor/number_input/search), kbd, label, link, list, live_region, markdown/highlighter/text, menu, native_menu, message, notification, pagination, plot, popover, progress, questionnaire, radio, rating, resizable, scroll, searchable_list, select, separator, setting, sheet, shimmer, sidebar, skeleton, slider, spinner, status_bar, stepper, switch, tab, table, tag, text, theme, time, title_bar, toolbar, tooltip, tree, virtual_list, window_border, window_ext` 等**（目录名直读，非逐个验证完成度）**。对 Imee 设置页常用的 Button/Checkbox/Slider/ComboBox/Input/Tabs/设置分组/滚动/Tooltip/Spinner/Toast/对话框，**覆盖度高**。
- **文本编辑组件**：`gpui-base` 的 `src/input/`（README 说明 `base/` 共享编辑引擎、`input/` 单行 `Input`/`InputState`、`textarea/` 多行 `Textarea`/`TextareaState`、`editor/` 代码编辑器 `Editor`/`EditorState` 含 display map、LSP、高亮、诊断、折叠、搜索），`gpui-component` 的 `src/input/{input,textarea,editor,number_input,search}.rs` 为样式封装。`InputState`/`TextareaState` 是 `InputBaseState<InputMode/TextareaMode>` 的类型别名；`gpui-component` 的 `Textarea` 有 `new(state)`、`h(height)`、`appearance`、`bordered`、`disabled`、`readonly`、`tab_index`、`aria_label`、`context_menu`、`on_paste` 等；`Input` 有 `cleanable`、`mask_toggle`、`content_type`、`list`（接入 `ListDelegate` 下拉）等。body 中大量 `Textarea`/`InputEvent` 逻辑在 gpui-base 的 `base/state.rs`（696 KB）与 `base/element.rs`（492 KB）。**这是"能用"的关键，也是"很重"的来源。**
- **社区规模/成熟度**：`longbridge/gpui-kit` GitHub 23,725 stars、1,502 forks、61 watchers、45 open issues、33 open PRs、26 releases、37 tags（仓库页内嵌数据，2026-12-22）；crates.io 近期下载：`gpui-component` 约 135.6 万、`gpui-kit` 约 110.7 万、`gpui-base` 约 132.0 万。**官方声明**：README 称 "Production Ready: Used to build Longbridge Pro from day one… publicly shipped commercial desktop application"，支持 WebAssembly、AccessKit、UI 集成测试、120 FPS；`gpui-kit.com/docs/comparison` 给出与 Iced/egui/Qt 6/Slint 的对比表，自称组件数 75+（egui 16）、CJK 字体 "System / bundled fonts"、多窗口/快捷键/主题/代码编辑器等均为绿色——**属厂商自评营销材料，未经独立验证**；尤其 "CJK font support" 只说明能加载/回退字体，不等于 Windows 中文 IME 体验无缺陷。**已核实的是**：仓库活跃（每周发版）、测试数量多、有真实商业产品背书线索、1.0 发布仅一周；**未核实**：Longbridge Pro 的实际使用范围、第三方生产案例数量、Windows 上大规模部署的稳定性。
- **许可证**：代码 Apache-2.0；文档散文 CC BY 4.0；`gpui-pre-*` 快照保留 Zed 许可证与声明；Lucide 图标有单独许可文件；`gpui-fast` 同为 Apache-2.0（crates.io）。对 Imee 消费代码而言与 Apache-2.0 兼容，需在第三方声明中保留相关声明（推断，法务未审）。

---

## 5. 架构与 Imee 三表面的适配性

Imee 现状（本地实测）：`imee-gui` 是设置与 Rime 词库部署界面（`src/main.rs` 3,923 行、182 KB；eframe 0.31 `glow` + `default_fonts` + `rfd 0.15`；`egui::` 引用 109 处：Button 30、Ui 16、TextEdit 10、Slider 9、Context 6、ComboBox 6、Key 6、Label 5、FontFamily 5、Checkbox 1、ScrollArea 1 等；`ui.*` 调用 404 处：`ui.label` 160、`ui.add_space` 103、`ui.horizontal` 37、`ui.horizontal_wrapped` 15、`ui.spinner` 7、`ui.button` 6、`ui.painter` 5 等；3 处 `rfd::FileDialog::new`；`ctx.set_fonts` 2 处，含预览字体与 CJK 字体安装）。`imee-ai-host` 是 AI 助手窗口（`main.rs` 1,486 行、64.8 KB；整个 crate 7 个 `.rs` 共 3,150 行；eframe 同配置 + `ureq 2.12` + `image 0.25(png,jpeg)` + `base64`；`egui::` 引用 72 处，`ViewportCommand` 7 处，`TextEdit::multiline` 1 处（第 1146 行），`TextureHandle/ColorImage/Image` 用于图片附件预览，`ScrollArea` 2 处；Win32 `RegisterHotKey/UnregisterHotKey` 全局热键，Win32 剪贴板读取（`CF_DIB`/自定义 PNG 等），`WM_COPYDATA` 原生文本提交/编辑同步）。候选窗/菜单/托盘/语音浮窗为原生 Win32+GDI（本报告未逐一读其代码，按任务给定事实）。

### 5.1 三个表面逐一判断

| 表面 | 是否适合 GPUI | 理由 |
|---|---|---|
| **设置应用（imee-gui，约 3,900 行）** | **技术上可行，但不划算；仅观察** | 设置页是典型表单/卡片/滑杆/下拉/文本输入 + 少量自绘预览。gpui-component 的 Button/Checkbox/Slider/ComboBox/Input/Tabs/Setting/Toast/Tooltip 等基本能覆盖；`ui.label`/`add_space`/`horizontal` 这类 egui 惯用法要全部改写成 flex 布局与组件 builder。难点不在控件数量，而在：3,900 行全部重写、17 个自定义色与纸感主题重做、2 处字体加载（预览字体/CJK）迁移到 DirectWrite 字体系统、5 处 `painter` 自绘迁到 canvas/自绘元素、3 处 rfd 保留、状态管理/后台任务桥接、以及长期跟踪预发布 API。收益：GPU 滚动/动画更顺、观感更现代、AccessKit/测试能力；但 egui 当前以 `glow` 已是 GPU 渲染，设置页并无高频重绘瓶颈证据。**结论：没有必须迁移的理由。** |
| **AI 面板（imee-ai-host，主窗约 1,500 行）** | **可行但风险高于设置页；仅观察，若做 PoC 优先选它** | 多行文本、选区/光标、图片粘贴、Ctrl+V/Ctrl+Enter/Esc、后台 HTTP、无边框/定位/置顶窗口显示、全局热键、WM_COPYDATA 都涉及 GPUI 相对薄弱或变化最快的部分：① 文本缓冲从 `&mut String` 改为 `Entity<TextareaState>` 事件模型；② Windows 中文/Rime IME 的 open issues 直接命中；③ 图片粘贴需接 `ClipboardItem`/`on_paste`；④ 面板显示/隐藏/定位/置顶要重新映射（GPUI 的 `PopUp` 是 toolwindow+topmost 无边框；普通窗口定位需自管 bounds；`ViewportCommand` 对应能力需 PoC 核实）；⑤ 全局热键/原生提交需保留 Win32 并重理事件循环；⑥ 必须复用单一 `Application`（#515）。收益：Textarea 内建撤销/选区/快捷键比 egui `TextEdit` 更接近成熟编辑器；图片剪贴板原生支持；测试/无障碍更好。**若团队想验证 GPUI，AI 面板是更有信息量的 PoC 对象，但不要先动它。** |
| **候选窗 / 菜单 / 托盘 / 语音浮窗（Win32+GDI）** | **明确不推荐；应继续原生** | 硬需求：不抢焦点/无激活、独立进程绘制、贴靠光标、毫秒级显示、点击不激活目标应用、托盘常驻。GPUI 在 Windows 上：无 `WS_EX_NOACTIVATE`、无 owner 参数、无 click-through、无光标锚定/托盘/全局热键 API；`focus:false` 只是首次 `SW_SHOWNOACTIVATE`，而 `activate()` 使用 `SetActiveWindow/SetFocus/SendInput(Alt)/SetForegroundWindow` 的抢前台逻辑；原生 `AnchoredPopup` 在 Windows 未实现；`PopUp` 是 `WS_EX_TOOLWINDOW|WS_EX_TOPMOST` 的全屏级顶层窗口；Mica/Acrylic 在 Win10/Win11 有 open bug；每进程启动要初始化 D3D11/DirectComposition/DirectWrite/着色器/字体系统，首帧延迟与内存远高于 GDI `BitBlt`/`UpdateLayeredWindow`（推断，未有官方 ms 数据；#110 报告空 GPUI 壳基线约 60 MB、空启动屏约 216 MiB Private Bytes，可作量级参考）；#260 的抢前台副作用对输入法候选窗是致命风险。**Imee 作为输入法，候选窗必须保持"零激活、低延迟、轻量、可点击穿透/不干扰目标窗"的原生实现；GPUI 不进入这一层。** |

### 5.2 如果只用 GPUI 替换设置 + AI：成本 / 收益 / 风险 【推断，除标注外】

**成本（单人，含学习曲线；不含长期升级维护）：约 5–9 人周，合理预算 7 人周 + 30% 风险准备金**

| 工作项 | 估算 | 说明 |
|---|---|---|
| 工具链/构建/依赖接入、主题与字体基线 | 0.5–1 周 | MSVC + SDK + fxc.exe 验证；`gpui = "=0.3.0"` + `gpui_platform = "=0.3.0"`（或 `gpui-kit = "=1.1.0"`）；release 构建/打包体积/签名/CI 改造成本；主题 token 与字体（系统 CJK 回退、预览字体加载）重建。 |
| 设置应用重写（约 3,900 行 UI） | 2–3 周 | 404 处 `ui.*` 调用、109 处 `egui::` 引用、30 个 Button、10 个 TextEdit、9 个 Slider、6 个 ComboBox、5 处自绘、3 处 rfd、2 处字体加载；纯 UI 重写约 2 周，行为对齐/回归 1 周。 |
| AI 面板重写（主窗约 1,500 行 + 周边） | 2–3 周 | Textarea 状态迁移、选区/光标/原生编辑同步、图片粘贴、快捷键、窗口显示/定位/置顶、后台 HTTP 流式更新、热键桥接、WM_COPYDATA 协作；IME 联调单独留 0.5 周。 |
| 集成、测试、打包、IME 回归、缓冲 | 1–2 周 | 微软拼音 + Rime/万象中文模式手工回归；Windows 10/11、多显示器、高 DPI；体积/启动/内存基线对比；文档与第三方声明更新。 |
| **合计** | **约 5–9 人周**（不含后续每次跟随 gpui/gpui-kit 升级的成本） | 若同时维护两个引擎，需额外考虑两套渲染栈/事件循环并存的复杂性。 |

**收益（推断）**
- 观感与交互：GPU 绘制、动画/滚动更顺、组件默认更"桌面化"（gpui-component 主题/控件）；对 AI 面板，Textarea 的选区/撤销/快捷键与无障碍语义比 egui `TextEdit` 更完整。
- 工程能力：AccessKit 语义、`#[gpui::test]`/headless 测试、Entity 状态模型、后台 executor；组件库覆盖数据表/停靠/代码编辑器等，为未来 Imee 的"Rime 词库部署/更复杂设置"留扩展空间。
- 生态活跃：gpui-component 周更、23.7k stars、Zed/Delta 生产使用（官方声明）；长期看比 egui 更有"原生桌面质感"的潜力。
- **但**：Imee 目前没有任何"egui 做不到/做得差"的已证实痛点（本报告未做 egui 性能/IME 基准）；以上收益多为潜力与观感，难以量化。

**风险（按严重度）**
1. **中文/Rime IME 回归风险（最高）**：GPUI Windows IME 有 #218（失焦不取消组合、preedit/候选窗残留）、#165（候选窗定位压字，单点 `CFS_POINT` 根因）、#135（Rime/Weasel 中文模式吞多段快捷键）、#118（TSF GetTextExt 矩形）等 open issue；示例输入框还出过 #151（组合选区算错导致 copy panic）。Imee 用户正是 Rime/万象重度用户；若 AI 面板/设置搜索框出现组合残留、候选窗错位、快捷键被吞，是产品级事故。gpui-component 的实现质量可能优于官方示例，但底层平台缺陷仍在。
2. **预发布 churn（高）**：gpui 0.2→0.3 隔 14 个月且结构大改；0.3.0 发布 13 天，main 上 Unreleased 已 20+ breaking；gpui-component 周更且 1.0 才一周、1.1.0 隔一周；两层预发布叠加，锁死版本会失去修复（尤其 Windows/IME 修复），跟版本要持续迁移。PoC/生产期间很可能被迫升级 1–2 次。
3. **Windows 后端成熟度（高）**：焦点/前台（#260）、高影响无障碍（#826）、内存/显存（#110、#515）、DirectWrite 热路径（#877）、Mica/Acrylic（#221/#866）、自定义标题栏（#865）、多显示器窗口（#595/#597/#580）等 open；虽然修复活跃，但"刚发布 0.3.0 的年轻后端"需要真实用户量打磨。对"AI 面板要稳定贴边/置顶显示、不打扰其他应用"的体验是直接风险。
4. **迁移本身的复杂度（中高）**：约 5,400 行 UI 重写、状态模型从 immediate-mode 变 retained Entity、文本缓冲从 `&mut String` 变 state、自绘/字体/主题重做、后台任务桥接、全局热键/原生提交/WM_COPYDATA 的事件循环整合；等价功能回归靠手工测试，无自动迁移工具。
5. **构建与分发（中）**：额外 fxc.exe/Windows SDK 依赖、HLSL 编译；gpui 的 `image` 全量编解码、resvg/usvg/taffy 等导致二进制与编译时间增加（量级未测，待 PoC）；`windows` 0.62 与 Imee 现有 `windows 0.58` 并存会增大编译树；许可证为 Apache-2.0 但 GitHub 识别为 NOASSERTION，需要法务/声明处理；托盘/通知等仍需 Win32 混合编程。
6. **长期维护（中）**：每次升级 gpui 可能牵动 gpui-component、gpui_platform 与 API；团队需有人持续跟进上游 issue/PR（尤其 Windows IME）。若上游修复不及时，Imee 可能被迫 fork/patch 平台层，成本更高。

**净判断**：以 Imee 当前规模（设置 3,900 行 + AI 面板 1,500 行 UI）和"输入法产品对 IME/焦点稳定性极度敏感"的属性，**收益不足以覆盖 5–9 人周重写 + 预发布 churn + Windows/IME 回归风险**。除非出现明确触发条件（§7），否则不建议现在替换。若团队仍想保留技术选项，用 2–3 周 PoC 买"确定性数据"是合理的，但须预设 no-go 条件并准备随时丢弃 PoC。

---

## 6. PoC 建议（仅当决定探索时执行）

**目标**：用最小成本回答三个问题——(a) 中文/Rime IME 在 GPUI 文本框里是否可接受；(b) AI 面板的窗口/粘贴/快捷键/后台更新能否等价迁移；(c) 构建/体积/内存/启动代价是否可接受。**不合入主干，不动 `crates/imee-gui`/`crates/imee-ai-host` 现有代码；在独立分支/独立 crate 或临时工作树进行。**

**范围（限时 2–3 周，1 人）**
- 依赖：`gpui = "=0.3.0"`、`gpui_platform = "=0.3.0"`（或 `gpui-kit = "=1.1.0"`，PoC 建议直接用 gpui-kit 以减少 pin 错版本风险），锁 `Cargo.lock`，记录实际解析到的版本树（`cargo tree -d`）。
- 只做 AI 面板的一个真实切片：无边框/置顶窗口 + 多行提示词 Textarea（预填文本、可编辑、可清空）+ 图片粘贴/预览 + Ctrl+Enter 提交假数据 + Ctrl+V 文本 + Esc 取消/隐藏 + 后台伪造流式更新（`BackgroundExecutor`）+ 一个 `rfd` 文件选择按钮 + 一个 gpui-component 的 Button/Checkbox/Tooltip/Toast 示例。
- 另做一个设置页最小样例（1 个卡片：Slider + ComboBox + Checkbox + Input + 预览字体加载），只为验证主题/字体/控件/自绘成本，不重写全部设置。
- 保留现有 Win32 侧模块不动（或仅在新 crate 中复用 `hotkeys.rs`/`clipboard.rs` 思路）验证桥接可行性；**不要碰候选窗/托盘/语音浮窗**。

**验收标准（建议写入 PoC 任务单，先测 egui 基线再定数值阈值）**
1. **构建**：目标 Windows 开发机与 CI 均能 `cargo build --release`；记录新增工具链（MSVC、Windows SDK 版本、`fxc.exe`/`GPUI_FXC_PATH`）；记录首次全量编译时间 vs egui 基线；安装包/主二进制体积增量（建议门槛：相对现有 egui 增量 ≤ +15 MB 或团队可接受值，需先测基线）。
2. **IME（硬门槛，任一失败即 no-go）**：在 Windows 11（最好含 Windows 10）分别用 **微软拼音** 与 **Rime/Weasel 中文模式（万象方案）**：在单行 Input 与多行 Textarea 中连续中文输入 ≥ 30 分钟；要求 preedit 下划线/光标位置正确、候选窗跟随光标不遮字（复现 #165 场景：面板贴屏幕底部）、组合中点击别处/切窗/Esc 后不残留 preedit 或候选窗（#218）、`Ctrl+Enter` 可提交、`Ctrl+K` 类多段快捷键不被 IME 吞（#135 场景）、Enter 在 Textarea 中换行、Ctrl+V 文本/图片各粘贴 10 次无重复/丢失、无 panic（#151 场景）。
3. **编辑与功能等价**：预填文本进入编辑框可正常编辑；选区/全选/复制/剪切/撤销重做/光标移动/中文选词删除；`WM_COPYDATA` 原生提交路径与全局热键唤醒面板均可用（或在 PoC 中明确记录桥接方案与剩余风险）；后台流式更新不阻塞 UI，窗口隐藏再显示不丢状态；单 `Application` 常驻、面板隐藏/显示复用同一实例（观察 Private Bytes/线程数，验证无 #515 类按周期增长）。
4. **稳定性/资源**：连续打开-隐藏-显示 ≥ 100 次、空闲 ≥ 4 小时无 panic/崩溃/明显泄漏；空闲 CPU < 1%（任务管理器/PerfMon 观察）；记录冷启动到首帧时间、空载 Private Bytes/Working Set、文本密集页面稳定后内存；与 egui 基线对比（建议门槛：启动 P95 不劣于 egui + 100 ms；空闲内存不劣于 egui × 1.5；具体以基线为准）。
5. **字体/主题/无障碍**：加载预览字体与中文回退显示正常（含生僻字/标点/emoji 至少各 1 例，无豆腐块、无截断）；自定义暖色主题在 gpui-component 主题体系下可还原到"可接受观感"（产品/设计签字）；对 PoC 页面做一次键盘 Tab 导航与 Narrator/NVDA 基本可读性检查（记录结果；#826 的 UIA Invoke 问题需实测是否影响）。
6. **可维护性评估**：记录 PoC 期间是否被迫升级 gpui/gpui-kit、升级耗时；统计为绕过上游缺陷所需的本地 patch/workaround 数量；给出"跟版本年成本"的人日估算。

**No-go 条件（出现任一即建议放弃或继续观察）**：任意中文/Rime IME 硬门槛失败且上游无短期修复；release 构建/打包在 CI 上无法稳定（fxc/SDK/体积超阈）；启动/内存/稳定性明显劣于 egui 基线；PoC 期间 gpui/gpui-component 发生破坏性升级导致 PoC 重写 > 1 次；团队无人能持续跟进上游预发布变更。

---

## 7. 最终结论与重新评估触发条件

**结论：仅观察（Watch），暂不推荐替换。**
- **候选窗 / 菜单 / 托盘 / 语音浮窗：不推荐 GPUI，继续 Win32+GDI 原生。** 这是架构性不匹配（无 `WS_EX_NOACTIVATE`/owner/光标锚定/托盘/全局热键；Windows 原生 AnchoredPopup 未实现；抢前台与首帧/内存代价），不是"再等等就能解决"的短期问题。
- **设置应用 + AI 面板：暂不替换现有 egui。** GPUI + gpui-component 在能力上足以覆盖（表单控件、多行 Textarea、IME 协议、图片剪贴板、原生通知、rfd 可留），但需要 5–9 人周重写约 5,400 行 UI 与相关状态/桥接，换来的主要是观感/组件潜力，而当前要承担预发布高频变化 + Windows 后端缺陷 + 中文/Rime IME 回归风险。**投入产出比不成立。**
- **建议动作**：把 GPUI 列入"观察名单"，由 1 人在后续 1–2 个迭代用 ≤ 3 天做**桌面纸面评估/小型 spike**（可选：仅验证 gpui-kit 示例在本机 release 构建、体积、启动及 Rime 输入 10 分钟体验），不重写应用；同时关注 §7 触发信号。

**触发重新评估的条件（满足 ≥ 2 条硬条件，或出现 1 条决定性业务需求）**
1. **IME/焦点硬条件**：#218、#165、#135、#118 全部 closed（或有明确 workaround 且经 Rime/Weasel + 微软拼音在 Windows 10/11 实测通过）；#260（抢前台）、#826（UIA Invoke）closed；Windows 端连续 ≥ 2 个稳定发布周期无新增 P0 级 IME/焦点/崩溃回归。
2. **稳定性与版本策略**：gpui 发布 1.0（或至少 0.4 并给出稳定版节奏、明确 MSRV/兼容策略，breaking 显著收敛）；`gpui_platform`/`gpui_platform_windows` 接口与发布流程稳定；gpui-component/gpui-kit 发布 ≥ 2.0 或公布兼容矩阵与 LTS 式支持；不再是"两层预发布同时高频 breaking"。
3. **Windows 后端成熟信号**：出现明确的 Windows 维护者/CODEOWNERS 与 Windows CI 门禁（真实 GPU/IME 冒烟测试）；Mica/Acrylic、自定义标题栏、多显示器等常见桌面问题收敛；官方给出 wgpu/DX12 或更清晰的渲染后端路线。
4. **业务/产品需求驱动**：Imee roadmap 需要 egui 难以胜任的能力——例如带停靠布局/可拖拽标签的复杂工作室界面、大数据量表格/虚拟列表（gpui-component 的 table/virtual_list/dock）、内嵌代码编辑器或 Markdown 富文本、复杂动画/高频图表；或 egui 被证实出现性能/IME/无障碍瓶颈且有量化数据（如高 DPI 中文输入问题、设置页滚动卡顿、eframe 升级受阻）。
5. **PoC 达标**：按 §6 完成且所有硬门槛通过、资源/构建指标在可接受范围、团队确认有人力长期跟上游；此时把结论从"仅观察"升级为"建议替换（分阶段：先设置或先 AI 面板，保留 Win32 原生层）"。
6. （可选）若 GPUI 未来提供 Windows 原生 owned/no-activate/click-through 弹窗、光标锚定与轻量首帧路径（或独立轻量 overlay 运行时），才重新评估语音浮窗/提示条等轻量原生表面；候选窗仍建议保持 GDI 以保证与 Rime 组合零干扰。

---

## 8. 未核实 / 待查清单（诚实边界）

- **GitHub Languages 语言占比、contributors 数量/构成、CODEOWNERS**：未取得（core API 配额耗尽；未找到无需 API 的可靠 HTML 口径）。以 crates.io 发布源码行数（§1.5）与仓库内嵌 stars/forks/issues 计数替代。
- **GPUI 在 Windows 上的二进制体积、冷启动时间、内存/GPU 占用**：无官方基准、无独立第三方基准；仅有 issue 中用户自报数据（#110 的 60 MB 空壳/216 MiB Private Bytes、#515 的 162→390 MB 多周期）与 #877 中特定应用帧时间。Imee 的 egui 基线也未测。PoC 必须自测。
- **0.2 → 0.3 的完整 breaking 清单**：gpui.rs 只保留 Unreleased 的 Release Notes/Migration；0.2→0.3 的逐条迁移文档未在官网找到。本文差异来自 manifest/源码/文档对比，不保证穷尽。
- **Zed 当前最新稳定版本号/发布日期**：仅确认 `zed.dev/windows` 正式上线、release 页 tag 含 `v1.33.0`（最新稳定）与 `v1.34.0-pre`、RSS 更新日期 2026-12-20；未逐条核对 Windows 资产文件名/版本号。
- **issue 正文细节**：#118 仅取标题/标签/日期，未读正文；#164 等 CJK 字形问题在摘要中标为 `area:text`，平台归属未逐个核实（#164/#111 偏 macOS/Linux，未作为 Windows 证据）；#85/#826 的修复状态以 issue 状态为准，未验证实际 Windows 屏幕阅读器表现。
- **Windows 原生菜单栏**（`set_menus` 在 Windows 的具体行为/与 IME 交互）未实测；**rfd 0.15 与 GPUI 主循环共存**未实测；**保留 Win32 `RegisterHotKey`/`WM_COPYDATA` 与 GPUI 事件循环的桥接**未做原型。
- **gpui-component 具体控件完成度**：目录存在 ≠ 每个控件达到生产质量；本轮未逐个运行/审阅。`Input`/`Textarea` 的精确读写 API（`set_value`/`value`/`InputEvent` 名称）与 `on_paste` 对图片的默认可定制程度未逐项核实，需在 PoC 中确认。
- **egui 当前 IME/性能表现**：未做对照测试；不能断言 egui 在中文 IME 上更好，仅能说 GPUI 的 Windows IME 有明确 open issue 清单。
- **法务意见**：Apache-2.0 兼容性、`LICENSE-APACHE` 改写文本与 Lucide/字体/CC BY-SA 资源的合规处理需法务确认；本报告仅列事实与推断。
- **gpui-kit 的 `gpui-fast` 替代引擎、`gpui-shell`（JS 扩展）**：仅从依赖表/README 看到存在，未评估；不建议 Imee 采用 `gpui-fast`（更小众、额外 fork）。
- **性能/内存改进承诺**：README "120fps"、gpui-kit "120 FPS/200K 行编辑器" 等均为官方/厂商声明，未独立验证。

---

## 9. 参考来源（访问日期均为 2026-12-22）

**crates.io / crates 源码**
- https://crates.io/crates/gpui 、https://crates.io/crates/gpui_platform 、https://crates.io/crates/gpui_platform_windows 、https://crates.io/crates/gpui_renderer_d3d11 、https://crates.io/crates/gpui_renderer_wgpu 、https://crates.io/crates/gpui-component 、https://crates.io/crates/gpui-base 、https://crates.io/crates/gpui-kit
- 对应 API：`https://crates.io/api/v1/crates/<name>`、`/versions`、`/dependencies`（用于版本日期、下载量、依赖清单、许可证字段）
- 源码包：`https://static.crates.io/crates/<name>/<name>-<version>.crate`（gpui 0.3.0、gpui 0.2.2、gpui_platform 0.3.0、gpui_platform_windows 0.3.0、gpui_renderer_d3d11 0.3.0、gpui_renderer_wgpu 0.3.0、gpui-base 1.1.0、gpui-component 1.1.0、gpui-kit 1.1.0、gpui-kit-assets 1.1.0、gpui-component-macros 1.1.0）
- 源码内引用（0.3.0/1.1.0 发布包路径）：`gpui-0.3.0/README.md`、`gpui-0.3.0/src/input.rs`、`gpui-0.3.0/src/platform.rs`、`gpui-0.3.0/examples/input.rs`、`gpui_platform-0.3.0/src/gpui_platform.rs`、`gpui_platform_windows-0.3.0/src/{events.rs,window.rs,graphics.rs,clipboard.rs,direct_write.rs}`、`gpui_renderer_d3d11-0.3.0/{Cargo.toml.orig,build.rs,src/shaders.hlsl}`、`gpui-base-1.1.0/{README.md,src/input/README.md,src/input/...}`、`gpui-component-1.1.0/{README.md,src/...}`、`gpui-kit-1.1.0/README.md`

**GitHub / raw**
- https://github.com/zed-industries/gpui （stars 8431 / forks 448 / open issues 252 / open PRs 129 / license NOASSERTION 等内嵌数据）
- https://github.com/zed-industries/gpui/issues 、`/issues/<编号>`（#218、#165、#135、#118、#253、#151、#260、#826、#85、#110、#877、#515、#740、#191、#193、#272、#217、#221、#866、#865、#420、#595、#597、#580、#375、#265、#63、#186、#160、#134、#47、#124、#220、#164 等；编号与状态来自 `https://api.github.com/search/issues` 的 `repo:zed-industries/gpui is:issue ...` 查询，正文为搜索返回的 issue body）
- https://github.com/zed-industries/gpui/releases 、`/tags` 、`/tree/main/release_notes` 、`/blob/main/LICENSE-APACHE`
- https://raw.githubusercontent.com/zed-industries/gpui/main/{README.md,LICENSE-APACHE,Cargo.toml,rust-toolchain.toml,RELEASING.md,CONTRIBUTING.md,release_notes/README.md,docs/platform-backends.md}
- https://github.com/longbridge/gpui-kit （stars 23725 / forks 1502 / open issues 45 / open PRs 33 / releases 26 / tags 37 / license NOASSERTION 等内嵌数据）
- https://github.com/zed-industries/zed/releases

**官网文档 / 营销页**
- https://gpui.rs/ 、`/docs/`、`/docs/installation/`、`/docs/platforms/windows/`、`/docs/platforms/linux/`、`/docs/reference/versioning/`、`/docs/reference/migrations/`、`/docs/reference/release-notes/`、`/docs/app/accessibility/`、`/docs/concepts/testing/`、`/docs/troubleshooting/`、`/docs/examples/`、`/community/`
- https://gpui-kit.com/ 、`/docs/getting-started`、`/docs/comparison`
- https://zed.dev/windows 、https://zed.dev/download 、https://zed.dev/stable-releases.rss

**Imee 本地只读证据**
- `crates/imee-gui/Cargo.toml`、`crates/imee-gui/src/main.rs`（3,923 行 / 182,140 字节；`egui::` 109 处、`ui.*` 404 处、rfd 3 处、`ctx.set_fonts` 2 处）
- `crates/imee-ai-host/Cargo.toml`、`crates/imee-ai-host/src/{main.rs,hotkeys.rs,clipboard.rs,image_input.rs,context.rs,provider.rs,diagnostics.rs}`（main.rs 1,486 行 / 64,803 字节；整 crate 3,150 行；`TextEdit::multiline`、`ViewportCommand`、`RegisterHotKey`、`OpenClipboard/EnumClipboardFormats` 等）
- 根 `Cargo.toml`（workspace edition 2024、version 0.14.1、`windows 0.58`）——仅阅读，未修改任何应用代码/Cargo 文件，未执行 `cargo build`。

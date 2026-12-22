# Imee GUI 选型研究：egui 之外的 Rust GUI 方案横向扫描

> **调研时点**：2026-12-22（Asia/Shanghai）。**所有 URL 的访问日期均为 2026-12-22**，未特别注明时数据均来自该日实时抓取（crates.io API、GitHub 仓库页/Atom feed、官方文档、raw 源码与许可证文本）。版本日期取 crates.io `created_at` 的 UTC 日期，可能与 GitHub Release 页面日期相差一天。
>
> **范围**：为 Imee（Windows 中文输入法，Rust workspace，MIT）评估 egui/eframe 之外的可选 GUI 方案。GPUI（zed）与 Rune（anomalyco/rune）由同事专章深挖，本文**不重复调查**，仅在总表保留引用行；egui 作为基线，只记录对"不换库"决策有用的更新与升级信息。本文不修改应用代码、不改 Cargo 文件、未执行 `cargo build`。
>
> **证据标记**：`【实】` = 可复核的公开事实（版本号、许可证原文、源码、issue 状态、仓库元数据）；`【推】` = 基于事实的推断/工程判断，未实机验证；`【营】` = 厂商/项目自述或营销口径；`【未】` = 未核实。Imee 自身的代码/产物事实来自本仓库只读检查（2026-12-22）。
>
> **免责声明**：许可证部分是对公开文本的工程解读，不构成法律意见；Slint 的版权归属、商业计划资格与最终发行合规请让法务/Slint 官方书面确认。

---

## 0. 结论先行

1. **现在不建议换库。** Imee 的痛点（中文显示、IME 候选窗、包体、团队小、Windows-only）没有被任何替代品"全面碾压"；换库意味着把 3900 行设置 GUI 和 1500 行 AI 助手 UI 的交互代码重写，且要重新踩一遍 IME/字体/焦点/无障碍的坑。**先用几乎零迁移成本的升级（egui 0.31.1 → 0.38.1）把 IME 候选窗定位、组合文本视觉、字体渲染这些真实痛点吃掉。**
2. **若"只选一个替换 egui"：选 iced。** 它是本次扫描中唯一同时满足"MIT、纯 Rust、原生自绘、仓库活跃、0.14 已把 IME 作为一等特性（有 Windows 11 + Weasel/Rime 实测记录）、提供 wgpu + tiny-skia 软件回退、有正式文档与可观生态"的通用 GUI 库。但它仍是一个**条件性 PoC 候选**，不是"直接换"的推荐：0.14.0 发布于 2025-12-07 后至今没有新的 `iced` 正式版；master 已是 0.15.0-dev（wgpu 30、vello_cpu、Rust 1.93），现在采用意味着未来还要吃一次 0.15 迁移；且**无障碍基本缺位**（#552 自 2020 年开放至今未关闭）。PoC 必须先验证 Windows 中文 IME（微软拼音/搜狗，而非只有 Weasel）+ 字体/自定义字体 + 包体/内存 + 重写工时。
3. **Slint 是技术上的第二选择，但许可与 DSL 是前置条件。** 发布节奏、默认开启的 AccessKit 无障碍、IME 维护活跃度都优于 iced；但它是三重许可（GPL-3.0-only / Royalty-free 2.0 / 商业许可），不是 MIT、也不是"GPL 就一定是雷"：**免费闭源/商业分发是可行的——走 Royalty-free 2.0，但必须展示 AboutSlint 或 MadeWithSlint 徽标，且不能用于 embedded**；不愿署名或要 embedded 才需买商业许可。**若走 GPL 路线，MIT 的 Imee 仍可保留自己的文件为 MIT，但包含 Slint 的发行二进制整体按 GPLv3 分发，不能只按 MIT 承诺分发、也不能做闭源分支。** 对坚持 MIT-only 发行 + 不愿加署名的 Imee，Slint 应直接排除。
4. **WebView 系（Tauri / Dioxus 桌面）不适合替换设置应用。** Imee 当前安装包约 24.75 MiB、离线自包含；Tauri 官方文档写明：离线内置 WebView2 安装器约 **+127 MB**，固定版本约 **+180 MB**；默认的 0MB bootstrapper 与约 +1.8 MB 的 embedBootstrapper 都**需要安装时联网**。这直接和"不能变重、默认离线、单文件安装"冲突；还需前端工具链和第二语言，并失去原生自绘的一致性。Dioxus 桌面虽用 Rust 写 RSX，但实际仍走 wry/WebView2，且生态/版本节奏弱于 Tauri（见 §2.4）。egui 0.38 新增的 `EmbeddedView`/`egui_webview` 只适合未来"局部嵌网页"，不是替换路线。
5. **原生 Win32 自绘：不要重写设置应用，但值得把候选窗的文字路径升级列为正式实验。** 设置应用 3923 行若改成纯 Win32 手写布局/控件/状态，工程量与可维护性都比 egui 差；而候选窗已经是独立的 Win32/GDI 宿主（`imee-ui-host.exe`），**换不换 GUI 库都不影响它**。DirectWrite（文字）+ 可选 Direct2D（形状/动画）是 Windows 自带组件、无新增运行时，风险集中在 COM/设备丢失/与现有分层窗口和输入路径的衔接，适合先做 DirectWrite 文字路径的 PoC（保 GDI 回退）。
6. **"不换库"的投入优先级**：P0 升级 egui 到 0.38.1（并开启 `accesskit`、评估 `system_fonts`）≈ P0/P1 候选窗 DirectWrite 文字渲染实验；P1 拆分 `imee-gui/src/main.rs`（3923 行、177.9 KB）为模块；P1 建 `egui_kittest` 快照/交互回归 + 真实中文 IME 冒烟矩阵；P2 Windows 讲述人/无障碍补强、release 包体基线。详见 §4。
7. **黑马与雷区**：
   - 黑马：**iced 0.14 的原生 IME 支持是真实的**（不是口号；源码、PR #2777、Windows 11 + Weasel 验证评论俱全），加上 0.15-dev 正在换 vello_cpu/wgpu 30，值得用一个小型 PoC 重新评估而不是凭"iced 以前不能输中文"的旧印象排除。
   - 雷区：iced 的年度大版本节奏与"0.14 后一年无新版"；Dioxus GitHub tag 已到 v0.7.12（2026-12-10）但 crates.io 的 `dioxus`/`dioxus-desktop`/`dioxus-native` 稳定版仍停在 0.7.10（2026-07-30，0.7.11/0.7.12 直接 404）；Makepad 仓库 2026-12 仍活跃、GitHub 有 2026-11-06 release tag，但 crates.io 的 `makepad-widgets` 停在 1.0.0（2025-05-13）；Floem 主分支仍是 0.2.0，crates.io 自 2024-11-14 无新发布；Ribir 最新提交与 alpha 发布都停在 2026-04-21。**"GitHub 活跃"≠"crates.io 可用的稳定版本"。**

---

## 1. 基线：Imee 现状与 egui 0.38.1

### 1.1 Imee 相关事实（本仓库只读检查，2026-12-22）

| 项 | 事实 | 对选型的含义 |
| --- | --- | --- |
| Workspace 许可证 | 根 `Cargo.toml`：`license = "MIT"`；`LICENSE` 为 MIT；`edition = "2024"`；当前 workspace 版本 `0.14.1` | 引入 GPL-only 组件会改变发行物的许可义务；MIT/Apache 组件最省心 |
| 工具链 | 本机 `rustc 1.99.1` / `cargo 1.99.1` | egui 0.38.1、Slint 1.19.1（MSRV 1.95）、iced 0.14（1.88）、Tauri 2.13.1（1.95）均可编译；**Xilem 0.5.0 要 1.100，需先升工具链** |
| 设置应用 | `crates/imee-gui/src/main.rs` 单文件 **3923 行 / 177.9 KB**；依赖 `eframe 0.31`（`default-features=false, features=["glow","default_fonts"]`）、`rfd 0.15`、`serde`/`serde_json`、`windows 0.58` | 任何换库都是对这一个巨型文件的大手术；`rfd` 与 Win32 调用可复用，其余 UI 逻辑基本要重写 |
| 字体 | 手写 `ui_font_definitions()`：从 `C:\Windows\Fonts\msyh.ttc`、`msyhbd.ttc` 读字节，`egui::FontData::from_owned` 注入 Proportional/Monospace；预览字体另建 `imee-preview-user` 家族（`main.rs` 约 3811–3854 行） | 替代库必须支持加载系统/私有字体字节并按家族名选用；仅靠内置默认字体不够 |
| AI 助手 | `imee-ai-host`：`main.rs` 1486 行 + `clipboard.rs` 217 + `context.rs` 400 + `diagnostics.rs` 36 + `hotkeys.rs` 188 + `image_input.rs` 421 + `provider.rs` 402；依赖 `eframe 0.31`(glow)、`ureq 2.12`(rustls)、`image 0.25`、`base64 0.22`、`windows 0.58` | 多行文本、图片粘贴、热键、后台 HTTP、原生文本提交（`NativeTextSinkHost`/`WM_COPYDATA`）大半在 egui 之外或与 egui 弱耦合；但 UI 部分仍是 egui 立即模式 |
| 产物 | `dist/Imee-Setup-0.14.1-win-x64.exe` = **24,753,152 字节（约 23.6 MiB / 24.75 MB）**，离线自包含（README 自述内嵌程序、librime 运行库与共享数据，不需联网）；`target/debug/imee-ai-host.exe` 为 14.97 MB（debug，不代表 release）；未发现 release 二进制，**无法给出 release 单文件体积** | 包体基线约 24.75 MB；WebView2 离线方案仅运行时就要再加 ~127 MB，是当前整个安装包的约 5 倍 |
| 候选窗/菜单/托盘 | 候选窗、完整面板、原生右键菜单由 `imee-ui-host.exe`（Win32/GDI）绘制；托盘 `imee-tray` 原生通知区；TSF shim 薄 | 设置应用换库不影响候选窗；不要把"设置 GUI 换库"和"候选窗自绘升级"混成一个决策 |

### 1.2 egui / eframe 0.38.1 基线

**事实（crates.io；仓库；CHANGELOG）**

- 最新：`egui` / `eframe` / `egui-winit` / `egui-wgpu` / `egui_glow` / `egui_kittest` 均为 **0.38.1，2026-12-15**（CHANGELOG 写 2026-12-14）；`egui 0.38.0` 2026-12-01、`0.37.0` 2026-10-15、`0.36.0` 2026-08-05、`0.35.0` 2026-06-25、`0.34.0` 2026-03-26、`0.33.0` 2025-10-09、`0.32.0` 2025-07-10、`0.31.1` 2025-03-05。仓库 `emilk/egui` 32,988 stars，最新提交 2026-12-17；`egui` 90 天下载 13,920,935。
- 许可：**MIT OR Apache-2.0**。`eframe 0.38.1` 的 `rust-version = 1.95`；`eframe` 默认 features 变为 `accesskit, clipboard, default_fonts, links, system_fonts, wayland, web_screen_reader, wgpu, winit/default, x11`——**默认渲染器已从 glow 转向 wgpu，并默认启用 AccessKit 与系统字体**；`glow` 仍可显式启用，`accesskit` 也可单独启用。
- Imee 当前锁在 **0.31.1（2025-03-05）**，距最新 0.38.1 约 21 个月、跨 7 个 minor；仓库中 `Cargo.lock` 显示 `eframe/egui/egui-winit/egui_glow 0.31.1`、`glow 0.16.0`、`winit 0.30.13`、`rfd 0.15.4`、`image 0.25.10`、`ureq 2.12.1`。

**0.31.1 → 0.38.1 与 Imee 直接相关的改动（CHANGELOG 原文要点）**

| 版本 | 与 Imee 相关的要点 | 来源 |
| --- | --- | --- |
| 0.32.0（2025-07-10） | Atoms、Popup/Tooltip/Menu 重写、SVG 改进、"Crisper graphics (especially text)" | egui 根 CHANGELOG |
| 0.33.0（2025-10-09） | `egui::Plugin`；改进 kerning，向 parley 迁移的字体加载/渲染重构 | 同上 |
| 0.34.0（2026-03-26） | 字体后端从 `ab_glyph` 切到 **`skrifa` + `vello_cpu`**，支持 font hinting/variation；**"Much improved IME" #7967**；修 macOS/Safari 退格残留 | 同上；egui-winit CHANGELOG |
| 0.35.0（2026-06-25） | "Improved IME"；egui-winit **"Implement proper visuals for IME composition" #8083**；IME 中断处理委托给集成层 #8078 | 同上 |
| 0.37.0（2026-10-15） | 任意字形/彩色 emoji；新增 `Context::add_font_provider` 与 `egui_system_font_provider`（native eframe 用其枚举系统字体）；egui-winit **"Position the IME candidate window at the text cursor" #8681**；剪贴板相关变更（含禁用默认剪贴板快捷键的选项 #5615） | egui / egui-winit CHANGELOG |
| 0.38.0 / 0.38.1（2026-12-01 / 12-15） | `egui::EmbeddedView` 与实验性 `egui_webview`（内嵌 webview；macOS/Windows 系统 webview 后端仍在开发，当前先用 CEF）；0.38.1 为文档澄清小修 | egui CHANGELOG |

**判断**：Imee 目前用 `glow` + 手写系统字体加载。升级到 0.38.1 时**可以继续 `glow` + `default_fonts`**（不改渲染路线），但若想拿到 0.37 的 IME 候选窗跟随光标修复、0.34/0.35 的 IME/文字质量改进与 AccessKit，就必须跨过这些版本的 API 变化；`system_fonts`/`egui_system_font_provider` 可能减少手写 `msyh.ttc` 注入，但 Imee 的私有字体预览仍需保留 `FontData` 路径，需实测。`eframe 0.38.1` 的 MSRV 1.95 与默认 wgpu/accesskit/system_fonts 变化是升级时的实际注意点。

**来源**：<https://crates.io/crates/egui>、<https://crates.io/crates/eframe/0.38.1>、<https://github.com/emilk/egui>、<https://raw.githubusercontent.com/emilk/egui/main/CHANGELOG.md>、<https://raw.githubusercontent.com/emilk/egui/main/crates/egui-winit/CHANGELOG.md>、<https://raw.githubusercontent.com/emilk/egui/main/crates/eframe/CHANGELOG.md>。

---

## 2. 候选逐项评估（A：版本 / 许可 / 维护 / 范式 / 渲染 / Windows / 中文与 IME / 无障碍 / 生态 / 对 Imee 的具体取舍）

### 2.0 总览表（数据快照 2026-12-22）

| 候选 | 最新版本与日期 | 许可（商业条件） | 仓库/发布节奏（截至 2026-12-22） | 范式 | 渲染后端 | 对 Imee 一句话 |
| --- | --- | --- | --- | --- | --- | --- |
| **iced** | `iced 0.14.0` **2025-12-07**；`iced_winit 0.14.1` 2026-09-13、`iced_tiny_skia 0.14.1` 2026-09-06（仅补丁）；master 为 `0.15.0-dev` | **MIT**；可闭源/商业分发，保留版权与许可声明即可 | 32,361 stars；最新提交 2026-12-11；90 天 1,181,749 下载；大版本约一年一次（0.12→2024-02，0.13→2024-09，0.14→2025-12），0.14 后一年无新正式版 | Elm 架构（State/Message/view/update/Task）+ 响应式保留 widget 树；README 自称 "currently experimental software" | `wgpu 27`（Vulkan/Metal/DX12）+ `tiny-skia 0.11`/`softbuffer 0.4` 软件回退；cosmic-text 0.15 排字 | **唯一值得进第二轮 PoC 的通用替代**；MIT、IME 真实可用，但要重写 UI 且等 0.15 迁移、无无障碍 |
| **Slint** | `slint 1.19.1` **2026-11-24**（1.19.0 2026-11-16；1.18.1 2026-09-21；1.18.0 2026-09-16；1.17.1 2026-07-07；1.17.0 2026-06-24） | **GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0**；Royalty-free 2.0 可免版税用于专有桌面/移动/Web 应用但须署名（AboutSlint 或 MadeWithSlint 徽标），不含 embedded；否则商业许可 | 25,092 stars；最新提交 2026-12-22（当天）；90 天 1,778,111 下载；约每 1–2 个月一个 minor/patch，节奏稳定 | 声明式 `.slint` DSL（AOT 编译为 Rust 代码）+ 属性绑定/回调；也提供解释器 | 默认 `femtovg`（OpenGL ES 2.0）+ `software`；可选 Skia（OpenGL/Vulkan/software 变体）、vello（feature 列表）；winit 后端 | 技术成熟、无障碍默认开、IME 活跃修；但许可/署名是前提，DSL 重学 + 重写；**非 MIT-only 项目的首选** |
| **Dioxus（桌面）** | crates.io 稳定 `dioxus`/`dioxus-desktop`/`dioxus-native` **0.7.10（2026-07-30）**；alpha `0.8.0-alpha.4`（2026-11-27）；GitHub release tag 已到 `v0.7.12`（2026-12-10）、`v0.7.11`（2026-11-27） | **MIT OR Apache-2.0** | 40,238 stars；最新提交 2026-12-22；90 天 1,806,203 下载；0.8 仍为 alpha；**crates.io 查无 0.7.11/0.7.12（404）** | React 风格 RSX 组件 + hooks/signals；Rust 全栈框架（Web/Desktop/Mobile） | 桌面默认 **系统 WebView（wry ^0.53.5 + tao ^0.34.0）**；原生 WGPU 渲染器 `dioxus-native`/Blitz 为实验性 | WebView 路线，Rust-only UI 的卖点；但 crates 滞后 + 旧 wry + 原生渲染 alpha；**不作 egui 替代** |
| **Tauri（仅对照）** | `tauri 2.13.1` **2026-12-12**；`3.0.0-alpha.7` 2026-12-13；`wry 0.58.2` 2026-11-26；`tao 0.38.0` 2026-11-24 | **Apache-2.0 OR MIT**（tauri/wry）；WebView2 运行时是微软专有组件，另受其条款约束 | 113,977 stars；最新提交 2026-12-22；90 天 25,288,817 下载；补丁频繁（2.12.6→2.12.7→2.13.0→2.13.1） | Web 前端（HTML/CSS/JS/任意框架）+ Rust 后端命令/IPC；不是 Rust widget 库 | 系统 WebView2（Windows）/WebKit（macOS/Linux） | 仅作 WebView 路线基准；对 Imee 设置工具的**离线包体/运行时依赖**是硬伤 |
| **Makepad** | `makepad-widgets 1.0.0` **2025-05-13**；GitHub release tag `release-2026-11-06.5` 等（2026-11-06） | **MIT OR Apache-2.0** | 7,666 stars；最新提交 2026-12-02；90 天仅 3,527 下载；**crates.io 停更约 19 个月**，仓库 tag 密集但未反映到 crates | 自研 `live_design!` DSL + Rust；定位已扩为"AI-accelerated application and game development environment" | 自有 shader/GPU 渲染栈；仓库简介列 osx/metal、windows/dx11、linux/opengl、wasm/webGL | 仓库活跃 ≠ 可依赖发布；文档/生态/IME/无障碍证据薄，**排除** |
| **Freya** | 稳定 `0.5.4` **2026-11-22**；最新 `0.6.0-alpha.5` **2026-12-13**（alpha.1–.5 近乎每周迭代） | **MIT** | 3,518 stars；最新提交 2026-12-22；90 天 20,848 下载；0.6 仍是 alpha | 声明式组件 + hooks/signals（Dioxus 风格）；原生 Rust | **Skia**（rust-skia 预编译二进制；README 致谢 Skia）；含 HTML/Blitz 渲染章节 | 外观/动画强，IME 正被密集修复；但 alpha + 生态小 + Windows-GNU 坑，**仅观察** |
| **Xilem / Masonry** | `xilem 0.5.0` / `masonry 0.5.0` **2026-12-03**（前版 0.4.0 2025-10-29） | **Apache-2.0**（crates 元数据；历史版本含 MIT） | 5,655 stars；最新提交 2026-12-22；90 天 5,531 下载；MSRV **1.100**（本机 1.99.1 不满足） | Xilem：响应式 view 树 + Masonry 保留式 widget 底座；README 明确 "experimental" | **Vello + wgpu** | 架构先进但实验性、API 变；IME 证据缺；**排除（长期观察）** |
| **Floem** | `floem 0.2.0` **2024-11-14**；主分支 `Cargo.toml` 仍 `version = "0.2.0"` | **MIT** | 4,389 stars；最新提交 2026-12-22（每天都有）；90 天 7,054 下载；**crates.io 两年多无新发布** | 细粒度响应式（signals）+ 保留式视图函数；纯 Rust | wgpu，经 vger / vello / AnyRender（README） | 仓库活跃、有 Lapce 血统，但**只能跟 git**、API 不稳定、文档薄；**排除** |
| **Vizia** | `vizia 0.5.0` **2026-12-12**（0.4.0 2026-04-23；0.3.0 2025-04-16；0.2.0 2024-11-28） | **MIT** | 2,402 stars；最新提交 2026-12-18；90 天仅 1,127 下载；约一年一版 | 纯 Rust 声明式 + 响应式（无宏 DSL） | **Skia**；README 称以 AccessKit 支持无障碍 | 小众、节奏慢、中文输入历史伤口刚愈合；**排除/观察** |
| **Ribir** | `0.4.0-alpha.65` **2026-04-21**；稳定 `0.3.0` 2024-08-26 | **MIT** | 1,741 stars；**最新提交 2026-04-21**；90 天仅 410 下载；已 8 个月无提交/发布 | Rust 声明式宏 DSL；非侵入式；有中文文档 | 自有 Painter，默认 wgpu GPU 渲染 | README 自述文字/IME "usable but rough stage"、20+ widget 均粗糙 API 不稳；**排除** |
| *GPUI（zed）* | *见同事专章* | *见同事专章* | *本文未独立核实* | *GPU 自绘 Rust UI 框架* | *见同事专章* | *仅在 §5 总表留引用行，不重复深挖* |
| *Rune（anomalyco/rune）* | *见同事专章（2026 新框架）* | *见同事专章* | *本文未独立核实* | *见同事专章* | *见同事专章* | *仅在 §5 总表留引用行，不重复深挖* |

> 下载量说明：crates.io API 的 `recent_downloads` 为近 90 天口径；`recent_downloads` 包含 CI/镜像/间接拉取，不等于真实用户数。stars 与下载均为 2026-12-22 快照。

---

### 2.1 iced 0.14（iced-rs/iced）— MIT、Elm 架构、IME 已入 0.14

**版本与发布节奏【实】**

- `iced 0.14.0` 发布于 **2025-12-07**；此前 `0.13.0` 2024-09-18、`0.13.1` 2024-09-19、`0.12.0` 2024-02-15。大版本间隔约 8–15 个月；0.14 发布后至 2026-12-22 **没有 `iced` 0.14.1 或 0.15.0 正式版**。
- **是否有后续版本**：有维护性补丁，但没有新的 feature release：
  - `iced_winit 0.14.1` 发布于 **2026-09-13**；`iced_tiny_skia 0.14.1` 发布于 **2026-09-06**。我下载并 diff 了 0.14.0/0.14.1 的 crates 源码：`iced_winit` 只在 `src/lib.rs` 改了事件循环的 `ControlFlow::WaitUntil` 定时判断（约 +4/−3 行）；`iced_tiny_skia` 只改了缓存/变换顺序（`layer.rs`、`lib.rs`）。均为 bugfix，无新功能。
  - `iced_wgpu` 仍为 0.14.0；`iced` 门面仍为 0.14.0（其依赖 `iced_winit ^0.14.0`，`cargo update` 可拉到 0.14.1 补丁）。
  - GitHub `iced-rs/iced` 的 master `Cargo.toml` 已是 **`version = "0.15.0-dev"`、`rust-version = "1.93"`**，工作区依赖出现 `wgpu = "30"`、`vello_cpu = "0.4"`、`iced_vello_cpu`、`iced_test`、`arboard 3.6`、重写中的 devtools/comet 等；crates.io 上没有 0.15 alpha/rc。CHANGELOG 最新条目仍是 `[0.14.0] - 2025-12-07`（未跟踪 unreleased）。
  - 结论：**0.14 到 2026 年底没有后续功能版本；补丁仅 9 月两枚子 crate；0.15 正在 master 开发但发布日未公布。** 若 Imee 现在基于 0.14 开发，需预期下一次大版本升级（0.15 的 wgpu 30、vello_cpu 等变化）。
- 维护活跃度：GitHub 32,361 stars；commits Atom 最新 2026-12-11（"Update cryoglyph with atlas grow optimization"），12 月上旬仍在合 PR；90 天下载 1,181,749；总下载 3,978,383。
- 许可：**MIT**（crate 元数据与仓库 Cargo.toml）；可闭源/商业分发，保留版权与许可声明即可，无版税/署名展示要求。
- MSRV：`iced 0.14.0` 的 `rust-version = "1.88"`；本机 1.99.1 满足。

**范式与渲染【实】**

- README：受 Elm 启发（State / Messages / View logic / Update logic）；0.14 新增 Reactive rendering、Time travel debugging、`Animation`、headless/E2E testing、hot reloading、markdown、table/grid、float/pin 等。
- README 自述："**Iced is currently experimental software.**"（1.0 之前 API 仍会 breaking；大版本迁移需预算）。
- 渲染：`iced_wgpu`（wgpu 27；README 列 Vulkan、Metal、DX12）+ `iced_tiny_skia`（tiny-skia 0.11 + softbuffer 0.4 软件渲染）。`iced` 默认 features：`wgpu, tiny-skia, crisp, web-colors, thread-pool, linux-theme-detection, x11, wayland`；Windows 上可关默认、只留所需渲染器。文本：`iced_graphics` 依赖 `cosmic-text 0.15`；`font_system()` 用 `cosmic_text::FontSystem::new_with_fonts([Iced-Icons, 可选 FiraSans])` 初始化，并由 fontdb 枚举系统字体；`iced_runtime::font::load(bytes) -> Task<Result<(), Error>>` 提供公共字体加载 API，`Font::with_name` / `Family::Name` 可按名称选用（`iced_core::font`）。
- 平台优先级：跨平台（Windows、macOS、Linux、Web），**不是 Windows 优先**；Windows 用 winit 窗口 + wgpu 的 DX12 后端（或 tiny-skia 软件），GPU 驱动/远程桌面/虚拟机兼容性需实测。

**Windows 中文 / IME 现状【实 + 推断】**

- 0.14.0 CHANGELOG 明列 **"Input method support. #2777"**，是同版本 headline 级新增。`iced_winit 0.14.1` 源码 `src/conversion.rs`：`WindowEvent::Ime` → `Event::InputMethod`，分别映射 `Ime::Enabled → Opened`、`Ime::Preedit(content,size) → Preedit`、`Ime::Commit(content) → Commit`、`Ime::Disabled → Closed`；`src/window.rs` 调用 winit 的 `set_ime_allowed(true/false)`、`set_ime_cursor_area(...)`、`set_ime_purpose(...)`；`iced_core/src/input_method.rs` 定义 `InputMethod::Enabled/Disabled { cursor, purpose, preedit }`；`iced_widget` 的 **`text_input.rs`、`text_editor.rs`、`combo_box.rs`** 都接入了 `request_input_method`/`InputMethod` 事件。即：**单行输入、多行编辑器、下拉可编辑框都支持 IME 预编辑/提交**（AI 助手的多行输入有对应支持）。
- 正向实测证据：PR #2777 的 issue #1801 评论明确写 **"#2777 add input method support(confirm windows11+weasel, arch+(x)wayland+fcitx5-rime)"**——Windows 11 + Weasel（Rime 前端）实机确认。这对 Imee 生态相关（Rime 用户），但不等于微软拼音/搜狗/QQ 拼音全部通过。
- 仍开放的 Windows 风险：
  - **#3189 "Windows Japanese IME conversion pop-up behaves strangely"**：OPEN，创建 2026-01-09、更新 2026-01-25；截至 2026-12-22 **0 条评论**；现象包括 Alt-Tab 后首字符出现在小白框、Win+Space 切语言后日文转换弹窗跑到屏幕右下角等，用户自述触发不稳定。**未关闭、未被维护者回复**。这是 Windows 上 IME 候选/转换窗定位仍不稳的直接证据（日文 IME；中文 IME 是否同样受影响未核实）。
  - **#3525 "Allow opting out of the platform IME for text input widgets"**：OPEN，2026-10-30；提 issue 的是一位越南语输入法作者：`TextInput`/`TextEditor` 聚焦时总是请求启用平台 IME，`Disabled.merge(Enabled)` 得到 `Enabled`，自定义输入法/预览框无法关闭系统 IME，只能改源码或自写 widget。**对 Imee 的启示**：设置页里若存在"在这里试打/实时预览"且希望由 Imee 自己的引擎接管组字的输入框，iced 目前没有公开的 per-widget opt-out；普通设置字段则正需要系统 IME。当前 Imee 设置是否包含此类预览框、AI 面板是否需要接管组字，需产品确认（推断为潜在坑）。
  - #3258（Linux fcitx5 候选窗错位，#2918 引入）2026-04-19 CLOSED，提交者调查后称是 COSMIC 特定问题；不作为 Windows 风险。
  - #2843 "CJK input method not works with WASM" OPEN（2026-08-03 更新）——Web 构建的 IME 问题，与 Windows 原生无关但说明 IME 覆盖不均。
  - #3185 "InputMethod is NOT compatible with animation" 2026-01-07 已关闭。
- 中文显示：cosmic-text/fontdb 会加载系统字体并做字形回退；但默认 UI 字体族与中文观感、粗体/等宽/CJK 回退、自定义 `msyh.ttc` 通过 `font::load` 加载后按家族名选择、私有字体的进程内加载（Imee 当前直接读字节，iced 的 `load_font` 是全局 FontSystem）都**需要 PoC 实测**；本次未在 Windows 跑 iced 示例，因此"中文显示无问题"只能标 **【推】/部分【未】**。
- 输入相关：`iced_winit` 支持剪贴板（`window_clipboard`，Linux 下 wayland/x11 feature）；AI 助手的图片粘贴需自行处理（iced 0.14 有 `image`/`clipboard` 基础，但图片剪贴板、全局热键、`WM_COPYDATA` 原生提交需继续用 Win32 代码）；`rfd` 可继续用。

**无障碍【实】**

- 未集成 AccessKit；**#552 "Implement accessibility support"** 自 2020-08-23 开放，更新至 2026-02-04 仍 OPEN（评论建议用 AccessKit）；**#489 "In native UI, cannot focus most widgets, control them via keyboard, or tab between widgets"** 自 2020-08-23 开放，更新至 2026-05-24 仍 OPEN；#809 "Add an accessibility doc" 仍 OPEN。结论：**iced 目前不具备可交付的屏幕阅读器/无障碍支持**；键盘 Tab 焦点也有已知缺口。若 Imee 对无障碍有验收要求，iced 直接不合格。

**生态 / 文档 / 学习成本**

- 官方 `iced` book（iced.rs）、大量 examples、`iced_aw 0.14.1`（2026-04-27，额外 widgets）、`iced_layershell 0.19.1`（Linux 层壳，与 Windows 无关）；0.14 自带 headless/E2E testing、devtools/comet、time-travel，工程化能力在候选里最好之一；社区大（Zulip/Discord）。
- 学习成本：Elm 风格强制把 UI 状态收敛为 Model + Message + update，对熟悉 egui 立即模式的团队是**范式切换**，不是 API 替换。3900 行 egui 设置页的每个控件、弹窗、文件选择、拖拽/滚动、快捷键录入、后台任务回调都要改写为消息/订阅；AI 助手的多行文本、图片、流式输出、热键、原生提交也要重做 UI 层。Win32 辅助模块（`clipboard.rs`、`hotkeys.rs`、`context.rs`、`provider.rs`）可部分复用，但整体是"重写一个应用"的量级。

**对 Imee 的具体优劣**

- 优点：MIT 最干净；纯 Rust 原生自绘、不引入 WebView/.NET/JS；0.14 IME 真实存在并覆盖 text_input/text_editor/combo_box；wgpu + tiny-skia 双渲染器给无 GPU/远程桌面回退空间；字体 API 支持加载字节与按家族名选用；社区/文档/测试工具强；发布节奏慢但仓库活跃，0.15 在推进。
- 缺点/风险：0.14.0 已发布一年、无同系列 feature 补丁，遇到 bug 可能要等 0.15 或自打补丁；0.15-dev 已知会动 wgpu 30 / vello_cpu；Windows IME 仍有一个未处理的日文转换窗 issue 且中文微软拼音/搜狗未核实；无 per-widget IME opt-out；无障碍缺位；重写成本最大；wgpu 路径引入 GPU 依赖（虽有软件回退）。

**来源**：<https://crates.io/crates/iced>、<https://crates.io/crates/iced/0.14.0>、<https://crates.io/crates/iced_winit/0.14.1>、<https://crates.io/crates/iced_tiny_skia/0.14.1>、<https://crates.io/crates/iced_aw>、<https://github.com/iced-rs/iced>、<https://github.com/iced-rs/iced/releases/tag/0.14.0>、<https://raw.githubusercontent.com/iced-rs/iced/master/README.md>、<https://raw.githubusercontent.com/iced-rs/iced/master/CHANGELOG.md>、<https://raw.githubusercontent.com/iced-rs/iced/master/Cargo.toml>、<https://github.com/iced-rs/iced/pull/2777>、<https://github.com/iced-rs/iced/issues/3189>、<https://github.com/iced-rs/iced/issues/3525>、<https://github.com/iced-rs/iced/issues/552>、<https://github.com/iced-rs/iced/issues/489>、<https://github.com/iced-rs/iced/issues/1801>、<https://github.com/iced-rs/iced/issues/3258>、<https://github.com/iced-rs/iced/issues/2843>、<https://github.com/iced-rs/iced/commits.atom>、crates 源码 `iced-0.14.0`/`iced_winit-0.14.1`/`iced_tiny_skia-0.14.1`/`iced_graphics-0.14.0`/`iced_core-0.14.0`/`iced_widget-0.14.0`/`iced_runtime-0.14.0`（static.crates.io 下载核对）。

---

### 2.2 Slint 1.19（slint-ui/slint）— 成熟、无障碍默认开，但许可是前提

**版本与发布节奏【实】**

- `slint 1.19.1` **2026-11-24**（1.19.0 2026-11-16）；近一年：1.18.1 2026-09-21、1.18.0 2026-09-16、1.17.1 2026-07-07、1.17.0 2026-06-24、1.16.1 2026-04-23、1.16.0 2026-04-16。约每 1–2 个月一版，patch 响应快。
- GitHub `slint-ui/slint` 25,092 stars；commits Atom 最新 2026-12-22（访问当天仍有提交）；90 天下载 1,778,111；`slint` crate `rust-version = "1.95"`（本机 1.99.1 满足）。
- 许可元数据：crate 1.19.1 为 `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`。注意：**仓库 master 的 `LICENSE.md` 已把商业许可写为 `LicenseRef-Slint-Software-4.0`**（并在 `LICENSES/` 下）；1.19.1 发行包仍标 Software-3.0。master 领先于 crates 发布；采用前应锁定具体版本并核对随附 `LICENSES` 文本。

**许可与商业条件【实，非法律意见】**

- 官方 `LICENSE.md`（master）：Slint 框架三重许可，任选其一：
  1. **Royalty-free 2.0**（`LicenseRef-Slint-Royalty-free-2.0`）：允许免版税用于**专有**桌面/移动/Web 应用；**不含 embedded systems**；要求署名二选一：(a) 在可从顶层菜单到达的 "About" 界面显示 `AboutSlint` widget；若没有此类界面，则在启动闪屏（Splash Screen）显示；或 (b) 在可下载二进制的公开网页上显著展示 **MadeWithSlint** 徽标。不得单独分发/公开 Slint 本身（须集成进应用）；不得分发暴露 Slint API 的应用；不得移除许可声明。
  2. **GPL-3.0-only**：可免费用，但按 GPLv3 义务分发。
  3. **商业许可**（1.19.1 标 Software-3.0，master 标 Software-4.0）：用于不想署名、或 embedded 等场景；见 <https://slint.dev/pricing>。
- 定价页（2026-12-22 抓取）展示的免费与付费档：`GPLv3` $0；`Individual` $0（"One person, for their own projects"，专有、无版税、每年含 100 台设备）；`Royalty-free` $0（专有桌面/移动/Web 应用且展示 #MadeWithSlint；不含 embedded）；付费档 `Micro` / `Small Enterprise` / `Enterprise` 等按人数与年营收分档（如 <10 人且 ≤EUR 2M/年、<50 人且 ≤EUR 10M/年），含不同设备数/永久回退许可/支持。具体资格与设备口径以官方为准（页面较密集，建议直接问 Slint）。
- 第三方（非 Slint 框架）如文档/示例为 MIT，部分资产/第三方保留各自许可；`slint-build` 同为三重许可。

**渲染、范式与平台【实】**

- 范式：`.slint` 声明式 DSL，AOT 编译（`slint-build`）生成 Rust 代码；Rust 侧通过属性/回调/`Model` 绑定；有 `slint-interpreter` 解释器（1.19.1 同日发布）用于动态加载。响应式属性绑定 + 保留式场景。
- 默认 features（crates.io `slint 1.19.1`）：`std, backend-default, renderer-femtovg, renderer-software, accessibility, compat-1-2, system-tray`。渲染选项：`femtovg`（OpenGL ES 2.0）、`software`（CPU）；可选 `renderer-skia`、`renderer-skia-opengl`、`renderer-skia-vulkan`、`renderer-skia-software`、`renderer-femtovg-wgpu`、`renderer-vello`（feature 名）。`i-slint-backend-winit 1.19.1` 依赖含 `winit`、`accesskit`、`accesskit_winit`、`windows`、`muda`、`arboard`、`glutin`/`glutin-winit`、`softbuffer`、`femtovg`/`skia` 渲染器。
- Windows：README 首屏展示 Windows 上的 Gallery 截图；使用 winit 后端；Windows 是桌面三大平台之一（另外重点面向 embedded/Linux 与移动）。默认 `femtovg` 需 OpenGL ES 2.0 驱动，远程桌面/虚拟机/老旧显卡上需验证；有软件渲染回退。商业/闭源桌面应用可用（见许可）；**Windows 实机稳定性和中文渲染本次未亲自跑，标【未】/【推】**。

**IME / 中文【实（issue 证据）】**

- 内置 `TextInput` 支持 IME 预编辑/提交（AccessKit、IME 相关 issue 均围绕 TextInput 的 preedit/组字）。
- 2026 年开放问题：
  - **#10861 "The last character is dropped when the window loses focus during IME composition in LineEdit"**：OPEN，创建 2026-02-24、更新 2026-12-10（跨平台/未限定 Windows）。
  - **#15608 "TextInput: preedit is drawn like a selection with no underline, and a wrapped preedit can't be underlined..."**：OPEN，创建 2026-12-16、更新 2026-12-18（预编辑视觉/下划线细节）。
  - Android IME 一批：#15368、#15659、#15605、#14968 等（非 Imee 当前目标）。
- 中文显示：**#14829 "Windows: Simplified Chinese characters show as boxes through font fallback (falls back to a Japanese font)"**，创建 2026-11-08、更新 2026-11-09，状态 **CLOSED**——Windows 简体中文回退到日文字体/方框的问题在 2026-11 刚修复，选用 1.19.x（11-16 之后）更稳；但这也说明 Slint 的 Windows CJK 字体回退是近期才补的。#2563 "CJK glyphs are not rendered in WASM builds" 自 2023 开放、2026-12-18 更新，仅影响 WASM。
- **结论**：Slint 的 IME 是"有正式支持且持续修补"，未发现"完全不能输中文"的开放大问题；但预编辑下划线/失焦丢字等细节仍开放，Windows 微软拼音/搜狗输入法的实际手感未核实。

**无障碍【实 + 推】**

- `accessibility` 是默认 feature；后端依赖 `accesskit`/`accesskit_winit`；2026-12 仍有活跃的无障碍语义 issue：#14965（table/grid row/cell/header/indices/sort 语义）、#15532（Flickable 滚出可视区的 item 被标记 hidden，辅助技术无法到达）、#15505（无 collapse action，只能展开不能收起）、#15239（Material 组件 Switch/SegmentedButton/ListTile/TextField 的无障碍）。结论：Slint 有真实、默认开启的 AccessKit 集成并在持续补语义；表格/可滚动区域等仍有缺口；Windows 讲述人实测 **未核实**。在候选里属于第一梯队（与 Vizia 的 AccessKit 声明、Xilem/Masonry 同级，显著优于 iced/egui 基线）。

**生态 / 文档 / 学习成本**

- 官方文档、示例、SlintPad 在线预览、VS Code 扩展、live preview；支持 Rust/C++/JS/Python；对设计师/前端友好（类 QML 的声明式）。商业支持/培训/移植服务可购买。
- 第三方 Rust widget 生态明显小于 egui/iced；自定义控件/复杂交互需要写 `.slint` 或 Rust 扩展；编译期代码生成与 `slint-build` 增加构建链；`femtovg`/Skia 依赖使二进制很可能比纯 egui（glow）大（具体数值**未核实**，Skia 尤其大）。团队只有 egui 经验时，要同时学 DSL + 属性绑定 + 编译模型。

**对 Imee 的具体取舍**

- 优点：发布稳定且新；Windows 桌面 + 商业闭源经验丰富（厂商主打的即 desktop/mobile/embedded）；IME 已支持且在被修；**AccessKit 默认开启**；默认渲染含软件回退；声明式对复杂设置页/主题/动画更省心；可解释器动态加载 `.slint`（理论上可做热更新 UI，但 Imee 已有自己的热替换边界，不需要）。
- 缺点/风险：非 MIT；MIT-only 发行或不愿加署名的开源项目必须做许可决策；GPL 路线改变发行物许可；默认 OpenGL 后端的兼容性；DSL 学习 + 全量重写；生态/第三方组件小；许可证文本版本在 master 与 crates 之间不一致（Software-4.0 vs 3.0），采购/合规需按具体版本核对。
- 定位：**若 Imee 愿意把"署名/商业许可"当作可接受的产品决策，Slint 是比 iced 更稳的工程选择（更新更快、无障碍更好）；若坚持纯 MIT、零署名、不买许可，则直接排除。**

**来源**：<https://crates.io/crates/slint>、<https://crates.io/crates/slint/1.19.1>、<https://crates.io/crates/i-slint-backend-winit/1.19.1>、<https://crates.io/crates/slint-interpreter>、<https://github.com/slint-ui/slint>、<https://github.com/slint-ui/slint/releases>、<https://raw.githubusercontent.com/slint-ui/slint/master/README.md>、<https://raw.githubusercontent.com/slint-ui/slint/master/LICENSE.md>、<https://raw.githubusercontent.com/slint-ui/slint/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md>、<https://slint.dev/pricing>、<https://github.com/slint-ui/slint/issues/10861>、<https://github.com/slint-ui/slint/issues/15608>、<https://github.com/slint-ui/slint/issues/14829>、<https://github.com/slint-ui/slint/issues/2563>、<https://github.com/slint-ui/slint/issues/14965>、<https://github.com/slint-ui/slint/issues/15532>、<https://github.com/slint-ui/slint/issues/15505>、<https://github.com/slint-ui/slint/commits.atom>。

---

### 2.3 Dioxus 桌面（DioxusLabs/dioxus）— Rust 写 RSX，但桌面仍跑 WebView

**版本、许可与维护【实】**

- crates.io：`dioxus` 稳定 **0.7.10（2026-07-30）**；`0.8.0-alpha.0` 2026-05-19 → `alpha.1` 2026-07-31 → `alpha.2` 2026-10-14 → `alpha.3` 2026-10-16 → **`0.8.0-alpha.4` 2026-11-27**；`dioxus-desktop`、`dioxus-native` 同步同版本。更早稳定版 0.7.9（2026-05-08）、0.7.8（2026-05-07）。
- GitHub Releases Atom：**`v0.7.12` 2026-12-10、`v0.7.11` 2026-11-27、`v0.8.0-alpha.4` 2026-11-27**；但 crates.io 直接查询 `dioxus`/`dioxus-desktop`/`dioxus-native` 的 `0.7.11`、`0.7.12` 均 **HTTP 404**（2026-12-22）。即 GitHub tag/release 与 crates.io 发布不同步（原因未核实：可能这些 tag 主要对应 CLI/其他 crate）；若要用最新稳定修复，可能需跟 git 或确认发布范围。
- 许可 **MIT OR Apache-2.0**；仓库 40,238 stars；最新提交 2026-12-22；90 天下载 1,806,203。
- 关键依赖：`dioxus-desktop 0.7.10` 正常依赖含 **`wry ^0.53.5`、`tao ^0.34.0`、`tray-icon ^0.21.0`、`global-hotkey ^0.7.0`、`tokio ^1.48`**。对比 Tauri 2.13 同期用 `wry 0.58.2`、`tao 0.38.0`：Dioxus 桌面的 WebView 宿主栈明显更旧。

**范式与渲染【实】**

- React 风格 RSX 组件、hooks、signals；Rust 全栈框架（Web/Desktop/Mobile/Server Functions/CLI `dx`）。README："Build for web, desktop, and mobile... React-like"；宣传 "Render using Webview or - experimentally - with WGPU or Freya (Skia)"；"Portable <3mb binaries"（营销口径，不含 WebView2 运行时）。
- 官方 Desktop 指南：*"Apps built with Dioxus desktop use the system WebView to render the page. This makes the final size of application much smaller than other WebView renderers (typically under 5MB)."* 同时说明 Rust 原生运行但浏览器 API 不可用、WebGL/Canvas 不易用，原生系统 API 需桥接。即：**`dioxus-desktop` = 系统 WebView（Windows 上 WebView2）**。
- 原生渲染路线：`dioxus-native` crate 存在，对应 Blitz（模块化 HTML/CSS 渲染引擎，Vello/wgpu）；Blitz README 自述 **beta**，可渲染很多无 JS 网站，但仍是 beta；"The git versions of Dioxus Native currently depend on Dioxus `0.8.0-alpha.3` from crates.io"；README 展示 "Experimental Native Renderer"（需 `dx serve --platform native` 类实验开关，未逐字核实）。结论：**Dioxus 的"原生"仍是 0.8 alpha 上的实验路线，不是可托付的设置应用底座。**
- 无障碍：Blitz/`blitz-shell` 集成 AccessKit（Blitz README）；WebView 路线的无障碍取决于 WebView2/Chromium 与网页语义，Dioxus 侧未核实。

**IME / 中文【实 + 未】**

- WebView 路线：文本输入在 Chromium/WebView2 内完成，理论上是浏览器级 IME 支持；但本次未找到 Dioxus WebView 下 Windows 中文 IME 的实测证据，**标未核实**。
- Dioxus issue #5246 **"Inline IME stops working when moving window"**：OPEN，创建 2026-01-20、更新 2026-01-22（仅 1 条搜索结果；具体平台/场景未读正文，标未核实）。说明 WebView 内嵌场景的 IME 仍有边界问题。
- 开发语言：RSX 是 Rust 宏 DSL，不要求写 JS（但可调用 web API/JS）；团队若只熟 Rust，学习曲线比 React 平缓；但调试仍涉及 WebView DevTools。

**对 Imee 的取舍**

- 若走 WebView 路线，Dioxus 的优势是"全 Rust 写界面 + 热重载 + 桌面/移动统一"；但 Imee 只需 Windows 设置 + AI 助手两个小工具，Dioxus 的全栈/多端能力用不上，却要承担：WebView2 运行时/离线包体（同 §2.4）、旧 wry/tao、稳定 crates 与 GitHub tag 脱节、0.8 alpha 与原生渲染实验性。
- **结论：不进入 Imee 第二轮 PoC。** 只有在"团队决定做 Web 前端且必须 Rust-only 写 UI"时才考虑 Dioxus；即便如此，也建议先评估 Tauri（生态/文档/发布节奏/WebView 栈更新）。作为观察项留意 `dioxus-native`/Blitz 何时到稳定版。

**来源**：<https://crates.io/crates/dioxus>、<https://crates.io/crates/dioxus-desktop/0.7.10>、<https://crates.io/crates/dioxus-native>、<https://crates.io/crates/blitz>、<https://github.com/DioxusLabs/dioxus>、<https://github.com/DioxusLabs/dioxus/releases>、<https://raw.githubusercontent.com/DioxusLabs/dioxus/main/README.md>、<https://dioxuslabs.com/learn/0.7/guides/platforms/desktop/>、<https://raw.githubusercontent.com/DioxusLabs/blitz/main/README.md>、<https://github.com/DioxusLabs/dioxus/issues/5246>、<https://github.com/DioxusLabs/dioxus/commits.atom>。

---

### 2.4 Tauri 2.13（仅作 WebView 路线对照）

**版本、许可、维护【实】**

- `tauri 2.13.1` **2026-12-12**；`2.13.0` 2026-11-28、`2.12.7` 2026-11-18、`2.12.6` 2026-11-16；`3.0.0-alpha.7` 2026-12-13（alpha，未评估）。`wry 0.58.2`（2026-11-26）、`tao 0.38.0`（2026-11-24）、`webview2-com 0.39.1`（2026-03-11）。`tauri` 的 `rust-version = "1.95"`。
- 许可 **Apache-2.0 OR MIT**；仓库 113,977 stars；最新提交 2026-12-22；90 天 25,288,817 下载。Architecture 是前端 web 资源 + Rust 后端（commands/IPC、sidecar、插件）。
- Tauri 3 alpha 的 release feed 里出现 `tauri-runtime-cef v3.0.0-alpha`（2026-12-13），提示未来可能支持 CEF 运行时；alpha 阶段，本文未核实、不纳入结论。

**WebView2 依赖与离线/体积（Tauri 官方文档，2026-12-22 抓取）【实】**

<https://v2.tauri.app/distribute/windows-installer/>：

| `webviewInstallMode` | 安装时需联网？ | 安装包额外体积 | 文档备注 |
| --- | --- | --- | --- |
| `downloadBootstrapper`（默认） | **是** | 0 MB | 下载 bootstrapper 并运行；不推荐用于 Win7 MSI |
| `embedBootstrapper` | **是** | ~1.8 MB | 嵌入 bootstrapper，提升 Win7 兼容 |
| `offlineInstaller` | **否** | **~127 MB** | 嵌入 WebView2 安装器，"Recommended for offline environments" |
| `fixedVersion` | 否 | **~180 MB** | 嵌入固定版本 WebView2 运行时 |
| `skip` | 否 | 0 MB | 不安装 WebView2；不推荐 |

- 文档注释：*"On Windows 10 (April 2018 release or later) and Windows 11, the WebView2 runtime is distributed as part of the operating system."* 即多数 Win10 1803+/Win11 机器自带运行时；但**并非所有 Windows 都保证**（旧版 Win10、LTSC、Server、精简/离线镜像等）；<https://v2.tauri.app/reference/webview-versions/> 称 WebView2 支持 Windows 7 及以上、Windows 11 预装，较旧系统由 Tauri 安装器负责安装；<https://v2.tauri.app/start/prerequisites/> 提示 Win10 1803+ 已自带可跳过。具体机器分布需 Imee 自己统计，**未核实**。
- WebView2 是微软专有运行时（随 Edge 更新）；即使 Tauri 本体 MIT/Apache，分发/依赖 WebView2 受微软条款约束（**未逐字核对微软再分发条款，标未核实**）。
- 运行时占用：WebView2 会拉起 `msedgewebview2.exe` 多进程，内存/启动延迟通常高于 egui 自绘单进程（【推】，本次未实测）；Tauri 官方"App Size"页面的营销口径通常只算应用二进制，不含系统运行时。

**IME / 中文 / 原生感**

- WebView2 基于 Microsoft Edge/Chromium，浏览器级 IME 组合/候选窗成熟（【推】，基于 Chromium 生态，未在 Imee 内实测）；在嵌入的 Tauri/Dioxus 窗口里，中文输入法候选窗定位/焦点切换的边界问题需实测（Dioxus #5246 即一例）。
- 原生感：设置窗口是 Chromium 渲染而非 Rust 自绘/Win32 控件；要做 Windows 原生标题栏、深色模式、托盘、拖放、全局热键、文件对话框、剪贴板图片等需 Tauri 插件/自写命令/额外依赖；与 Imee 当前 egui 自绘 + Win32 模块的"轻"路线相悖。对"输入法设置工具"而言，用户预期是 Win32 原生或接近原生的小窗口；WebView 的启动白屏/字体/缩放/滚动条细节很容易"不像输入法配套"。

**对 Imee 的具体结论**

- 若 Imee 要做一个**富交互的在线词库市场/可视化仪表盘**且允许联网/系统运行时，Tauri 可以单独立项；但作为**替换现有 egui 设置 + AI 助手**的方案，它把 24.75 MB 的离线自包含安装包变成"至少 +127 MB 离线（约 150+ MB）"或"依赖用户机器已有 WebView2 + 安装时联网"，并引入前端构建链与第二语言。**不推荐、不进入 PoC；仅在"必须用 Web 技术"时作为对照基准。**

**来源**：<https://crates.io/crates/tauri>、<https://crates.io/crates/wry>、<https://crates.io/crates/tao>、<https://github.com/tauri-apps/tauri>、<https://v2.tauri.app/distribute/windows-installer/>、<https://v2.tauri.app/reference/webview-versions/>、<https://v2.tauri.app/start/prerequisites/>、<https://github.com/tauri-apps/tauri/commits.atom>。

---

### 2.5 Makepad（makepad/makepad）— 仓库活跃，crates.io 停在 1.0.0（2025-05-13）

- 版本【实】：`makepad-widgets 1.0.0` **2025-05-13**；`makepad-platform 1.0.0` 同日；更早 0.9.x 2025-05-12、0.6.0 2023-09-21。crates.io `updated_at` 为 2025-05-13；90 天下载仅 3,527，总下载 22,842。
- 仓库【实】：`makepad/makepad` 7,666 stars；commits Atom 最新 2026-12-02（"Workspace, cargo-makepad and docs" 等 5 条同日提交）；GitHub releases：`release-2026-11-06.5 devhub`、`.4`、`.3`、`.2`、`release-2026-11-06`（2026-11-06）。**仓库有 2026 年发布 tag，但 crates.io 的 `makepad-widgets` 未跟进更新**（可能发布到其他渠道/git 依赖，原因未核实）。使用最新代码需 git 依赖或自行 vendor，无法靠稳定 crates 获得 2026 修复。
- 许可 **MIT OR Apache-2.0**；90 天 3,527 下载；仓库简介：*"Makepad is a creative software development platform for Rust that compiles to wasm/webGL, osx/metal, windows/dx11 linux/opengl"*（把 osx/metal 列在最前）；当前 README 首句已改为 *"an AI-accelerated application and game development environment for Rust"*，并宣传 3D/游戏/AI 后端/Quest 等大量方向。定位明显超出"设置应用 widget 库"。
- 范式/渲染【实】：自研 `live_design!` DSL + Rust；自有 shader/GPU 渲染栈；DX11 在 Windows 上受支持。文档/示例风格偏创作者与图形，GUI 控件/表单类资料较少。
- 中文/IME【实】：#591 "The Text_input doesn't support Chinese input on the Linux platform"（2024-11-12 创建，2026-09-28 关闭）；#795 "Cannot input with fcitx on Linux"（2025-09-23→2026-09-28 关闭）；#1627 "apps/browser: typing into a web page inserts no text on macOS..."（2026-12-18 新开）。可见 IME/中文直到 2026 年才在 Linux 侧补齐；**Windows 中文 IME 无证据，标未核实**。
- 无障碍：未找到 AccessKit 或系统无障碍支持的证据（**未核实/很可能无**）。
- 学习成本/生态：小；AI/游戏/图形方向重；release 与 crates 脱节。
- **对 Imee：直接排除**。硬理由：① 稳定依赖链停更约 19 个月而仓库大改，必须跟 git；② 无 Windows 中文 IME 与无障碍证据；③ 文档/控件生态与表单设置页需求不匹配；④ 定位从 UI 工具链扩展到游戏/AI 环境，方向稳定性风险。

**来源**：<https://crates.io/crates/makepad-widgets>、<https://crates.io/crates/makepad-platform>、<https://github.com/makepad/makepad>、<https://github.com/makepad/makepad/releases>、<https://raw.githubusercontent.com/makepad/makepad/main/README.md>、<https://github.com/makepad/makepad/issues/591>、<https://github.com/makepad/makepad/issues/795>、<https://github.com/makepad/makepad/issues/1627>、<https://github.com/makepad/makepad/commits.atom>。

---

### 2.6 Freya（freya-rs/freya）— Skia 原生 + 活跃的 IME 修补，但 0.6 仍是 alpha

- 版本【实】：稳定 `0.5.4` **2026-11-22**；`0.6.0-alpha.5` **2026-12-13**（alpha.1 2026-11-15、alpha.2 2026-11-22、alpha.3 2026-11-29、alpha.4 2026-12-06、alpha.5 2026-12-13）——迭代极快，0.6 API 尚在变动。crates.io `freya` 90 天下载 20,848；总下载 62,988。
- 许可 **MIT**；仓库 3,518 stars；commits Atom 最新 2026-12-22（`fix(winit): Use physical position for ime (#2731)` 等），IPC/组件迭代密集。
- 渲染/范式【实】：原生声明式 GUI（Dioxus 风格组件/hooks/signals）；Skia 渲染（Dioxus README 标 "Freya (Skia)"；Freya README 致谢 rust-skia 团队托管其特性组合的预编译 skia 二进制，并提及 SVG/图片渲染优化）；README 另有 "HTML Rendering ... powered by Blitz" 章节（可嵌 HTML/CSS 内容）。Windows 注意：README 警告 `windows-gnu` 工具链可能编译报错（指向 issue #794），**Windows 建议 MSVC 工具链**；是否 100% 支持未实机核实。
- IME/中文【实】：
  - **#2730 "IME candidate window opens at the wrong position when the display scale is not 100%"**：CLOSED，创建 2026-12-22、当天修复（提交 #2731 改用物理坐标）——说明高 DPI 下 IME 候选窗定位直到 2026-12-22 才修。
  - **#2608 "Input: IME caret does not follow Left/Right on Windows"**：CLOSED，2026-11-23 创建、2026-11-24 关闭——Windows 上 IME 插入符不跟随左右键，刚修。
  - **#2248 "CodeEditor does not display IME preedit text"**：OPEN，2026-09-07 创建、2026-11-23 更新——代码编辑器的预编辑仍不显示。
  - 结论：Freya 在 2026 Q4 正密集修 Windows IME/DPI 边界，方向积极但成熟度不足；中文显示走 Skia，字体回退/中文观感未核实。
- 无障碍【未】：README 仅在致谢里提 "improving accessibility and rendering"，未见系统 AccessKit 集成或验收证据；标未核实。
- 对 Imee：外观表现力最强（Skia），如果未来想做更精致的动画/主题可关注；但 0.6 alpha、生态小、Windows-GNU 坑、IME 2026-12 才修高 DPI 候选窗，**不进第二轮 PoC，列观察名单**（等 0.6 稳定且 MSVC 实机验证）。

**来源**：<https://crates.io/crates/freya>、<https://crates.io/crates/freya-core>、<https://github.com/freya-rs/freya>、<https://raw.githubusercontent.com/freya-rs/freya/main/README.md>、<https://github.com/freya-rs/freya/issues/2730>、<https://github.com/freya-rs/freya/issues/2608>、<https://github.com/freya-rs/freya/issues/2248>、<https://github.com/freya-rs/freya/commits.atom>。

---

### 2.7 Xilem / Masonry 0.5（linebender/xilem）— 实验性、Vello+wgpu、AccessKit

- 版本【实】：`xilem 0.5.0`、`masonry 0.5.0`、`xilem_core 0.5.0` 均 **2026-12-03**；前版 0.4.0 2025-10-29、0.3.0 2025-05-10。许可 **Apache-2.0**；`rust-version = "1.100"`——**本机 rustc 1.99.1 不满足，需先升级工具链**。90 天下载 `xilem` 5,531、`masonry` 7,893；仓库 5,655 stars；最新提交 2026-12-22（活跃）。
- 范式/渲染【实】：README 首句 "**An experimental Rust architecture for reactive UI**"；Xilem 高层响应式 view，Masonry 底层保留式 widget 基础设施（同一仓库发布）；2D 图形 **Vello + wgpu**；**AccessKit** 接入无障碍。README 还写明破坏性变更可能出现在 patch 版本中（"It will not be treated as a breaking change and as such can even happen with small patch releases"）。
- Windows/IME/中文【未】：README 有 "Note that this value is not supported on Windows"（具体语境未核对）；文本输入 widget 在演进（issue #1765 讨论 TextInput 主题/背景色，#1554 讨论分离输入内容与显示）；未找到 Windows 中文 IME 的实测/专门支持证据；标未核实。AccessKit 接入是加分项，但实验性 API + 文本控件未成熟不能用于 Imee。
- 对 Imee：**直接排除（现阶段）**。硬理由：官方自述实验性且 patch 都可能破坏 API；MSRV 1.100 超出当前工具链；没有可验证的 Windows 中文 IME 支持；widget 生态/文档尚不足以承载 3900 行设置页。**仅列长期观察**（若 0.6/1.0 稳定、TextInput+IME 成熟可重评）。

**来源**：<https://crates.io/crates/xilem>、<https://crates.io/crates/masonry>、<https://github.com/linebender/xilem>、<https://raw.githubusercontent.com/linebender/xilem/main/README.md>、<https://github.com/linebender/xilem/commits.atom>、<https://github.com/linebender/xilem/issues/1765>。

---

### 2.8 Floem（lapce/floem）— 仓库日更，但 crates.io 两年未发版

- 版本【实】：`floem 0.2.0` **2024-11-14**（此前 0.1.1 2024-01-13、0.1.0 2023-11-21）；2026-12-22 读取主分支 `Cargo.toml`，`version = "0.2.0"`、`edition = "2024"`、`rust-version = "1.96"`（即主分支仍是未发布的 0.2.0）。90 天下载 7,054；总 49,621。
- 许可 **MIT**；仓库 4,389 stars；最新提交 2026-12-22（每天都有合并 PR），由 Lapce 团队维护、主要服务其编辑器/下游 fork。README 自述 *"The project is still maturing. We will make occasional breaking changes and add missing features on our way to v1."*
- 范式/渲染【实】：细粒度响应式 signals + 保留式视图函数，纯 Rust；**wgpu**，经 vger / vello / AnyRender（README）；Windows/macOS/Linux。
- IME【实】：#1093 "Published 0.2.0: compatible X11 IME bottom-right spot backport route" OPEN（2026-10-27）——下游 fork 希望把 X11 IME 候选窗定位修复 backport 到已发布的 0.2.0；#1024 "IME delete text support in editor" OPEN（2026-01-27）；#1095 "Published floem-winit 0.29.5: first X11 Ctrl+V can miss..."（2026-11-20）。说明 IME 支持由下游 fork/编辑器场景驱动，且已发布 0.2.0 与主分支差距大；**Windows 中文 IME 未核实，无正面证据**。
- 无障碍：未找到 AccessKit/系统无障碍证据（**未核实**）；文档/示例偏少，API 变动大。
- 对 Imee：**直接排除**。硬理由：两年多没有新 crates 发布、主分支仍标 0.2.0，采用只能 git pin；README 明确仍会 breaking；IME/无障碍无可靠保证；不是面向小型 Windows 设置工具的生态。

**来源**：<https://crates.io/crates/floem>、<https://github.com/lapce/floem>、<https://raw.githubusercontent.com/lapce/floem/main/README.md>、<https://github.com/lapce/floem/issues/1093>、<https://github.com/lapce/floem/issues/1024>、<https://github.com/lapce/floem/commits.atom>、<https://raw.githubusercontent.com/lapce/floem/main/Cargo.toml>。

---

### 2.9 Vizia 0.5（vizia/vizia）— Skia + AccessKit，但极小众、中文输入历史弱

- 版本【实】：`vizia 0.5.0` **2026-12-12**；0.4.0 2026-04-23、0.3.0 2025-04-16、0.2.0 2024-11-28、0.1.0 2021-01-17 左右——约一年一版，发布节奏慢。`rust-version = "1.95"`。
- 许可 **MIT**；仓库 2,402 stars；最新提交 2026-12-18（近期有 "Add keyboard and accessibility support across multiple components" 等提交）；90 天下载仅 **1,127**、总 7,740——真实采用量很小。
- 范式/渲染【实】：纯 Rust 声明式 + 响应式（README："Write GUI code in a declarative way in pure Rust (no DSL macros)"；Views derive from application state）；**Skia** 渲染（README："leverages skia ... with optimizations to only draw what is necessary"）；README 称以 **AccessKit** 提供辅助技术无障碍（"Make your applications accessible to assistive technologies such as screen readers, powered by accesskit"）；Windows/Linux/macOS。
- IME/中文【实】：#452 "**The Textbox Unable to input Chinese**" 创建 2024-01-29、状态 CLOSED、最后更新 2026-03-27——中文输入在 2024 年还是坏掉的，直到 2026 年才关闭；未找到 0.5.0 在 Windows 微软拼音下的验证证据（**未核实**）；近期的键盘/无障碍提交表明相关能力仍在补。
- 生态/文档：体量小、教程/第三方组件少；Skia 依赖带来构建/包体成本（未量化，**未核实**）；发布节奏慢于 egui/iced/Slint。
- 对 Imee：**直接排除（本轮）**。硬理由：用户基数与维护带宽太小、发布节奏慢、Windows 中文输入长期坏且刚修、缺 Windows IME 实测。若特别看重 Skia + AccessKit + 纯 Rust 声明式，可放观察名单，但不值得拿 Imee 的设置应用冒险。

**来源**：<https://crates.io/crates/vizia>、<https://github.com/vizia/vizia>、<https://raw.githubusercontent.com/vizia/vizia/main/README.md>、<https://github.com/vizia/vizia/issues/452>、<https://github.com/vizia/vizia/commits.atom>。

---

### 2.10 Ribir（RibirX/Ribir）— 停在 2026-04 的 alpha，自述文字/IME 粗糙

- 版本【实】：最新 `0.4.0-alpha.65` **2026-04-21**；此前 alpha.64 2026-04-14、alpha.63 2026-04-08、alpha.62 2026-03-24、alpha.61 2026-03-17、alpha.60 2026-03-10；稳定版 `0.3.0` 2024-08-26。**GitHub 最新提交也是 2026-04-21**（commits Atom 最新 4 条：04-21、04-17、04-17、04-14），此后约 8 个月无活动/发布。90 天下载 410；总 66,386；1,741 stars。
- 许可 **MIT**；范式：Rust 声明式宏 DSL，非侵入式（non-intrusive），有中文文档/网站；渲染：自有 Painter，默认 wgpu GPU 引擎（path tessellation）。
- README 自述【营，但可用作风险证据】：Text "support basic text typography and IME input, **in a usable but rough stage**"；Widgets "20+ basic widgets, but all are in a **rough stage**, and the API is not stable yet"；生产可用 widget 库尚未形成。Windows 支持表打 ✅（仅说明可编译/运行）。
- IME 历史：#323 "deal with ime(input method editor) event" 2023-04 创建、2023-05 关闭——早期基础支持；无 2026 年的 Windows 中文 IME 验证。
- 对 Imee：**直接排除**。硬理由：alpha 且 8 个月无提交/发布（休眠风险）；自述 IME/文字/控件粗糙、API 不稳；下载量极小（90 天 410）；不适合作为生产输入法设置应用的底座。

**来源**：<https://crates.io/crates/ribir>、<https://github.com/RibirX/Ribir>、<https://raw.githubusercontent.com/RibirX/Ribir/master/README.md>、<https://github.com/RibirX/Ribir/releases>、<https://github.com/RibirX/Ribir/commits.atom>、<https://github.com/RibirX/Ribir/issues/323>。

---

### 2.11 原生 Win32 自绘升级（DirectWrite / Direct2D，或保留 GDI 做增量改进）

> 这不是"换 GUI 库"，而是 Imee 已有路线内的纵向升级。Imee 的候选窗/面板/菜单由独立 `imee-ui-host.exe`（Win32/GDI）绘制，与 egui 设置应用无关；因此应分开决策。
>
> 说明：下文的"保留 GDI 改进"指继续以 Win32 GDI 为基线修补细节（而非引入旧式 GDI+ 托管封装）；"DirectWrite/Direct2D"则是微软现代原生文字/2D 渲染栈。三者是同一路线内的不同档位，不是互斥的 GUI 库。

**两条路线的事实基础【实】**

- 现有 GDI 路径：`docs/ARCHITECTURE.md` 记载 0.1.4 把候选窗/面板/菜单移到 `imee-ui-host.exe`，TSF 保留 GDI 回退；0.1.8/0.2.1/0.3.0 已把 Per-Monitor V2、物理像素、跨宿主 DPI、`AddFontResourceExW(FR_PRIVATE)` 私有字体、设置变更唤醒与重绘都做进现有 GDI 宿主。即：**GDI 路线已经历多轮真实输入场景打磨，风险最低。**
- DirectWrite（DWrite）：Windows 自带文字 API，`DWriteCreateFactory` 创建 `IDWriteFactory`，`IDWriteTextLayout` 做复杂文本布局/断行/字体回退，`IDWriteFontFallback` 处理 CJK 回退，支持 OpenType 特性、ClearType/灰度抗锯齿、可变字体与彩色字体；`IDWriteGdiInterop` 可在 GDI 与 DirectWrite 间互操作（如渲染到 GDI 兼容位图目标），便于在现有 GDI 宿主内渐进替换文字绘制。来源：<https://learn.microsoft.com/en-us/windows/win32/directwrite/direct-write-portal>、<https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-dwritecreatefactory>（2026-12-22 可访问）。
- Direct2D（D2D）：Windows 自带 2D 渲染 API，`D2D1CreateFactory` 创建工厂、硬件加速渲染、抗锯齿几何/渐变/图片/图层；可与 GDI/DXGI 互操作。来源：<https://learn.microsoft.com/en-us/windows/win32/direct2d/direct2d-portal>、<https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-d2d1createfactory>（2026-12-22 可访问）。
- 许可/依赖：DirectWrite/Direct2D 是 Windows 操作系统组件，不引入第三方运行时或开源许可证义务；Rust 通过 `windows` crate 的 `Win32_Graphics_DirectWrite`、`Win32_Graphics_Direct2D`（以及 DXGI/D3D11）features 调用。**Imee 当前根 `Cargo.toml` 的 `windows 0.58` features 未包含这些图形模块**（已核对），新增需改依赖 features（本次研究未改）。最低支持系统：Windows 10/11 均内置（Vista/Win7 需 Platform Update，Imee 目标若是 Win10 1803+ 不构成问题；具体支持矩阵以微软文档为准，**未逐项核实**）。

**对 Imee 的取舍**

| 方案 | 收益 | 成本/风险 | 建议 |
| --- | --- | --- | --- |
| 保留 GDI + 局部改进（现状增强） | 零架构变更；继续用已验证的 ClearType、DPR、私有字体与热替换 | 文字排版/回退/OpenType/彩色字能力有限；高 DPI 下字形一致性需细调；若要阴影/圆角/动画得手绘 | **基线**；继续修已知边角即可 |
| **DirectWrite 文字路径（推荐先做）** | 中文排版/字形质量更好：OpenType、font fallback、hinting/抗锯齿、彩色/可变字体；布局测量更可靠；为未来字体特性铺路 | COM 生命周期；`IDWriteTextLayout`/字体集合/fallback 配置；与现有 GDI 分层窗口/缓存/私有字体加载的桥接（`AddFontResourceExW` 与 DirectWrite 字体集合怎么共享需验证，**未**）；需逐帧性能测试候选窗首帧延迟 | **P0/P1 级小范围 PoC**：只替换文字测量/光栅化，保留 GDI 窗口与绘制框架；对比截图、延迟、内存；保留 GDI 回退开关 |
| Direct2D 全面重写候选窗 | 硬件加速、抗锯齿圆角/阴影/动画/矢量图标更精致；与 DirectWrite 原生配合 | 设备丢失/重建、D3D/DXGI 依赖、分层窗口/透明/DWM 互操作、命中测试与现有坐标模型重接；候选窗是高频路径，回归风险大；收益主要是观感 | **暂不全面重写**；若做，先仅用于面板/浮窗（低频、非输入关键路径）或作为可切换后端实验 |
| 设置应用改纯 Win32 自绘 | 无第三方 GUI 依赖、极致小包体；原生菜单/控件 | 3923 行逻辑重写成手写布局/控件/滚动/键盘焦点/无障碍，开发速度大幅下降；Win32 原生控件观感老旧，自绘则等于自研小型 GUI 框架 | **不推荐**；设置应用应继续用成熟 GUI 库，把原生投入放在候选窗 |

**关键判断**：如果 Imee 想提升"输入法质感"，**最划算的是候选窗中文文字质量，而不是设置应用的 GUI 库**；DirectWrite 是低依赖、可控风险的切入点。Direct2D 的收益（圆角/阴影/动画）对输入法候选窗属于锦上添花，不应优先于 egui 升级与测试。

#### 2.11.1 附：WinUI 3 / C# 配套路线（简要对照，未单独深挖）

- **WinUI 3** 是微软 Windows App SDK 提供的现代原生 Windows UI 框架（XAML + C#/C++；[WinUI 3 文档](https://learn.microsoft.com/en-us/windows/apps/winui/winui3/)、[Windows App SDK 文档](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/)，2026-12-22 可访问）。它提供 Fluent 观感、系统主题、成熟的键盘/无障碍/UIA 支持；对"纯 Windows、想要系统原生控件观感"的桌面工具有天然吸引力。
- 对 Imee 的代价【推，具体体积/版本要求未核实】：① 现有 `imee-gui`/`imee-ai-host` 的 UI 与状态逻辑都在 Rust + egui，改 WinUI 3 需要 C#（或 C++/WinRT）重写界面层，并通过 IPC/FFI/CLI/命名管道桥接 Rust 的 `imee-core`、设置模型与 AI provider，形成"Rust 核心 + C# UI"的双栈；② 需要 .NET 运行时与 Windows App SDK 运行时（framework-dependent 部署更小但依赖机器环境；self-contained 会把运行时打进包，与"不能变重"相悖）；③ 打包/注册/升级链路（MSIX 与 `.imee` 的 TSF 注册、UAC 安装器、热替换宿主）比现在复杂；④ 团队目前只有 WinForms 安装器经验，不等于有 WinUI 3/XAML + Windows App SDK 经验。仓库里已有 C# WinForms 安装器，证明"能写 C#"；但把设置应用迁到 WinUI 是把小团队拆成两套技术栈。
- **结论**：除非产品明确要求"Fluent/WinUI 原生观感 + 完整 UIA 无障碍"并且愿意长期投入一名 C#/WinUI 开发者，否则不建议；它既解决不了候选窗（仍应走 DirectWrite/D2D），又会让包体和发布链变重。与 WebView 路线相比，WinUI 3 的"原生感/无障碍"更好，但双栈/运行时成本同样存在。**本轮不进入 PoC，仅列为"若未来产品转向原生 Windows 控件"的备选。**
- 另一相近选项 WPF/WinForms 重写：WinForms 只适合安装器这种简单窗体，不适合做 3900 行级现代设置应用；WPF 同样引入 .NET 与双栈且观感偏旧。本文不推荐，未展开。

---

### 2.12 GPUI / Rune（仅引用，不重复调查）

- **GPUI（zed）**：由同事专章深挖其版本、许可、Windows 支持、IME/中文与对 Imee 的适配结论；本文未独立拉取数据，**不在总排序中重复计分**。仅在 §5 总表保留一行引用。
- **Rune（anomalyco/rune，2026 新框架）**：同上，由同事专章评估；2026 新框架的成熟度/生态/IME 证据以该专章为准，本文**未独立核实**。

---

## 3. 重点路线深度对比（B：iced / Slint / WebView 系 / 原生 Win32 升级）

### 3.1 iced：Windows IME/中文现状与"0.14 之后有没有新版"

**直接回答：**

1. **有没有后续版本？** 没有新的 `iced` 功能版。`iced 0.14.0`（2025-12-07）仍是 crates.io 的最新稳定版；到 2026 年底只有两枚子 crate 补丁 `iced_winit 0.14.1`（2026-09-13，事件循环 `WaitUntil` 计时修复）与 `iced_tiny_skia 0.14.1`（2026-09-06，变换/缓存顺序修复）；`iced` 门面与 `iced_wgpu` 仍 0.14.0。master 是 `0.15.0-dev`（Rust 1.93、wgpu 30、vello_cpu 等），未发布 alpha；仓库提交活跃到 2026-12-11。**这是"活跃开发 + 慢发布"的项目：愿意等/跟 git 或接受 0.14 → 0.15 二次迁移才可以考虑。**
2. **Windows IME 现状**：0.14 正式加入 Input Method 支持（#2777），覆盖 `text_input`、`text_editor`、`combo_box`；winit 的 `Ime::Enabled/Preedit/Commit/Disabled` 被转换并驱动 `set_ime_allowed`/`set_ime_cursor_area`/`set_ime_purpose`。实测证据是 PR #2777 评论中的 **Windows 11 + Weasel** 通过（Linux 侧 fcitx5-rime 通过），这对 Rime/Wanxiang 用户是强相关正面信号。但：Windows 日文 IME 的转换弹窗错位/小白框 issue **#3189 仍 OPEN、0 评论、自 2026-01-25 无维护响应**；没有 per-widget IME 关闭开关（#3525 OPEN，对"输入法自带预览框"是潜在硬伤）；Windows 微软拼音/搜狗/QQ 拼音及 Windows 10 没有公开的逐项测试证据（**未核实**）。
3. **中文显示**：cosmic-text 0.15 + fontdb 系统字体回退；`iced::font::load(bytes)` 公共 API、`Font::with_name`/`Family::Name` 能支持 Imee 的自定义/私有字体思路；但默认中文字形观感、`msyh.ttc` 粗体选择、字体预览家族切换、SDF/抗锯齿质量需 PoC。**"能显示中文"与"中文界面达到当前 Imee 的观感"是两件事，后者未核实。**
4. **结论**：iced 的 IME 已从"不能输"跨到"可输入、有实测、边角未清"，足以进入 PoC，不足以直接替换。

**iced PoC 验收清单（建议 3–5 人日、只做设置页的一个切片 + AI 助手输入切片）：**

- [ ] Windows 11（及一台 Win10 若仍支持）下，用**微软拼音、Weasel、搜狗**（至少前两者）在 `TextInput`/`TextEditor` 中输入中文：预编辑显示、候选窗跟随光标、Win+Space 切语言、Alt-Tab 后首字符、失焦/恢复、长文本/换行。
- [ ] 加载 `msyh.ttc`/`msyhbd.ttc` 与至少一个用户导入的 TTF/OTF（含中文）并按家族名用于正文/标题/预览；对比 egui 0.31.1 的截图。
- [ ] 选择 `tiny-skia` 或 `wgpu`（以及回退策略）；测冷启动、内存、release 体积（对比当前 installer 24.75 MB 中的 GUI 增量）。
- [ ] 实现三个 Imee 代表性片段：带说明/校验的设置行 + 下拉/开关、模态确认或文件选择（`rfd`）、AI 多行输入 + 图片缩略图/滚动。
- [ ] 记录重写工作量（以实际页面行数估算全量 3900+1500 行成本）。

**若 PoC 不通过，不降级到"为了换而换"；回到 egui 升级路线。**

### 3.2 Slint：无障碍 / IME / Windows 成熟度 / 许可证是否适合闭源商业分发

**无障碍**：默认 features 含 `accessibility`，后端依赖 `accesskit`+`accesskit_winit`，2026-12 仍在补表格/滚动/折叠等语义（#14965、#15532、#15505），有真实集成但非无缺口；对需要"讲述人/键盘可达"的 Imee，Slint 是候选中证据最强者之一（仍需实机验收；本次**未**跑 Narrator）。

**IME/中文**：TextInput 的预编辑/提交有正式支持且 2026-12 还在修 preedit 视觉（#15608）与失焦丢字（#10861）；Windows CJK 回退 bug #14829 于 2026-11-09 关闭（1.19.x 应包含）；未发现阻止中文输入的系统性 Open issue，但微软拼音/搜狗在 Windows 的实际手感**未核实**。

**Windows 成熟度**：winit 后端 + Windows 平台截图 + 商业桌面支持；默认 `femtovg`（OpenGL ES 2.0）与 `software` 回退；如遇 OpenGL 问题可切 Skia/软件渲染，但 Skia 增加包体/构建复杂度。相比 iced 的"跨平台实验性"，Slint 的发布工程化/商业支持更成熟；相比 egui 的"Windows 自绘 + 极低依赖"，Slint 的默认 OpenGL 依赖与运行时体积是其劣势（未实测）。
**Mac 友好度**：三大桌面 + embedded 全支持，不是 Mac-only；macOS 是其一等平台，Windows 同样是一等桌面平台。

**许可证是否适合闭源/商业分发**：

| 使用场景 | GPL-3.0-only | Royalty-free 2.0 | 商业许可 |
| --- | --- | --- | --- |
| 闭源/专有桌面应用，愿意展示 AboutSlint 或 MadeWithSlint 徽标 | 不适用（需开源） | **可以，$0**（须满足署名条件；不可 embedded） | 可以（付费） |
| 闭源/专有桌面应用，**不愿**任何署名 | 不适用 | 不可以 | **必须购买** |
| 开源项目想保持 MIT-only 发行（Imee 当前） | **不可以按 MIT-only 分发含 Slint 的二进制**（见下） | 可以，保留 MIT；但须加署名（AboutSlint/徽标） | 可以（付费，无需署名） |
| Embedded 系统 | 可以（GPLv3） | 不可以 | 必须购买 |
| 把 Slint 本身当 SDK/API 再分发 | GPL 下须遵守 GPL | 不可以 | 需商业授权 |

**MIT 项目 Imee 采用 GPL 组件会怎样（工程解读，非法律意见）**：

- Slint 是静态/动态链接进 `imee-gui` 二进制的库（Rust crate 通常静态链接）。GPLv3 下，**包含 Slint 的整个 `imee-gui` 可执行文件构成"结合程序"**，分发时必须按 GPLv3 向接收者提供完整对应源码（包括 Imee 自己的 UI 代码及使其与 Slint 结合的部分）并授予 GPLv3 权利。MIT 与 GPLv3 兼容：Imee 自己的文件可以继续标 MIT，Slint 官方 README 也说 GPLv3 路线下自己的文件可保持 MIT/Apache-2.0；**但你不能对含 Slint 的二进制只提供 MIT 许可、不能禁止接收者按 GPLv3 再分发/修改，也不能做闭源商业分支**。因此"Imee 是 MIT"与"发行物里含 GPL-only 的 Slint"在"整个发行物只按 MIT 分发"的意义上不相容；若 Imee 愿意把发行物整体按 GPLv3 合规（提供源码、保留许可声明），则可行。
- 其他 GPL 注意：GPL-3.0-only 与 GPL-2.0-only 不兼容；Imee 的 MIT 代码、librime 的 BSD-3、多数依赖 Apache/MIT 与 GPLv3 兼容；仓库 `THIRD_PARTY_NOTICES.md` 已提到随包的 Weasel 预设数据为 GPL-3.0 生态（具体边界请法务核对）；若将来并入不能 GPLv3 的专有组件，GPL 路线会受阻。TSF DLL 若不链接 Slint、作为独立程序聚合分发，通常不因此被 GPL 覆盖，但 `imee-gui.exe` 本身必然是按 GPLv3 分发的结合程序；同一安装器捆绑是否被视为单一作品需法律判断，**不构成法律意见**。
- **结论**：Slint **可以**用于闭源/商业分发，但**不是无条件的 MIT 式自由**：要么接受署名（Royalty-free 2.0，免费），要么买商业许可（免署名/embedded）；要么走 GPLv3（开源义务）。对坚持 MIT-only、不想加 AboutSlint/徽标、也不想买许可的 Imee，Slint 应排除。

### 3.3 WebView 路线（Tauri / Dioxus 桌面）对"输入法设置工具"的影响

| 维度 | 事实/判断 | 对 Imee 的含义 |
| --- | --- | --- |
| 安装体积 | Imee 当前离线自包含安装包 **24.75 MB**；Tauri 离线 WebView2 安装器 **+~127 MB**、固定运行时 **+~180 MB**；默认/嵌入 bootstrapper 0 MB / +~1.8 MB 但要联网 | 离线自包含路线下安装包至少约 150 MB+，是现在的约 6 倍；与"小工具、不能变重"直接冲突 |
| WebView2 依赖 | Win10 1803+/Win11 通常自带；旧系统需安装器处理；WebView2 由 Edge 更新；企业/LTSC/离线环境不可假设；运行时为微软专有组件 | 把"零运行时依赖"变成"依赖系统 Edge WebView2 版本与策略"；支持面/排障面扩大 |
| 离线可用性 | `downloadBootstrapper`/`embedBootstrapper` 需联网；离线必须内置 ~127 MB 安装器（安装时还要执行微软安装器）或固定版本 ~180 MB | Imee 现在"安装器不需联网、不下载组件"的卖点是 README 明确宣传的；WebView 会破坏该卖点 |
| 原生感/启动 | Chromium 多进程渲染；窗口/标题栏/字体/滚动/主题与原生 egui 自绘不同；首次启动/冷启动更重（【推】，未实测） | 输入法配套工具应"秒开、像系统一部分"；WebView 有明显额外层 |
| IME/中文 | WebView2 Chromium 的 IME 通常成熟（【推】）；但嵌入式 WebView 的候选窗定位/焦点/移动窗口仍有边界问题（Dioxus #5246 为例）；Dioxus/Tauri 下微软拼音实测本次未做（【未】） | Imee 是输入法本身，设置/AI 窗口内的中文输入必须 100% 稳；不能拿"浏览器一般没问题"当验收；若将来做"用 Imee 在设置里直接试打"的预览框，系统 IME 与 Imee 引擎的双重接管风险更高 |
| 开发栈/团队 | 需 HTML/CSS/JS（或 TS 前端框架）+ Rust 后端；Dioxus 可全 Rust 但生态/版本弱；Tauri 前端自由但仍是 Web 技术 | 团队只有 egui/Rust 经验，等于新增前端技能/构建链；小团队维护成本高 |

**结论**：对 Imee 的**设置应用与 AI 助手**，WebView 路线是"用最大的包体和最多的技术栈，换一个不一定更原生的界面"，本轮**直接排除**。若未来出现"在线词库浏览/账号/富内容"等独立 Web 属性很强的页面，可单独立项（优先 Tauri 2.13，而非 Dioxus 桌面）；或关注 egui 0.38 的 `EmbeddedView`/`egui_webview` 在 Windows 的 WebView2 后端成熟度（目前仍实验，0.38 先用 CEF）。

### 3.4 原生 Win32 自绘升级：见 §2.11

一句话：**换设置 GUI 库解决不了候选窗问题；候选窗也不必等换库。** DirectWrite 文字路径是投入产出比最高的原生升级；Direct2D 全重写与纯 Win32 设置应用均不建议作为近期投入。

### 3.5 四条路线对 Imee 的横向记分卡（【推】）

| 维度（权重按 Imee 现状） | 留在 egui + 升级 | iced | Slint | WebView 系 | 纯 Win32 自绘设置 |
| --- | --- | --- | --- | --- | --- |
| 与现有 3900+1500 行代码的迁移成本 | **最低**（跨 7 个 minor 的 API 适配） | 高（Elm 重写） | 高（DSL + 重写） | 极高（前后端重写 + 新栈） | 极高（手写控件/布局） |
| Windows 桌面成熟度 | 高（已在生产用） | 中高（跨平台、winit/wgpu） | 高（商业桌面/嵌入式） | 高（浏览器引擎成熟） | 最高（原生 API） |
| 中文显示/IME 证据 | 升级后：0.34–0.37 专门修 IME/字形；仍有 egui 自身边角需实测 | 0.14 IME 实测 Win11+Weasel；#3189 Windows 日文弹窗未修；中文输入法矩阵未核实 | IME 活跃修；Windows CJK 回退 2026-11 刚修；仍未核实微软拼音 | Chromium 级 IME；嵌入式边界/实测未定 | 完全自控，工作量最大 |
| 无障碍 | 升级后可开 AccessKit（默认 features 已含） | **弱**（#552 未实现） | **较强**（AccessKit 默认开，有缺口） | WebView 内容可达性取决于 Chromium/语义 | 需自行实现 UIA |
| 包体/依赖 | 小（glow 可选；升级后默认 wgpu 可改回 glow） | 中（wgpu/tiny-skia + cosmic-text；可裁剪） | 中偏大（femtovg/软件；Skia 更大；未实测） | **最大**（+127~180 MB 离线或依赖系统运行时） | 最小（无第三方 GUI；但开发成本最大） |
| 许可/署名 | MIT OR Apache-2.0，无附加义务 | MIT，无附加义务 | GPLv3 / Royalty-free 2.0 署名 / 商业三选一 | Tauri/Dioxus MIT/Apache；WebView2 微软条款 | 系统 API 无第三方许可 |
| 发布/修复速度 | 约 2–3 个月一版，2026 年 8 个发布 | 约一年一版；0.14 后一年无新版；0.15-dev 活跃 | 约 1–2 个月一版 | Tauri 1–2 周一补丁；Dioxus 稳定 crate 滞后 | 自控 |
| **综合建议** | **首选：先升级** | **若必须换库：唯一进 PoC** | **技术次选；许可/署名过关才进 PoC** | **排除（用于设置/AI 宿主）** | **设置应用不重写；候选窗做 DirectWrite 实验** |

---

## 4. 总排序与"不换库"时的投入建议（C）

### 4.1 若只选一个替换 egui：**iced**（带前置条件的 PoC）

理由排序：

1. **许可最干净**：MIT，无署名/版税/商业档位/设备数问题，与 Imee 的 MIT 定位一致；Slint 需要许可决策，Tauri/Dioxus 需要接受 WebView 运行时与微软条款，其他或小众或停更。
2. **原生 Rust + 自绘 + 跨平台桌面**：不引入 JS/WebView/.NET/运行时；`wgpu` + `tiny-skia` 双后端可针对 Imee 用户机器（办公集显、远程桌面、虚拟机）选择软件回退或硬解；`rfd`、Win32 辅助代码可沿用。
3. **IME 已经不是"不可用"**：0.14 的 IME 支持是代码级完整接入到三类文本控件，且有 Windows 11 + Weasel 实机确认；从"Imee 是 Rime 输入法、用户群大量 Weasel/Rime 用户"角度看，这是本轮扫描里除 Slint 外唯一有直接 IME 证据的候选。
4. **工程化与生态最强**：文档、examples、iced_aw、headless/E2E 测试、devtools；社区规模远大于除 egui/Slint/Dioxus 之外的候选。
5. **为何不是 Slint 第一**：Slint 技术上更稳（发布快、无障碍默认开），但它是 DSL 范式（学习成本不比 Elm 低）、默认 OpenGL/femtovg 与 Skia 包体未实测，更关键的是 MIT-only 发行必须选 GPL（改变发行许可）或 Royalty-free 2.0（加署名）或商业付费——这已超出"技术选型"，需要产品/法务先拍板。若 Imee 接受"About 里加 AboutSlint / 下载页加徽标"或愿意买商业许可，**Slint 可以升到与 iced 并列甚至优先做 PoC**（尤其若团队愿意学 `.slint` 并把无障碍/更新速度放在更高权重）。
6. **前提/否决项**：iced PoC 若在微软拼音/搜狗的候选窗定位、失焦、切语言、多行 preedit、自定义字体任一关键场景失败，或重写工时超出团队承受，或无障碍成为硬要求 → 不换，回到 egui 升级。iced 0.15 发布前不建议全量迁移，可先在独立 crate/分支验证。

### 4.2 直接排除（硬理由）

| 候选 | 硬理由（按重要性） |
| --- | --- |
| **Makepad** | crates.io `makepad-widgets` 停更在 1.0.0（2025-05-13），仓库虽活跃但 2026-11-06 的 release 未反映到 crates；无 Windows 中文 IME/无障碍证据；定位扩展为游戏/AI/图形环境；文档生态薄 |
| **Floem** | 自 2024-11-14 无新 crates 发布，主分支仍 0.2.0；只能跟 git；README 自述仍会 breaking；IME 由下游 fork 驱动（#1093 连 X11 修复都只能 backport）；无障碍无证据 |
| **Vizia** | 约一年一版、90 天下载仅 1,127；中文输入 issue #452 直到 2026-03 才关闭；近 2026-12 才补键盘/无障碍；缺 Windows IME 验证；Skia 包体/构建成本未量化 |
| **Ribir** | 最新提交/alpha 发布停在 2026-04-21（已约 8 个月）；自述文字/IME "usable but rough stage"、widget 粗糙 API 不稳；90 天下载 410 |
| **Xilem / Masonry** | 官方自述 experimental，patch 亦可能破坏 API；MSRV 1.100 超出本机 1.99.1；缺 Windows 中文 IME 证据；widget/生态未到生产设置应用水平 |
| **Tauri / Dioxus 桌面（作为设置/AI 宿主）** | WebView2 离线安装包 +~127 MB / 固定版 +~180 MB，或依赖系统运行时/安装时联网；当前安装包 24.75 MB 且主打离线自包含；引入前端栈/第二语言；失去原生自绘一致性；Dioxus 还有 crates 与 GitHub tag 脱节、wry 0.53.5/tao 0.34 落后于 Tauri 的 wry 0.58.2/tao 0.38、原生渲染 alpha |
| **纯 Win32 自绘重写设置应用** | 3923 行 egui 逻辑在手写布局/控件/键盘焦点/滚轮/无障碍上重做，开发速度与可维护性劣于现方案；收益主要是零第三方 GUI 依赖，但 egui 依赖并非 Imee 的痛点 |
| **WinUI 3 / C# 重写设置应用** | 把 Rust + egui 单栈拆成 Rust 核心 + C#/XAML 双栈；需 .NET 与 Windows App SDK 运行时、打包/TSF 注册/升级链更复杂；解决不了候选窗；团队无 WinUI 经验。仅当"Fluent 原生观感 + 完整 UIA"成为硬需求时再评估（详见 §2.11.1） |

### 4.3 仅进入观察名单（不立即 PoC）

| 对象 | 观察什么 / 何时重评 |
| --- | --- |
| **Slint** | 若产品接受署名（AboutSlint/徽标）或购买商业许可，可在 iced PoC 后并列做一个设置页 PoC；观察其 preedit 细节（#15608/#10861）、Skia/femtovg 实际包体与 Windows OpenGL 兼容性；同时核实 1.19.x 的 Software-3.0 与 master 的 Software-4.0 差异 |
| **iced 0.15** | 等 0.15.0 正式版（wgpu 30、vello_cpu、Rust 1.93）再评估是否一步到位，避免现在吃 0.14 又吃 0.15 |
| **Freya** | 等 0.6 稳定、Windows MSVC 实测、IME 修补沉淀（#2730/#2608/#2248）、无障碍/IME 预编辑补齐；其 Skia 视觉表现值得跟踪 |
| **Xilem / Masonry** | 长期跟踪：若 1.0 或稳定版把 TextInput+IME、AccessKit、文档/控件补齐，可作为下一代原生 Rust 声明式方案 |
| **Dioxus Native / Blitz** | Blitz beta、Vello/wgpu 原生 HTML/CSS；等 Dioxus 0.8 稳定且原生渲染不再依赖 alpha 时再看，不作为 Imee 设置工具候选 |
| **egui 0.38 `EmbeddedView` / `egui_webview`** | 仅在需要内嵌网页/富内容（如帮助中心、Web 仪表盘）时评估；Windows 系统 WebView2 后端尚未完成，当前默认 CEF，不作为核心替换 |
| **Tauri（独立页面）** | 若未来做在线词库市场/账号/富文档等独立 Web 产品，再单独做 Tauri 2.13 PoC；不进入设置/AI 宿主 |
| **GPUI / Rune** | 见同事专章；本文不建议在未读专章前下结论 |

### 4.4 "不换库"时更值得做的投入（优先级 P0 → P2）

| 优先级 | 投入 | 为什么值得 / 预期收益 | 成本与注意点 | 验收指标 |
| --- | --- | --- | --- | --- |
| **P0-1** | **升级 egui/eframe 0.31.1 → 0.38.1**（先分阶段：0.35/0.37 或直接到 0.38.1；保留 `glow` 路线或并行验证 `wgpu`） | 直接命中现有痛点：0.37 egui-winit 把 IME 候选窗定位到文字光标（#8681）；0.34/0.35 大幅改进 IME 与组合文本视觉（#7967/#8083）；0.34 起 `skrifa`+`vello_cpu` 带 hinting/variation 的更清晰文字；0.37 系统字体提供者/emoji 可能简化 `msyh.ttc` 手写注入；AccessKit 可随升级启用 | 跨 7 个 minor API 迁移；`eframe 0.38.1` MSRV 1.95（本机 1.99.1 满足）；默认 features 变为 wgpu/accesskit/system_fonts，需显式决定 `default-features=false, features=["glow","default_fonts","accesskit"]` 还是切 wgpu；`epaint` 字体 API（`FontData`/`FontDefinitions`）与 `rfd`/`winit` 兼容需实改；私有字体预览需回归 | 设置/AI 窗口全部中文文本输入（微软拼音、Weasel）候选窗位置正确；无失焦丢字；截图对比文字更清晰；`cargo test`/现有回归全绿；release 体积/启动不退化 |
| **P0-2 / P1** | **候选窗 DirectWrite 文字路径 PoC**（现有 `imee-ui-host` 内渐进替换文字测量/光栅，保留 GDI 回退） | 最显性的输入法品质提升：CJK 字形/OpenType/彩色字体/回退/抗锯齿；无新增运行时；与设置 GUI 库解耦；即使未来换 GUI 库也不浪费 | 新增 `windows` crate DirectWrite/DXGI features（当前 0.58 features 未含）；COM 初始化/RAII；`DRWrite` 字体集合与 `AddFontResourceExW(FR_PRIVATE)` 私有字体共享需验证；测量/布局与现有命中测试/DPI 坐标一致；性能回归 | 候选窗首帧延迟不高于现有（目标 ≤ 现基线）；内存增量可接受；中英/繁体/生僻字/彩色字截图对比通过；GDI 回退开关可用 |
| **P1-1** | **拆分 `crates/imee-gui/src/main.rs`（3923 行）** | 降低任何后续维护/升级/换库的风险；模块边界对应页面/状态/平台/主题字体；AI host 已是多文件结构可作范例 | 纯重构，行为不变；需测试/截图基线防回归；建议与 P0-1 升级分开提交 | 单文件显著变小；逻辑模块可单测；`imee-gui` 行为与外观无回归 |
| **P1-2** | **UI 自动化/快照测试**：`egui_kittest 0.38.1`（headless、snapshot、可查 AccessKit 节点/模拟交互）+ 真实 IME 冒烟矩阵 | 把"候选窗/文本输入不回归"变成可重复验收；为升级/重构/未来换库提供对照基线；egui_kittest 下载量 260 万/90 天，成熟度较好 | 需建测试 harness、基准截图与容差；IME 自动化仍有限，需真机手动/半自动矩阵（Win11 微软拼音、Weasel 必测；搜狗/QQ 拼音可选；Win10 若仍支持）；避免只测英文 | 关键设置页/AI 输入/候选窗至少 N 张快照可复现；IME 冒烟清单每次升级必过 |
| **P2-1** | **无障碍补强**：升级后启用 `accesskit`，用讲述人/Narrator 实测设置页与 AI 面板；候选窗 UIA 另议 | egui 0.38 的 eframe 默认已含 accesskit；成本相对低，能补"设置应用无障碍"短板；候选窗是自绘，若要做 UIA 需额外 provider | 需要真机讲述人测试；egui AccessKit 输出质量需验证；不作为输入法核心路径阻塞项 | 关键控件可被讲述人读出/聚焦；Tab 顺序合理 |
| **P2-2** | **包体/性能基线与 profile**：给 `imee-gui`/`imee-ai-host` release 构建建立体积/内存/启动基线；评估 glow vs wgpu；仅按需引入依赖 | 当前只知道 debug AI host 14.97 MB 与安装包 24.75 MB，缺 release 分项；避免升级后悄然变重；为未来任何选型提供硬数据 | 需 release 构建（本次研究按要求未 cargo build）；注意不要为追新默认切 wgpu 而失去轻量/兼容性 | 记录各 exe release 大小、冷启动、常驻内存、安装器大小；设回归阈值 |
| **P2-3** | **跟踪 but not now**：iced 0.15 / Slint 许可与 0.6 / Freya 0.6 / egui_webview；建 GUI ADR（何时重评） | 保持选型可逆；半年或 iced 0.15 发布时用同一套 PoC 验收标准复评 | 避免在热点期频繁换库；每次只做小 PoC | ADR 写明触发条件（如 iced 0.15 稳定 / Slint 解决署名 / egui 出现阻塞性 IME bug） |

**如果只能做两件事**：① 升 egui 到 0.38.1（拿 IME 候选窗定位/文字质量/AccessKit）；② 候选窗 DirectWrite 文字 PoC（拿输入法最显性的质感）。**换库不是当前最高 ROI 的动作；把"不换库 + 升级 + 原生文字升级 + 拆文件 + 测试基线"做完，再评估 iced 0.15 或 Slint 才是有依据的选择。**

---

## 5. 对 Imee 的结论速览表（D）

> GPUI、Rune 两行仅引用同事专章；本文未独立核实，不参与本文排序。  
> "WebView 系"= Tauri 2.13 / Dioxus 桌面 0.7–0.8-alpha 合并评估。"原生 Win32"= 候选窗/面板自绘路线（非重写设置应用）。  
> 证据等级：高 = 多源一手事实；中 = 有公开事实但缺 Imee 实机验证；低 = 证据薄/推断为主。

| 方案 | 成熟度 | Windows 适配 | IME / 中文 | 开发速度（对 Imee 团队） | 包体 / 依赖 | 许可 | 对 Imee 建议 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **egui / eframe（基线）** | **高**：0.38.1（2026-12-15），2–3 个月一版，仓库活跃，90 天 1,392 万下载；Imee 现锁 0.31.1（2025-03-05）落后约 21 个月 | **高**：Imee 生产在用；winit + glow；0.38 默认 wgpu、可继续 glow；系统字体/自定义字体路径已跑通 | **中高**：0.34 "Much improved IME"、0.35 组合文本视觉、0.37 IME 候选窗定位到光标 + 任意字形/emoji；仍以中文输入法实测为准（Imee 目前旧版未吃到新修复） | **最高**：现有 3923+1500 行均 egui；升级是 API 适配而非重写 | **小**：glow OpenGL；可手写字体；升级后 AccessKit/system_fonts 进入默认；无 WebView/运行时 | **MIT OR Apache-2.0**，无附加义务 | **首选：不换库，升级到 0.38.1 并补齐 AccessKit/测试；继续用 egui 做设置与 AI 宿主** |
| **GPUI（zed）** | 见同事专章（本文未核实） | 见同事专章 | 见同事专章 | 见同事专章 | 见同事专章 | 见同事专章 | **见同事专章结论；本文不重复计分** |
| **Rune（anomalyco/rune）** | 见同事专章（2026 新框架，本文未核实） | 见同事专章 | 见同事专章 | 见同事专章 | 见同事专章 | 见同事专章 | **见同事专章结论；本文不重复计分** |
| **iced** | **中高**：0.14.0（2025-12-07）为最新正式版，0.14 后一年只有两枚子 crate 补丁（2026-09）；master 0.15.0-dev 活跃（提交至 2026-12-11）；README 自称 experimental；32.4k stars；无 AccessKit/无障碍（#552 OPEN） | **中高**：跨平台非 Windows 优先；winit + wgpu（DX12）或 tiny-skia 软件回退；Windows 上 IME 有 Win11+Weasel 实测；未在 Imee 实机验证 | **中高**：0.14 正式支持 IME（text_input/text_editor/combo_box）；Win11+Weasel 实测通过；#3189 Windows 日文转换弹窗错位 OPEN 且 0 评论；无 per-widget IME opt-out（#3525）；微软拼音/搜狗/Win10 未核实；cosmic-text 系统字体回退 + `font::load` 支持自定义字体 | **低–中**：需从 egui 立即模式迁到 Elm 架构并重写 UI；团队需学习；Win32 辅助模块可部分复用 | **中**：wgpu/tiny-skia/cosmic-text；无 WebView；release 体积/内存未测；可裁剪 features；MSRV 1.88 | **MIT**，可闭源/商业，无版税/署名要求 | **若必须换库：唯一进第二轮 PoC 的通用替代**；先 3–5 人日切片验证中文 IME/字体/体积/工时；设否决项；可等 0.15 稳定再全量 |
| **Slint** | **高**：1.19.1（2026-11-24），约 1–2 个月一版，仓库当天有提交；25.1k stars；AccessKit 默认开启并持续补语义；商业支持/文档成熟 | **高**：Windows 桌面一等平台（winit 后端、Windows Gallery 截图）；默认 femtovg OpenGL ES 2.0 + software 回退，Skia 可选；Windows 实机/OpenGL 兼容未在 Imee 验证 | **中高**：TextInput 支持 IME 且有持续修补；#10861 失焦丢字 OPEN、#15608 preedit 下划线 OPEN；Windows 简体中文回退 bug #14829 于 2026-11-09 CLOSED；微软拼音/搜狗实机未核实 | **中**：声明式 `.slint` DSL + 代码生成；对熟悉声明式者快，对 egui 团队需学习；重写量大 | **中–大**：femtovg/软件默认；Skia 更大（未实测）；winit/accesskit/accesskit_winit/windows 等依赖；无 WebView；MSRV 1.95 | **GPL-3.0-only OR Royalty-free-2.0 OR Software-3.0（master 已见 Software-4.0）**：闭源可免费但须署名（AboutSlint/MadeWithSlint）；不署名/embedded 需商业付费；GPL 路线下含 Slint 的发行物须整体按 GPLv3，不可 MIT-only、不可闭源分支 | **技术次选/条件性 PoC**：接受署名或购买商业许可（或愿意 GPLv3 合规）才考虑；否则因许可证排除。等 iced PoC 结果后可并列验证 |
| **WebView 系（Tauri 2.13 / Dioxus 桌面）** | **Tauri 高**：2.13.1（2026-12-12），补丁频繁，114k stars，25M/90 天下载；**Dioxus 中低**：crates 稳定 0.7.10（2026-07-30），0.8 alpha.4（2026-11-27），GitHub tag v0.7.12 未上 crates（404），原生渲染 alpha/beta | **中高**：WebView2 在 Win10 1803+/Win11 通常预装；旧系统需安装器联网或内置运行时；Chromium 渲染成熟但非原生控件；Dioxus 用较旧 wry 0.53.5/tao 0.34.0，Tauri 用 wry 0.58.2/tao 0.38.0 | **中/未核实**：WebView2 的 Chromium 级 IME 理论上成熟；Tauri/Dioxus 下微软拼音实际表现、候选窗定位未实测；Dioxus #5246 "Inline IME stops working when moving window" OPEN；不适合 Imee 自有引擎接管的预览输入 | **低–中（换栈）**：Tauri 需前端 HTML/CSS/JS + Rust；Dioxus 可全 Rust RSX 但生态/版本弱；对只有 egui 经验的团队新增前端技能 | **最大**：Imee 现安装包 24.75 MB；Tauri 离线 WebView2 +~127 MB / 固定版 +~180 MB；默认 bootstrapper 0 MB 或 embed ~1.8 MB 但需联网；WebView2 多进程内存/启动更高（推断）；Dioxus 二进制"<3–5 MB"不含运行时 | Tauri/Dioxus **Apache-2.0 OR MIT**（Dioxus **MIT OR Apache-2.0**）；WebView2 运行时为微软专有组件另受其条款约束 | **排除**（作为设置/AI 宿主）：与"离线自包含 + 24.75 MB + 小工具"直接冲突；仅在未来独立 Web 页面/在线词库市场立项时考虑 Tauri 2.13，不选 Dioxus 桌面做替换 |
| **原生 Win32 自绘（候选窗/面板升级）** | **高（GDI 现状）**：Imee 已在 0.1.4–0.3.0 实机验证独立宿主/GDI/DPR/私有字体/热替换；DirectWrite、Direct2D 为 Windows 自带成熟 API | **最高**：Win32 + Per-Monitor V2 + 物理像素；无跨平台抽象；COM/D2D 设备丢失与分层窗口需工程处理 | **最高可控**：DirectWrite `IDWriteTextLayout`/font fallback/OpenType/ClearType/彩色字体可做到最佳中文文字质量；私有字体 `AddFontResourceExW` 与 DWrite 字体集合的共享需验证；GDI 回退保留 | 候选窗内渐进替换：中（COM/布局/测量/回归）；设置应用纯 Win32 重写：**极低**（不建议） | **最小/无新增运行时**：DirectWrite/Direct2D 系统组件；windows crate 需加 `Win32_Graphics_DirectWrite`/`Direct2D`/DXGI features（当前未含）；无第三方 GUI 依赖 | Windows 系统 API，无第三方开源许可证/版税问题 | **设置应用不换 Win32；候选窗 P0/P1 做 DirectWrite 文字 PoC，Direct2D 仅按需/低风险面实验；保留 GDI 回退** |

---

## 6. 来源索引（全部访问于 2026-12-22）

**包仓库/版本数据**：<https://crates.io/api/v1/crates/iced>、<https://crates.io/api/v1/crates/slint>、<https://crates.io/api/v1/crates/dioxus>、<https://crates.io/api/v1/crates/tauri>、<https://crates.io/api/v1/crates/makepad-widgets>、<https://crates.io/api/v1/crates/freya>、<https://crates.io/api/v1/crates/xilem>、<https://crates.io/api/v1/crates/masonry>、<https://crates.io/api/v1/crates/floem>、<https://crates.io/api/v1/crates/vizia>、<https://crates.io/api/v1/crates/ribir>、<https://crates.io/api/v1/crates/egui>、<https://crates.io/api/v1/crates/eframe>（及对应版本/features/dependencies 端点，如 <https://crates.io/api/v1/crates/slint/1.19.1>、<https://crates.io/api/v1/crates/eframe/0.38.1>、<https://crates.io/api/v1/crates/dioxus-desktop/0.7.10/dependencies>）。

**仓库与发布**：<https://github.com/iced-rs/iced>、<https://github.com/slint-ui/slint>、<https://github.com/DioxusLabs/dioxus>、<https://github.com/DioxusLabs/blitz>、<https://github.com/tauri-apps/tauri>、<https://github.com/makepad/makepad>、<https://github.com/freya-rs/freya>、<https://github.com/linebender/xilem>、<https://github.com/lapce/floem>、<https://github.com/vizia/vizia>、<https://github.com/RibirX/Ribir>、<https://github.com/emilk/egui>（各仓库 `commits.atom`、`releases.atom`/`tags.atom` 同日抓取）。

**文档/许可证原文**：见各节 URL；Slint：<https://slint.dev/pricing>、<https://raw.githubusercontent.com/slint-ui/slint/master/LICENSE.md>、<https://raw.githubusercontent.com/slint-ui/slint/master/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md>；Tauri：<https://v2.tauri.app/distribute/windows-installer/>、<https://v2.tauri.app/reference/webview-versions/>、<https://v2.tauri.app/start/prerequisites/>；Dioxus：<https://dioxuslabs.com/learn/0.7/guides/platforms/desktop/>；Microsoft Learn：<https://learn.microsoft.com/en-us/windows/win32/directwrite/direct-write-portal>、<https://learn.microsoft.com/en-us/windows/win32/direct2d/direct2d-portal>、<https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-dwritecreatefactory>、<https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-d2d1createfactory>、<https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/>、<https://learn.microsoft.com/en-us/windows/apps/winui/winui3/>、<https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution>。

**Imee 仓库内只读核对**：`Cargo.toml`、`LICENSE`、`THIRD_PARTY_NOTICES.md`、`Cargo.lock`、`README.md`、`docs/ARCHITECTURE.md`、`crates/imee-gui/Cargo.toml`、`crates/imee-gui/src/main.rs`、`crates/imee-ai-host/Cargo.toml`、`crates/imee-ai-host/src/*.rs`、`dist/`、`target/debug/`；`rustc --version` / `cargo --version`。未修改任何应用代码或 Cargo 文件。

---

### 附：复核用关键原始数字（快照）

- **iced**：`iced 0.14.0` 2025-12-07；`iced_winit 0.14.1` 2026-09-13；`iced_tiny_skia 0.14.1` 2026-09-06；`iced_wgpu 0.14.0` 2025-12-07；`iced_aw 0.14.1` 2026-04-27；stars 32,361；90 天下载 1,181,749；最新提交 2026-12-11；master `0.15.0-dev` / rust-version 1.93 / wgpu 30 / vello_cpu 0.4；`iced 0.14.0` MSRV 1.88。
- **Slint**：`slint 1.19.1` 2026-11-24；1.19.0 11-16；1.18.1 09-21；1.18.0 09-16；1.17.1 07-07；1.17.0 06-24；1.16.1 04-23；1.16.0 04-16；stars 25,092；90 天下载 1,778,111；MSRV 1.95；默认 features `std, backend-default, renderer-femtovg, renderer-software, accessibility, compat-1-2, system-tray`。
- **Dioxus**：crates 稳定 0.7.10 2026-07-30；0.8.0-alpha.4 2026-11-27；dioxus-desktop 0.7.10 依赖 wry ^0.53.5、tao ^0.34.0、tray-icon ^0.21.0、global-hotkey ^0.7.0、tokio ^1.48；stars 40,238；90 天下载 1,806,203；GitHub releases v0.7.12 2026-12-10、v0.7.11 2026-11-27。
- **Tauri**：tauri 2.13.1 2026-12-12；3.0.0-alpha.7 2026-12-13；wry 0.58.2 2026-11-26；tao 0.38.0 2026-11-24；stars 113,977；90 天下载 25,288,817；WebView2 安装模式：downloadBootstrapper 0MB/需联网；embedBootstrapper ~1.8MB/需联网；offlineInstaller ~127MB/离线；fixedVersion ~180MB；skip 0MB。
- **其他**：makepad-widgets 1.0.0 2025-05-13（仓库最新提交 2026-12-02，release tag 2026-11-06.5，90 天下载 3,527）；freya 0.5.4 2026-11-22 / 0.6.0-alpha.5 2026-12-13（90 天 20,848）；xilem/masonry 0.5.0 2026-12-03（MSRV 1.100，90 天 5,531/7,893）；floem 0.2.0 2024-11-14（主分支仍 0.2.0，90 天 7,054）；vizia 0.5.0 2026-12-12（90 天 1,127）；ribir 0.4.0-alpha.65 2026-04-21（最新提交同日至 2026-04-21，90 天 410）；egui 0.38.1 2026-12-15（90 天 13,920,935；stars 32,988；最新提交 2026-12-17）。
- **Imee**：rustc/cargo 1.99.1；`imee-gui/src/main.rs` 3923 行/177.9 KB；AI host 总计约 3150 行（7 个 .rs）；`dist/Imee-Setup-0.14.1-win-x64.exe` 24,753,152 字节；`target/debug/imee-ai-host.exe` 14.97 MB（debug）。

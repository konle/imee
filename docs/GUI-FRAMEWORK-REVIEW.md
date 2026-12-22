# Imee GUI 技术选型评估：egui / GPUI / Rune 与其他 Rust GUI

> 调研时点：**2026-12-22（Asia/Shanghai）**。所有外部资料均为当日实时抓取，版本、issue 状态与下载量是当日快照。  
> 范围：只评估 GUI 技术选型，**不修改应用代码、Cargo 依赖或构建产物**。本报告与 4 份专题调研均为本次新增文档。  
> 证据标记：**已核实** = 本轮直接抓取官方 README / CHANGELOG / crates.io / 源码包 / issue 页面；**推断** = 基于已核实事实的工程判断；**官方声明** = 项目方自述，未经独立验证。  
> 专题附录：[egui 升级评估](research/gui/egui-upgrade.md) · [GPUI 深度调研](research/gui/gpui.md) · [Rune 深度调研](research/gui/rune.md) · [其他方案横向扫描](research/gui/alternatives.md)

---

## 0. 结论先行

1. **现状确认：不是所有界面都用 egui，更不是 GPUI。**
   - 设置应用 `imee.exe`（`crates/imee-gui`）与 AI 助手 `imee-ai-host.exe` 用 **eframe / egui 0.31.1 + glow（OpenGL）+ rfd**。
   - 候选窗、右键菜单、状态面板由 `imee-ui-host.exe` 用 **Win32 + GDI** 自绘；托盘与语音浮窗也是原生 Win32；安装器是 C# WinForms。这些都不受「换 GUI 库」影响。
2. **总体建议：现在不换库。** 把力气花在：
   - **P0：egui 0.31.1 → 0.38.1 升级**（建议 `0.31.1 → 0.34.3 → 0.38.1` 两步提交；共约 3–5 人日）。这是当前 ROI 最高、风险最低的动作，能直接拿到 0.34–0.38 的 IME 改进、中文/emoji 字体修复、AccessKit 能力。
   - **P0/P1（独立事项）：候选窗 DirectWrite 文字路径 PoC**，保留 GDI 回退。候选窗的品质瓶颈在自绘文字，不在 egui；换任何 Rust GUI 库都不会改善它。
   - **P1：拆 `imee-gui/src/main.rs`（3,977 行单文件）+ 补 UI 自动化/截图/IME 冒烟测试**，并在升级时实测 AccessKit。
3. **GPUI：工程成熟度最高的「大改」选项，但当前不推荐替换。** 有 Zed 生产验证、`gpui-kit` 75+ 组件与 Longbridge Pro 商业使用；但 `gpui` 仍是 pre-1.0（0.3.0 于 2026-12-09 发布，距 0.2.2 约 14 个月，之后 main 已积累 20+ breaking），且 Windows 上仍有直接命中我们的 open issue：**#218 失焦不取消 IME 组合、#165 IME 候选窗错位压字、#135 Rime/Weasel 中文模式吞多段快捷键、#118 TSF GetTextExt、#826 UIA Invoke 不触发点击、#260 打开窗口错误抢前台、#515 每个 Application 生命周期泄漏约 55–59 MB**。把 5,500 行 UI 重写过去预计 **5–9 人周**。→ **仅观察**；只有「把 AI 面板做成重工作台（Markdown/代码/diff/数据表）」成为明确路线时，才做 2–3 周单面板 PoC。
4. **Rune：功能版图最贴合、agent 测试理念最先进，但最不成熟，当前不推荐生产替换。** 2026-10-22 创建的 `anomalyco/rune` 两个月冲到 13.9k stars，MIT，自带渲染器/文本栈/无障碍/UIA/托盘/无激活 overlay/约 50–60 个 `rune-kit` 组件，且原生支持 headless PNG、元素树、脚本输入与无障碍树断言；但它 **没有任何 release**（CHANGELOG 原文："Rune has no releases yet; consumers pin `dev` revs"），crates.io 上 `rune-ui*` 全系 404，只能钉 git rev；两个月 8,040 行 CHANGELOG / 2,530 条变更、issue 号已到 #11600+，README/ARCHITECTURE 与源码多处不一致；Windows 的微软拼音/雅黑渲染/UIA 最近两周仍在修 bug（#5049/#5050 于 12-09 当天修，#9281 于 12-17 开、12-19 关，#11623 于 12-22 仍 open）。→ **仅观察**；若想验证，最多批准 **1–2 周单人 PoC，只做一个设置子页**，不要碰 AI 面板与候选窗。
5. **如果「非换不可」**：通用替代里唯一值得先做小 PoC 的是 **iced 0.14**（MIT、Elm 架构、0.14 起 IME 是一等特性且有 Windows 11 + Weasel 实测记录；但 0.14.0 发布至今一年无新正式版、无障碍缺失、Windows 日文 IME 弹窗错位仍 open）。**Slint** 技术上是第二选择，但许可要求署名或商业授权/GPLv3，需先做产品与法务决策。**Tauri / Dioxus 桌面**因 WebView2 离线包体（+约 127–180 MB 或联网安装）与现有 24.75 MB 离线自包含定位冲突，排除。Makepad、Floem、Vizia、Ribir、Xilem/Masonry、Freya 现阶段均不建议进入 PoC。
6. **一句话**：Imee 的护城河是 Rime 引擎、TSF 桥与原生候选窗，不是设置界面的 GUI 框架；当前没有用户可感知的、必须靠换 GUI 库才能解决的瓶颈。先升级 egui、补测试与无障碍，把 Rune/GPUI 当作下一代富界面的观察对象与限时 PoC，而不是现在下重注。

---

## 1. 我们实际使用的 GUI 栈（仓库实测）

| 界面 | 进程 / crate | 技术 | 规模（实测） | 换 GUI 库是否受影响 |
|---|---|---|---|---|
| 设置应用 | `imee.exe` / `imee-gui` | **eframe 0.31.1 + egui 0.31.1 + glow 0.16 + rfd 0.15**；`glow`、`default_fonts` 两个 feature | `src/main.rs` **3,977 行 / 178 KB**，7 个页面：词库、方案与菜单、外观、语音、AI、通用、诊断 | **是** |
| AI 助手 | `imee-ai-host.exe` / `imee-ai-host` | 同上 egui/glow；另用 `ureq`、`image`、`windows` | `src/main.rs` **1,533 行**；全部模块约 3,285 行（provider、clipboard、context、hotkeys、image_input…） | **是** |
| 候选窗 / 右键菜单 / 状态面板 | `imee-ui-host.exe` / `imee-ui-host` | **Win32 + GDI** 自绘，no-activate topmost 原生窗口；独立进程、可热替换 | ~2,100 行 | 否 |
| 托盘 | `imee-tray.exe` | Win32 通知区 + 原生菜单 | ~1,067 行 | 否 |
| 语音悬浮窗 | `imee-voice-worker.exe serve` | Win32 GDI overlay（`ImeeVoiceOverlay.v2`） | `service.rs` | 否 |
| 图形安装器 | `Imee-Setup-*.exe` | C# WinForms（`.NET Framework 4.x csc.exe` 编译） | `packaging/ImeeSetup.cs` 76 KB | 否 |
| Android（规划） | — | Kotlin `InputMethodService` / 设置 Activity，不共享桌面 GUI | 未实现 | 否 |

**关键事实：**

- 两个 egui 进程的直接 UI 代码约 **5,500 行**（两个 `main.rs`）；AI host 连同支持模块约 3,285 行。它们占 workspace Rust 代码约两成，但**不在按键→上屏主链路上**。
- `Cargo.lock` 当前为 `eframe/egui/egui-winit/egui_glow/epaint 0.31.1`、`glow 0.16.0`、`glutin 0.32.3`、`winit 0.30.13`、`rfd 0.15.4`、`ab_glyph 0.2.33`；**没有 `wgpu`，也没有 `accesskit`**。`cargo tree -p imee-gui` 正常依赖树约 158 行，`-p imee-ai-host` 约 174 行。
- 0.31.1 锁定于 **2025-03-05**；最新 egui/eframe 是 **0.38.1（2026-12-15）**，相隔约 21 个月、跨 7 个 minor（0.32–0.38）。
- `imee-gui` **没有任何 `#[test]`**；`imee-ai-host` 有 7 个（主要在 `main.rs` 尾部，测纯函数/文本编辑/消息构造，不是真实 UI 驱动测试）。目前 GUI 回归依赖手工/截图流程。
- 现有 UI 已是**高度定制的品牌视觉**（暖白纸感 + 深色侧栏、自绘 logo/配色卡、候选框实字体预览、菜单实况预览、深色 AI 面板），不是「默认 egui 观感」。文档截图见 `docs/assets/settings-*.png`；其中 `imee-gui` 含 5,226 个中文字符、200 处 `RichText::new`、84 处 `Color32::from_rgb`，且 AI host 直接依赖 egui 的 `TextEditState` / `CCursorRange` / `TextureHandle` / `ViewportCommand` 内部文本状态实现语音与原生提交。

**推论**：换库要重写的是已经被打磨过的 5,500 行定制 UI 及其 Win32/剪贴板/IME/热键胶水；候选窗、引擎、TSF 完全不受益。这是「不换库」判断的基石。

---

## 2. 需求画像与评价维度

Imee 是 **Windows 10/11 x64、中文优先、离线自包含、单文件安装包约 24.75 MB** 的输入法，团队小、发布节奏快、大量依赖 agent 做实现与 QA（见 `docs/TESTING.md`）。GUI 需求分三层：

| 层面 | 硬需求 | 对 GUI 库的含义 |
|---|---|---|
| 候选窗/菜单/语音浮窗 | 每次按键后尽快出现；不抢焦点（no-activate）；贴光标/工作区；TopMost；可被 TSF 宿主热拉起；中文/emoji/私有字体；GDI 已稳定 | **不能用重型 GUI 库替换**；GPU 初始化、驱动兼容、D3D/DX12 风险不能进输入热路径 |
| 设置应用 | 7 页表单、大量中文说明、Checkbox/Slider/ComboBox/TextEdit、目录/文件选择、热键录制、后台部署/下载任务、实字体预览、高 DPI | 需要**高开发效率、稳定文本输入、可定制视觉**；低频使用，性能不敏感；无障碍是当前短板 |
| AI 助手 | 常驻、无边框置顶、隐藏时移到屏外、全局热键、多行编辑/选区/光标、Ctrl+V 文本/图片、Esc/Ctrl+Enter、流式 HTTP、原生文本提交（`WM_COPYDATA`）与 500 ms UI 心跳 | 需要**成熟的 Windows IME/剪贴板/焦点**与可预测的窗口生命周期；富 Markdown/代码展示是加分项而非当前刚需 |

评价维度：① Windows 成熟度与生产验证；② 中文/IME/剪贴板/焦点；③ 表单与富文本组件覆盖；④ 迁移与学习成本；⑤ 无障碍；⑥ 包体/依赖/构建/供应链；⑦ 许可证与治理风险；⑧ 长期路线匹配度。

---

## 3. egui / eframe：现状、优劣势与升级评估

### 3.1 版本与生态（已核实）

| 项 | 事实 |
|---|---|
| 最新版本 | egui / eframe **0.38.1**，crates.io 2026-12-15；0.38.0 于 2026-12-01；0.37.0 于 2026-10-15；0.36.0 于 2026-08-05；0.35.0 于 2026-06-25；0.34.0 于 2026-03-26；0.33.0 于 2025-10-09；0.32.0 于 2025-07-10 |
| 项目健康度 | GitHub ~32,988 stars；crates.io egui 累计下载 3,817 万次、近期 1,392 万次（含 CI/镜像，仅量级参考）；MIT OR Apache-2.0；release 节奏约 2–3 个月一版，维护活跃 |
| 集成 | 官方 `eframe`（winit 窗口 + 渲染）；0.34 起 eframe 默认渲染后端从 glow 改为 wgpu，但 `glow` 仍是受支持 feature（glow 0.18.0 于 2026-07-09 发布，egui_glow 0.38.1 同步发布）；`rfd` 独立可用 |
| 文字栈 | 0.34 从 `ab_glyph` 换到 `skrifa` + `vello_cpu`（字体 hinting/可变字体，更清晰）；0.35 引入 `harfrust` kerning/ligature；0.37 彩色 emoji；0.38 修复 Windows 系统字体全角标点/裁切并修复 CJK 换行细节 |
| IME | 0.34 "Much improved IME"（#7967）；0.35 组合文本下划线/光标视觉（#8083）；0.37 IME 候选窗跟随文本光标（#8681）；0.38 重复请求已有焦点不再打断 IME 组合（#8885）。这些全部是 **0.31.1 之后**的改进 |
| 无障碍 | 0.34 起 egui 始终依赖 accesskit；0.37 大幅补全角色/名称/弹出层/TextEdit 动作；但 **eframe 仍需显式 `accesskit` feature** 才创建 OS 适配器 — 我们当前未启用 |

### 3.2 优点（对 Imee 而言）

- **已经在用、已经调好**：现有 5.5k 行 UI 与定制视觉可直接延续，升级是 API 适配而非重写。
- **纯 Rust、依赖轻、集成简单**：没有 WebView、JS 运行时、.NET、系统 WebView 版本问题；与现有 `windows`/Win32 代码自由混用；`rfd`、`ureq`、`image` 等照常工作。
- **即时模式 + 可自由绘制**：设置页这种表单 + 卡片 + 少量自绘（约 35 处 painter/自绘调用）非常适合；改样式、加页面、做预览都快。
- **足够好的文本编辑**：多行、选区、撤销、剪贴板、图片纹理、自定义字体家族均已跑通；AI 面板的原生提交/光标映射已经过真机验证。
- **活跃且方向正确**：最近的 release 正好集中补 IME、中文字体、AccessKit 与文本清晰度。

### 3.3 缺点与风险（有据可查）

- **旧版本吃不到关键修复**：最需要中文输入与字体质量的场景，恰是 0.31.1 之后才修好的。
- **不是原生观感**：但 Imee 本来就走深度定制品牌风，这是「设计选择」而非当前痛点。
- **API 仍在演进**：0.34→0.35 移除 `App::update`、`SidePanel`、`Context::style`、`CCursorRange::sorted` 等，升级有机械性破坏（见下）。
- **AccessKit 输出质量仍不完整**：ComboBox 弹层无名称/角色错误（#9339，0.38.1 仍在）、弹出层 UIA 命中被下方控件抢走（#9302，Windows 11）、仅根视口有适配器（#9342）、长 TextEdit 每帧建节点有开销（#9054）；自绘配色卡/logo/预览不自动进无障碍树，需要补 `accessible_name`/`Role`/键盘替代。
- **Windows IME/文本编辑仍有边界 bug**：连续拖动窗口尺寸 >250 ms 会触发 logic-only pass 导致 IME 组合被打断（#9308，2026-12-16 开，0.38.1 用户可能遇到；主要影响可调整大小的设置窗口）；0.37 引入 TextEdit 失焦过早折叠选区（#8763，2026-10-22 开），可能影响 AI 面板「替换选中原文」（**推断，需实测**）。
- **glow = OpenGL 路径的老问题**：`egui_glow` 需 OpenGL 2.0+（#3165）；Windows RDP 下崩溃的旧报告 #2573（2023-01 开，针对旧版本，未在 0.38.1 复现）；0.37 已加 compatibility-profile OpenGL 回退（#8655）。上游默认已转向 wgpu，glow 路径的测试重心下降。
- **单文件维护负担**：`imee-gui/src/main.rs` 3,977 行、`impl App` 49 个函数、闭包内大量 `self` 借用；这跟 egui 有关但主要是工程组织问题，换库不会自动解决。

### 3.4 0.31.1 → 0.38.1 升级：破坏点、陷阱与工作量（源码级核对，未实编译）

**必须改的编译破坏只有 5 类、约 10 处：**

1. `eframe::App::update(&mut self, ctx, frame)` → 0.34 起改为必需 `fn ui(&mut self, ui: &mut egui::Ui, frame)`；0.35 删除 `update`。涉及 `imee-gui/src/main.rs:3772-3808`、`imee-ai-host/src/main.rs:908-1048`。
2. `SidePanel::left(...).exact_width(...).show(ctx, ...)` → `Panel::left(...).exact_size(...).show(ui, ...)`；`CentralPanel::show(ctx, ...)` → `.show(ui, ...)`；SidePanel/TopBottomPanel 0.35 移除。`imee-gui/src/main.rs:1244-1251, 3789-3791`；`imee-ai-host/src/main.rs:980-982`。
3. `ctx.style()/set_style()` → `ctx.global_style()/set_global_style()`；0.35 移除旧名。`imee-gui/src/main.rs:3867, 3877`；`imee-ai-host/src/main.rs:894, 906`。
4. AI 面板 `edit_text_in_place`：`CCursorRange::sorted()` 0.35 已删，改 `sorted_cursors()`；`CCursor.index` 由 `usize` 变 `CharIndex`（#8245），取 `.index.0` 或 `usize::from`。`imee-ai-host/src/main.rs:48-78`。
5. `egui::Id::new(...)` 0.37 起仅 deprecated（仍能编译，可顺手改 `Id::unique`）。`imee-ai-host/src/main.rs:141-142`。

**源码核对兼容、无需改**：`Frame::NONE/new`、`.corner_radius(10.0)`、`Margin`（仍 i8）、`FontData::from_owned`/`FontDefinitions`、`TextEdit` 所有当前方法、`TextEditState::load/store`、`CCursor::new(usize)`、`ColorImage::from_rgba_unmultiplied`、`TextureOptions::LINEAR`、`load_texture`、`Image::new((TextureId, Vec2))`、`ComboBox::from_id_salt`、`Slider` 各方法、`Checkbox::without_text`、`ViewportBuilder`/`ViewportCommand`、`NativeOptions`/`run_native`、`Event::Key` 字段、`copy_text`、`rfd 0.15`（可不动）。

**最大的坑是 feature，不是 API（静默退化！）**：0.31.1 的 eframe 无条件启用 `egui-winit` 的 `clipboard` 与 `links`；0.36 起 `links`、0.37 起 `clipboard` 改为 eframe 的可选 feature（默认开）。若升级后仍只写 `features = ["glow", "default_fonts"]`，则**超链接打不开、Ctrl+C/V 与 `ctx.copy_text` 静默失效**，直接破坏 AI 面板文本/图片粘贴与「复制结果」。两个 `Cargo.toml` 必须改为：

```toml
eframe = { version = "0.38", default-features = false, features = [
  "glow", "default_fonts", "clipboard", "links",
  # 需要时再加：
  # "accesskit",   # 开启 Windows UIA/讲述人基础支持（root viewport）
  # "system_fonts" # 系统字体回退（生僻字/emoji/全角标点）；可选
] }
```

`glow` 仍可显式保留；**不建议本次顺手切 wgpu**（体积/编译时间上升、新后端需要另一套真机矩阵；待 RDP/老显卡工单或专门立项再评估）。

**工作量（推断）**：净改约 60–90 行生产代码，涉及 2 个 `Cargo.toml` + 2 个 `main.rs` + `Cargo.lock`。首轮编译修复 0.5–1 人日；含 IME、剪贴板文本/图片、字体预览、AccessKit（若启用）、视觉回归、真机/打包回归共 **3–5 人日**。建议路径：**`0.31.1 → 0.34.3`（先清 App/Panel/style 改名并跑回归）→ `0.38.1`（清剩余 + 显式 feature）**；排期紧时直接跳 0.38.1 也可接受。不建议停在 0.34/0.36/0.37：0.37 缺 0.38 的 Windows CJK 标点/裁切与 IME 不中断修复。0.38.1 相对 0.38.0 没有 eframe/egui_glow 改动，增量风险低；MSRV 1.95，本机 rustc 1.99.1 满足。

**升级后 P0 手测项**：设置页/AI 面板用微软拼音（及 Weasel/第三方）输入中文；选中文本后点「替换选中原文」是否整段替换（#8763）；普通 Ctrl+V 文本、仅图片剪贴板自动附加、Ctrl+Shift+V 强制图片（#clipboard feature）；链接可打开（`links`）；字体预览 `msyh.ttc`/私有字体清晰度与粗细（视觉基线会变，旧截图需更新）；AI 面板显示/隐藏/热键/原生提交；可调整大小窗口拖拽时中文组合不中断（#9308）；RDP/VM 上 glow 启动（#2573）。

**结论**：egui 的短板是「旧版本 + 缺无障碍 + 测试不足」，不是「框架选错了」。**升级 + 补测试 + 拆文件** 的收益远高于换库。

---

## 4. GPUI（Zed）+ gpui-kit：工程最成熟的「大改」选项

### 4.1 关键事实（已核实，详见 [gpui.md](research/gui/gpui.md)）

| 项 | 事实 |
|---|---|
| 版本/节奏 | `gpui` **0.3.0**、`gpui_platform` **0.3.0** 于 **2026-12-09** 发布；上一版 0.2.2 是 2025-10-22（间隔约 14 个月）。0.3.0 把平台后端/渲染器拆成 `gpui_platform_*`、`gpui_renderer_*`，升级必须成对锁版本。0.3.0 之后 main 的 Unreleased 已列 20+ breaking。 |
| 许可证 | Apache-2.0（crates.io/Cargo）；GitHub 根目录 LICENSE 文本被改写导致自动识别为 NOASSERTION（推断原因，法务如有疑虑可确认） |
| 项目/生态 | GitHub ~8,431 stars、448 forks、~381 open issues；Zed Windows 已正式稳定发布（v1.33.0 稳定线）；由 Zed 团队维护。`gpui-component 1.1.0`、`gpui-kit 1.1.0`、`gpui-base` 于 2026-12-21 发布（周更），Longbridge 出品；据其官方 README，**Longbridge Pro 商业桌面从第一天使用**，共 75+ 文档化组件/原语，含表单、表格、虚拟列表、Markdown、HTML、代码编辑器（LSP）、Dock 布局、图表；Apache-2.0（文档部分 CC BY 4.0）；AccessKit 无障碍与 headless 集成测试。以上组件数与商业使用为项目方口径，未独立审计。 |
| 架构 | Rust retained/declarative views + entity 状态；Windows 后端 **Win32 + Direct3D 11（DirectComposition swapchain）+ DirectWrite**；wgpu 仅用于其他平台，Windows 固定 D3D11。发布构建需要 Windows SDK 的 `fxc.exe` 编译嵌入着色器（0.3.0 build.rs 连 debug 也调用）。需 MSVC C++ Build Tools + Windows 10/11 SDK + stable Rust（无 MSRV 承诺）。 |
| 控件 | `gpui` 核心**没有内置** TextEdit/Button/Checkbox/Slider/ComboBox，只有元素原语与 `EntityInputHandler` 协议；文本编辑、表单、样式组件由 `gpui-base`/`gpui-component`/`gpui-kit` 提供（Input/Textarea/Editor、IME marked preedit、选区/撤销、剪贴板图片 `ClipboardEntry::Image`）。 |
| 体量 | 源码实测：gpui 核心约 11.6 万行、Windows 后端约 1.1 万行、D3D11 渲染器约 0.28 万行；gpui-base 约 18.7 万行、gpui-component 约 15.0 万行；依赖与构建显著重于 egui。未实测二进制/内存/编译时间。 |

### 4.2 优点

- **真正的生产级 GPU UI**：Zed 与 Delta 在用；Longbridge Pro 用 gpui-kit 交付商业桌面，这是所有新框架里最硬的第三方生产证据。
- **组件与富内容能力最强**：gpui-kit 的 Markdown、代码编辑器、diff、表格、Dock 等正好覆盖「下一代 AI 工作台」的想象空间；当前 egui 做这些要手写或拼第三方 crate。
- **性能与观感上限高**：D3D11 直绘、120 fps 目标、现代 Tailwind 式布局 API；长期若 Imee 的 AI 面板要变成重度生产力界面，它比 egui 更从容。
- **无障碍与测试有基础设施**：AccessKit 适配、headless UI 集成测试文档；Apache-2.0 宽松许可。

### 4.3 缺点与对 Imee 的具体风险

- **pre-1.0 且变动大**：0.2→0.3 隔 14 个月一次性大拆；0.3.0 才 13 天；之后 main 已 20+ breaking；gpui 与 gpui-kit 两层都在高速演进，维护窗口/兼容矩阵需自己承担。
- **Windows IME 与焦点仍有 open 缺陷（直接命中我们）**：
  - **#218（2026-11-19 open）**：Windows 上位内焦点切换/失焦时不会取消进行中的 IME 组合，preedit 与候选窗残留在旧输入框，重新聚焦也不清。
  - **#165（2026-09-28 open）**：IME 候选窗相对组合文本错位、贴底时盖住正在输入的文字（Windows 11 日语 IME 预测输入；根因在单点定位）。
  - **#135（2026-08-17 open）**：Rime/Weasel 中文模式下多段快捷键（如 Ctrl+K）被 IME 拦截不触发。
  - **#118（2026-06-20 open）**：TSF `GetTextExt` 返回整个组合范围的矩形而非光标点。
  - 已修：**#253**（Windows 中文 IME 输入时文字竖向跳动，2026-12-11 关）、**#151**（官方 input 示例 IME 选区错位/复制 panic，2026-12-13 关）、**#132**（窗口激活时注入幽灵 Alt，2026-12-12 关）、**#217**（WM_POWERBROADCAST 期间 COM 回调 panic，2026-12-09 关）。说明 Windows 输入在快速变好，但仍处「边用边修」阶段。
- **Windows 平台其他 open bug**：**#260**（2026-12-08，打开窗口把无关应用抢到前台）、**#826**（2026-12-18，UIA Invoke 报成功但 `on_click`/`on_a11y_action` 不触发，impact:high）、**#85**（屏幕阅读器支持完全缺失，2026-12-09 才关，2025-10-24 开）、**#515**（每个 `Application` 生命周期泄漏约 55–59 MB，托盘式常驻应用会命中）、**#110**（D3D 字形图集内存增长）、**#866/#865/#221**（Win10 Mica 黑底、自定义标题栏点击变拖动、Acrylic 破裂）等。Zed 在 Windows 上的成功不等于 GPUI 对所有输入法/无障碍边界都已打磨好。
- **不适合候选窗/语音浮窗**：Windows 后端没有 `WS_EX_NOACTIVATE`、owner 窗口、鼠标穿透、光标锚定等选项；原生 `AnchoredPopup` 在 Windows 返回 `PopupNotSupportedError`；弹出窗口默认仍会激活。首帧要初始化 D3D11 + DirectWrite，无毫秒级保证。**明确不推荐**。
- **迁移成本高**：egui 的 `&mut String` 直改要变 `Entity<TextareaState>` 事件模型；后台轮询、`RegisterHotKey`、`WM_COPYDATA`、`ViewportCommand` 显隐/定位都要重接。设置 + AI 共约 5,500 行 UI 重写，估 **5–9 人周**（合理预算约 7 人周 + 准备金，推断）。候选窗/托盘/语音浮窗不在内。
- **构建/体积**：需要 `fxc.exe`；依赖体量大；可执行文件、安装包、内存与冷启动都未实测（仅 issue 用户自报量级）。当前 24.75 MB 离线安装包定位可能受影响。

### 4.4 判断

**仅观察，暂不推荐替换。** 若公司层面决定「AI 面板要做成 rich workbench」，可做 **2–3 周、只覆盖 AI 面板真实切片** 的 PoC（不建议先碰设置页）：用 gpui-kit 做单窗，验证微软拼音 + Rime/Weasel 连续输入 30 分钟无 preedit 残留/候选窗错位/吞快捷键，Ctrl+Enter、Ctrl+V 文本、剪贴板图片粘贴、Esc、`WM_COPYDATA` 原生提交、全局热键、隐藏/显示、release `fxc` 可构建；对比 egui 的体积/启动/内存/100 次显隐泄漏。硬门槛不达标即停。

**重评触发条件**：gpui 发布 1.0 或明确稳定策略；#218/#165/#135/#118/#260/#826 关闭且微软拼音 + Rime/Weasel 实测通过；gpui-kit 与 gpui 有清晰兼容矩阵；Imee 确实需要停靠面板/数据表/代码编辑器/富 Markdown 等 egui 难以覆盖的能力；或 egui 在真实场景出现可量化瓶颈。

---

## 5. Rune（anomalyco/rune）：最像「未来答案」的早期项目

### 5.1 同名澄清与真实可用性

- 本文的 Rune 是 **`anomalyco/rune`**（2026 年新出现的原生 GPU 多平台 Rust UI 框架），**不是** crates.io 上的 `rune` / `rune-cli` 0.14.2（那是 `rune-rs` 嵌入式脚本语言，与 GUI 无关）。若在 `Cargo.toml` 写 `rune = "0.14"` 会拉错东西。
- 截至 2026-12-22 22:40 CST：crates.io 上 `rune-ui`、`rune-ui-kit`、`rune-ui-kit-core`、`rune-ui-headless`、`rune-ui-register`、`rune-ui-macros`、`rune-kit`、`rune-kit-core`、`rune-headless`、`rune-highlights`、`rune-mermaid` 等**全部 404**；搜索 `rune-ui` 仅出现无关的 `create-rune-app`。README 所说「开发快照发布到 `rune-ui`」**目前只是计划/发布管线**，不是可用事实。
- 唯一受支持接入方式：`rune = { git = "https://github.com/anomalyco/rune", rev = "<dev rev>" }`。Rune 对「自己的 fork/补丁必须同 URL 同 rev」有严格校验脚本；这对 Imee 的离线/可复现构建与发布供应链是新增负担（需固定 rev、vendor 或镜像）。

### 5.2 关键事实（dev 快照源码级核对，详见 [rune.md](research/gui/rune.md)）

| 维度 | 事实 |
|---|---|
| 成熟度 | 仓库 **2026-10-22 创建**，2026-12-22 仍在推送；13,902 stars / 618 forks / 约 240 open issues；MIT；默认分支 `dev`。README/CHANGELOG 明确「**no releases yet; consumers pin dev revs**」。 |
| 变更速度 | `CHANGELOG.md` 1.27 MB / **8,040 行 / 2,530 条**，只有一个 `## dev`；issue/PR 编号已到 **#11600+**（两个月 1.1 万+ 编号）；条目多为「不改代码也会改变应用输出」的行为变更；issue 当天修是常态（#5049/#5050 约 2–2.5 小时关闭）。 |
| 维护模式 | README：**"We don't take pull requests."** 由维护者（及其 agents）处理 issue；bug 只能等上游修或自己 fork。无 SLA、无 LTS/backport、无版本兼容承诺；单公司（Anomaly/OpenCode 生态）主导。 |
| 热度 | 同门 `anomalyco/opencode` 约 23.5 万 stars；Rune 首图/主题/kit 均围绕 OpenCode；HN 帖（2026-11-06）179 points/132 comments。**未找到 OpenCode 之外可核实的第三方生产采用**；示例约 40 个均为 first-party。 |
| 规模 | workspace 143 个成员（约 94 个 crates + 47 个 examples）；`crates/` 约 **10,892 个 `.rs`、约 484 万行**（含测试/生成数据）；`Cargo.lock` 318 个 package；项目自身 `rust-toolchain.toml` 钉 1.99.1 / edition 2024。 |
| 架构 | 纯 Rust DSL：`fn view(s: &S, cx: &mut Cx<S>) -> El`，`row()/col()/el()/text()`，`.key()`、带 `&mut S` / `&mut Tx` 的 `on_press` 处理器、`Live<T>`/`Latest<T>`/`rune::task`、`rune::machine`、`region`/`memo` 缓存；不依赖 React/JS 运行时。 |
| 渲染 | 自研 `rune-gpu` 直连 **Metal / DX12 / Vulkan / WebGPU**；**没有 GL/OpenGL 后端，也没有 wgpu/winit/Parley**（源码已迁到第一方 `rune-window`/`rune-font`/`rune-justify`/`rune-unicode`；README/ARCHITECTURE 的 Parley/wgpu 描述是过时残留）。Windows 通过 System32 动态加载 `d3d12/dxgi/dcomp/d3dcompiler_47/dwrite/imm32/uiautomationcore` 等；**CPU-first** 首帧用 `CpuPainter` 软件绘制，WARP/无 GPU 时可回退纯 CPU（但默认/精简特性组合需实测，曾出现 `default-features=false` 静默失效 CPU 回退的 issue）。 |
| 文本/CJK | 自研 SFNT/TTC/TrueType/CFF、GSUB/GPOS 排版、复杂脚本（阿拉伯/希伯来/印度系等）、COLR/sbix/CBDT emoji、Unicode 17、Knuth–Plass 断行；Windows 用 DirectWrite `MapCharacters` 回退，内置 `msyh.ttc`/`segoeui.ttf` 快路径。**中文被真实使用并修过 bug，但 2026-12-17 仍有 Windows 100% DPI 下微软雅黑竖笔粗细不匀（#9281，带 needs-design 标签，12-19 关）**；生僻字/繁体/日韩/emoji 质量未独立验证。 |
| Windows IME | IMM32 路径（`ImmGetContext/ImmGetCompositionStringW/ImmSetCompositionWindow/ImmSetCandidateWindow/ImmNotifyIME` 等），含 GCS_COMPSTR/COMPATTR/COMPCLAUSE/CURSORPOS、候选窗 dwIndex 0..3、IMR_QUERYCHARPOSITION/reconversion/document feed、失焦取消组合等；**不是自建 TSF Text Service**，微软拼音等 TSF 输入法走 IMM32 兼容层。真实缺陷案例：**#5049**（12-09 开/关，预编辑只带光标/子句属性时更新被丢、UTF-16 代理对光标偏移错）、**#5050**（同日，候选窗定位未处理 IMN_OPENCANDIDATE/dwIndex>0/底部翻转/QUERYCHARPOSITION，点名 Microsoft Pinyin 等）。当前源码已重构修复，但**这只是 7 周龄项目在 12 月才补上的关键输入路径**，真实微软拼音/搜狗/微信输入法端到端未独立验证。 |
| 无障碍 | 自研 `rune-a11y`（不是 AccessKit），Windows 侧实现 UIA provider（TextPattern/TextPattern2 等），默认 `accessibility` feature；`El::role/.label/.checked/.expanded`、TextEdit 暴露 value/caret/line ranges，`--tree`/`accessibility_json` 可查；组件有 golden 测试。但 Windows UIA 仍在高频修：**#11623（12-22 open）** UIA 按词导航在逗号等标点处停住；#11206/#11138/#11121 于 12-21 才关（NVDA 读 "space"、Chrome FrameworkId、未命名可聚焦 Pane）。认真在做，但离「经过验证的稳定」还有距离。 |
| 其他 Windows bug | #10715（12-20 关，WARP 透明窗图层合成错误/RootSignature 失败）、#8144（12-16 关，Win11 debug 找不到 GPU 适配器）、#8165（12-16 关，最大化 0xC000041D 崩溃）、#8926（12-16 关，`default-features=false` CPU 回退静默失效）、#8958（open，Windows 纯 CPU 窗口 GPU fallback 设计未定）、#9862/#9866（open，MSIX 更新路径/打包限制）。GPU/驱动兼容性仍在补齐。 |
| 体量/性能 | 未实测二进制大小、冷启动、编译时间。官方单机自测（2026-11-25，Win11，hello 一行文字）：空窗私有工作集 **Intel Iris Xe 22.2 MB / RTX 3080 Ti 69.6 MB**，纯 CPU 行 9.5/9.7 MB；同机 GPUI hello 37.5/31.9 MB（官方口径，未经独立验证）。`--tooling` 关可省约 3.48 MB。完整 debug info 曾令测试构建用到 18–23 GB 内存（耗时/内存侧面证据）。 |
| 组件 | `rune-kit` + `rune-kit-core` 提供约 **50–60 个**控件/复合组件（官方 README 未给统一数字）：Button(10 变体×5 尺寸)/IconButton/Link/Switch/Checkbox/RadioGroup/Slider/RangeSlider/SegmentedControl/TextInput/TextArea/Field(错误态)/TimeField/DateTimeField/ColorPicker/NumberField/DatePicker/ShortcutRecorder/Select/Combobox/PopupList/Menu/context_menu/Popover/HoverCard/Tooltip/Dialog/Toast/Callout/Badge/Accordion/Collapsible/Spinner/Progress/Card/Tree/FileTree/Table/Markdown(CommonMark+GFM、流式、80 语言高亮、Mermaid)/DiffView(统一/分栏)/code_editor/Sidebar/Toolbar/SplitView/Page 等。**系统托盘/原生文件对话框/多窗口/无激活 overlay 在核心 `rune`，不在 kit**。覆盖设置页表单很齐，且 Markdown/Diff 是 AI 面板的潜在亮点。 |
| 许可 | MIT 为主；但 `rune-text-fonts` 为 MIT AND OFL-1.1（Inter/IBM Plex Mono 等），`rune-highlights` MIT AND Apache-2.0，`rune-svg` MIT AND BSD-3-Clause，`THIRD_PARTY_NOTICES` 另有 KaTeX 字体、Chromium 光标位图等；分发需保留各自声明（非 copyleft 级，但需合规清单）。 |

### 5.3 优点

- **功能版图与 Imee 高度重合**：表单、文本编辑（单行/多行/富文本/只读/选区/撤销/IME）、原生文件对话框、多窗口、托盘、无激活 overlay、系统字体/私有字体、UIA 无障碍，一个框架全覆盖；`rune-kit` 的组件清单几乎就是「下一代 Imee 设置 + AI 面板」的愿望清单。
- **Agent 原生 QA 是真正的差异化**：release 也可开 `tooling` 支持 headless `--snap` 出 PNG、`--tree` 导出元素树、脚本化输入、`accessibility_json`/无障碍动作；确定性虚拟时钟、无显示服务器也能跑。Imee 当前高度依赖 README/TESTING 的实拍与人工驱动（AI host 仅 7 个纯函数测试、GUI 零自动化）；Rune 能让「agent 自己改 UI、自己截图/tree diff 验收」成为工作流。这是它相比 GPUI/iced/egui 最值得战略关注的点。
- **CPU-first + WARP 兜底**的思路比纯 GPU 框架更适合 Windows 低配/远程环境；自研文字栈对中文有快路径；Windows IME 桥设计覆盖很全（含候选窗定位、reconversion、子句）。
- **MIT + 极快修复速度 + 活跃社区热度**；如果团队愿意深度绑定，可以影响上游 issue（但不能提 PR）。

### 5.4 缺点与对 Imee 的具体风险

- **年龄与发布状态**：2 个月、无 release、无 crates.io、只能 git rev；issue 号 1.1 万+、变更日志 2,530 条。**现在就把它作为生产依赖，相当于把自己变成该框架的最大规模外部 beta 用户之一。**
- **文档漂移**：README/ARCHITECTURE 仍写 Parley/wgpu/winit，而源码已是自研文本栈 + 自研 DX12/Vulkan/Metal/WebGPU；同一 dev 快照中 issue 引用的目录 12 天内已搬迁。选型/排障必须读 pin 的源码；外部教程很快过期。
- **Windows 中文输入/渲染/无障碍仍在边用边修**：12-09 修了两处严重 IME 预编辑/候选窗 bug；12-17 还有 1x 微软雅黑竖笔不匀；12-22 UIA 标点分词仍 open；GPU/WARP 兼容 12 月才补多个崩溃。对输入法而言，**AI 面板和设置窗的文本框正是 IME 高频场景**；虽然 Imee 核心候选窗不用它，但这两个窗口是用户每天输入的入口，不能接受丢字/候选窗错位/卡预编辑。
- **AI 面板的硬集成未知**：Rune 源码里**未发现**「剪贴板位图 → 编辑器附件/预览」的开箱路径（富文本剪贴板只有文本/HTML/RTF；`El::pill_image` 不等同截图附件）；Imee AI 面板用 `WM_COPYDATA` 接收原生语音提交并依赖自定义窗口消息/子类化，Rune 接管 wndproc + 多个 subclass hook，**公开 API 是否允许安全挂接自定义 `WM_*`/`WM_COPYDATA` 未核实**；HTTP/`request_repaint` 语义也需重接。这些对设置页不是问题，对 AI 面板可能是硬阻断。
- **候选窗/语音浮窗明确不推荐**：`App::overlay` 虽支持 `WS_EX_NOACTIVATE`、点击穿透、预热、排除截屏，但它是给 HUD/字幕/提示条设计的，不是 IME 候选窗专用；把 DX12 GPU 设备、驱动/WARP 风险、20–70 MB 级基线带进输入热路径，不如继续 GDI。候选窗还涉及 IMM32 `CANDIDATEFORM` 与 `WM_IME_*` 子类化，与自绘 GPU overlay 叠加会放大 bug 面。
- **治理/供应链**：无 PR 通道、agent 维护、单公司战略依赖、无 release/弃用策略；git 依赖 + 318 包 + 484 万行源码的构建/审计负担；升级跟随可能每 2–4 周要 0.5–1 人日，遇到 wgpu→DX12 这类重构翻倍；自带 `rune bundle` Windows 只有 portable/zip/msix、无 MSI，MSIX 更新路径仍 open，Imee 现有安装器/签名/TSF 注册流程仍需自留。
- **成本**：设置页 3,977 行从即时模式迁到 Rune 保留树/显式 key/队列 handler/DSL，估 **3–6 人周达到功能对齐 + 2–4 人周 IME/中文/无障碍/高 DPI 回归**；AI 面板另计 **≥4–8 人周**（且有三项硬未知）；合计 **8–14 人周**达到当前功能与稳定性，不含候选窗。远高于继续 egui（升级 3–5 人日 + 日常维护）。

### 5.5 判断与若做 PoC 的建议

**仅观察；当前不推荐用 Rune 替换任何生产界面。** 它的功能契合度与 agent 原生测试理念值得长期跟踪，但成熟度、文档一致性、Windows 中文输入/UIA/GPU 的近期 bug 密度与治理风险，使其不适合作为输入法产品的现网依赖。

若团队愿意花小成本获取一手证据：**1–2 周、1 名工程师、独立分支/crate、固定 dev rev**，只做一个**设置子页**（建议「外观与字体」）：Select/Switch/Slider/TextInput/TextArea/Field 错误态/Dialog/原生文件选择/后台任务进度/中文字体预览（加载 `msyh.ttc` 或用户 TTF/TTC，中英混排）。记录：MSVC 干净构建时间（目标 ≤30 min）、相对 egui 的 release 二进制增量（目标 ≤+15 MB）、冷启动（≤500 ms）、私有工作集（≤100 MB 或不超 egui 基线 2×）、Intel 集显 / NVIDIA / WARP 或 RDP / 纯 CPU 四套环境、微软拼音 + 至少 1 个第三方输入法 ≥15 条用例（预编辑/候选窗跟随/上下翻页/数字选词/空格回车/Esc/退格/全角标点/中英切换/长句/emoji/失焦/点击中断）无丢字或严重错位、Narrator 可读核心表单、100–200% DPI 无豆腐块、headless `--snap`/`--tree` 可进 CI。**不要**在 PoC 中做 AI 面板、候选窗或全设置页迁移。止损条件：任一 IME 丢提交/候选窗严重错位/崩溃、GPU 花屏/DeviceLost、构建 >30 min 不可解、二进制增量 >25 MB、内存 >150 MB、或跟随一次 dev 升级成本 >0.5 人日。

**重评触发条件**：crates.io 出现 `rune-ui*` 正式版本（不再是 `0.0.0-dev.N`）或有 tagged release + 稳定/弃用策略；连续 1–2 个季度 Windows 微软拼音/搜狗/微信输入法 + Narrator/NVDA 无新开高优 bug；出现 OpenCode 之外可核实第三方生产应用；Imee 确实需要 egui 难以覆盖的富内容/虚拟表格/动画能力且 Rune 提供迁移支持。

---

## 6. 其他 Rust GUI 方案（横向速览，详见 [alternatives.md](research/gui/alternatives.md)）

| 方案 | 最新状态（2026-12-22 快照） | 许可 | 对 Imee 的结论 |
|---|---|---|---|
| **iced 0.14** | 0.14.0 **2025-12-07**；到 2026-12-22 无新 `iced` 正式版，仅 `iced_winit`/`iced_tiny_skia` 0.14.1 子 crate 补丁（2026-09）；master 为 0.15.0-dev（wgpu 30、vello_cpu，未发）；32.4k stars，提交活跃；Elm 架构（State/Message/view/update），wgpu + tiny-skia 软件回退；0.14 新增原生 IME（#2777，覆盖 text_input/text_editor/combo_box，PR 评论有 Windows 11 + Weasel 实测）；仍 open：Windows 日文 IME 转换弹窗错位 #3189、无 per-widget IME opt-out #3525、无障碍缺失 #552；README 自称 experimental | MIT | **若必须换库，唯一值得先做 3–5 人日小 PoC 的通用替代**；但一年无新正式版、无障碍弱、微软拼音/搜狗未验证，需设否决项；可等 0.15 稳定再全量。不是「现在换」的建议 |
| **Slint 1.19** | 1.19.1 **2026-11-24**，约 1–2 个月一版，25.1k stars；声明式 `.slint` DSL + 代码生成；默认 femtovg（OpenGL ES 2.0）+ software 回退，Skia 可选；默认 AccessKit；IME 有持续修补，但 #10861 失焦丢字、#15608 preedit 下划线 open；Windows 简体中文回退 bug #14829 于 2026-11-09 关 | **GPL-3.0-only OR Royalty-free-2.0 OR Software-3.0**（master 已见 Software-4.0）：闭源可免费但须展示 AboutSlint 或 MadeWithSlint 徽标；不署名/embedded 需商业授权；GPL 路线下含 Slint 的 `imee-gui` 发行物整体须 GPLv3，不能只按 MIT 分发、不能闭源分支 | 技术第二选择，但**许可/署名是前置决策**；坚持 MIT-only 且不署名 → 排除；接受署名/购买授权/愿 GPLv3 合规才可并列 PoC。非法律意见，需法务确认 |
| **Tauri 2.13 / Dioxus 桌面** | Tauri 2.13.1（2026-12-12，114k stars，补丁频繁）；Dioxus crates 稳定 0.7.10（2026-07-30），0.8 alpha.4，GitHub tag v0.7.12 未上 crates；桌面均走 WebView（wry/tao） | Apache-2.0 OR MIT；WebView2 是微软专有运行时 | **排除**作为设置/AI 宿主：Tauri 官方文档离线内置 WebView2 安装器约 **+127 MB**、固定版约 **+180 MB**，默认/embed bootstrapper 需联网安装；与 24.75 MB 离线自包含冲突；引入 HTML/CSS/JS 第二技术栈；WebView2 的 IME 未实测；Dioxus 版本/生态更不稳。仅未来做独立在线 Web 产品（如词库市场）再考虑 Tauri |
| **Makepad** | `makepad-widgets 1.0.0` 停在 2025-05-13，仓库 2026-12 仍提交、有 2026-11 tag 但未发 crates；7.7k stars、90 天 3,527 下载；`live_design!` DSL，偏图形/创意/游戏 | MIT OR Apache-2.0 | 排除：发布与生态滞后、Windows 中文 IME/无障碍无证据 |
| **Freya** | 稳定 0.5.4（2026-11-22），0.6.0-alpha.5（2026-12-13），3.5k stars；Skia + Dioxus 风格声明式；IME 高 DPI 候选窗 2026-12-22 刚修、Windows IME 左右键 2026-11-24 刚修 | MIT | 观察：仍是 alpha 高频迭代，Windows 中文输入刚在修，包体（Skia）未量化 |
| **Xilem / Masonry** | 0.5.0（2026-12-03），5.7k stars；官方自称 experimental，patch 也可能破坏 API；MSRV **1.100 > 本机 1.99.1**；缺 Windows 中文 IME 证据 | Apache-2.0 | 排除/长期观察：太早期 + 工具链不满足 |
| **Floem** | `floem 0.2.0` 自 2024-11-14 无新发布，主分支仍 0.2.0；仓库活跃（Lapce 血统），细粒度响应式，wgpu/vger/vello；IME 靠下游 fork | MIT | 排除：发布滞后、只能跟 git、无 Windows 中文 IME/无障碍证据 |
| **Vizia** | 0.5.0（2026-12-12），2.4k stars，90 天 1,127 下载；声明式响应式，Skia；中文输入 issue #452 到 2026-03 才关 | MIT | 排除/观察：小众、慢、缺 Windows IME 验证 |
| **Ribir** | 0.4.0-alpha.65 停在 2026-04-21，已约 8 个月无提交/发布；90 天 410 下载；声明式宏 DSL，自有 Painter | MIT | 排除：自述文字/IME 仍 rough，项目暂停 |
| **WebView2 / WinUI 3 / C# 重写设置** | WebView2 见 Tauri 行；WinUI 3 可给最 Windows 原生观感 + 完整 UIA/IME，但要把 Rust+egui 单栈拆成 Rust 核心 + C#/XAML 双栈，.NET + Windows App SDK 运行时、打包/TSF 注册更复杂，团队无 WinUI 经验 | — | 仅当「Fluent 原生观感 + 完整 UIA」成为硬需求时再评估；现在不值得；解决不了候选窗 |
| **原生 Win32/GDI（候选窗现状）** | 已实机验证；DirectWrite 是系统自带、无新增运行时，可渐进替换文字测量/光栅（`IDWriteTextLayout`、fallback、ClearType、彩色字），保留 GDI 回退；Direct2D 全面重写风险大于收益 | Windows 系统 API | **候选窗继续原生**；若想提升观感，单独立项做 DirectWrite 文字路径 PoC；设置应用不要改纯 Win32 重写 |

**关于 iced 的说明**：它不是 egui 的「升级替代」，而是如果组织决定「必须换一个更结构化的声明式/Elm 架构」，目前最合理的起点。但基于当前证据，**先升级 egui 的期望收益仍高于转 iced**。

---

## 7. 决策矩阵（定性，仅作辅助）

评分针对「Imee 当前需求」而非通用框架优劣；egui 0.38 指升级后的状态，GPUI/Rune 评分含未实机验证的保留。

| 方案 | 成熟度/生产验证 | Windows 适配 | 中文/IME（对 Imee 的窗口） | 组件/开发效率 | 包体/构建/供应链 | 许可 | 迁移成本（越低越好） | 综合建议 |
|---|---|---|---|---|---|---|---|---|
| **egui 0.38.1（升级）** | 4.5（长期活跃，0.38.1 新但 0.38.0 已 3 周） | 4（Imee 已验证 glow；RDP 老问题需留意） | 3.5–4（0.34–0.38 明显改进；#9308/#8763 需实测） | 4.5（现有 UI 与经验） | 4（无新运行时；feature 写全） | MIT/Apache | 5（3–5 人日） | **首选：立即升级** |
| egui 0.31.1（不动） | 4（但落后 21 个月） | 4（现网稳定） | 3（拿不到新修复） | 4.5 | 4 | 同上 | 5 | 仅发布冻结/无回归人力时暂用 |
| **GPUI 0.3 + gpui-kit 1.1** | 3.5（Zed + Longbridge Pro 生产；框架本身 pre-1.0、0.3.0 仅 13 天） | 3（D3D11 实机在跑，但 #260/#515/#826 等 open） | 2.5（#218/#165/#135/#118 直接相关；中文输入体验未验证） | 4（gpui-kit 组件丰富，但需新学 retained/entity 模型） | 2.5（DX11/fxc、大依赖、未测体积/内存） | Apache-2.0（法务可确认） | 1.5（5–9 人周） | **仅观察**；只在 AI 工作台立项时做 2–3 周单面板 PoC |
| **Rune pre-release** | 1.5（2 个月、无 release、无第三方生产证据） | 2（DX12/WARP 12 月仍在修多个崩溃；IME/UIA 最近在修） | 2（纸面强、IMM32 桥真实，但 12-09 才修严重 IME 预编辑/候选窗 bug；第三方输入法未验证） | 4（rune-kit 组件覆盖高；但 DSL/保留树需重学，docs 漂移） | 1.5（git rev、318 包/484 万行、构建/体积未测） | MIT + 第三方资产声明 | 1（8–14 人周） | **仅观察**；若验证，1–2 周只做设置子页 PoC |
| iced 0.14 | 3.5（32k stars，维护活跃；但一年无新正式版） | 3.5（wgpu/tiny-skia；Win11+Weasel IME 有实测） | 3（0.14 IME 真实；#3189/#3525 open；微软拼音未验证） | 3（Elm 重写；生态小于 egui） | 3（wgpu/cosmic-text，体积未测） | MIT | 1.5（重写） | 若必须换库，唯一先做小 PoC 的通用替代；否则观察 0.15 |
| Slint 1.19 | 4 | 4 | 3.5（IME 活跃修补；#10861/#15608 open） | 3（DSL 学习；重写） | 3（femtovg/Skia 包体未测） | GPL / 署名免费 / 商业 | 1.5（重写） | 许可可接受时才考虑 |
| WebView 系（Tauri/Dioxus） | 3–4（Tauri 很成熟；Dioxus 次之） | 3.5（Chromium 渲染好；依赖 WebView2） | 3（理论成熟，未实测；Dioxus 有 IME bug） | 2（换 Web 栈） | 1（+127–180 MB 或联网） | Apache/MIT + 微软条款 | 1（重写） | 排除；仅独立 Web 产品考虑 Tauri |
| 原生 Win32/GDI 候选窗 | 5（Imee 已验证） | 5 | 5（自己控制） | —（仅候选窗） | 5（无新依赖） | 系统 API | — | **保持**；DirectWrite 文字渐进升级另立项 |

---

## 8. 推荐路线图与触发条件

### 8.1 建议动作（按优先级）

1. **P0：升级 egui/eframe 到 0.38.1**（两步提交）。改两个 `Cargo.toml` feature 为 `["glow","default_fonts","clipboard","links"]`（按需加 `"accesskit"`、`"system_fonts"`），修 5 类 API 破坏，跑第 3.4 节 P0 手测。保留 glow，不同步切 wgpu。回滚容易（两 crate + lock）。
2. **P0/P1：候选窗 DirectWrite 文字路径 PoC（独立于 GUI 库）**。保留 GDI 回退；验证私有字体、DPI、命中测试、首帧延迟、内存。若成功，它比任何 GUI 换库都更直接提升「输入法质感」。
3. **P1：工程减债**。
   - 把 `imee-gui/src/main.rs` 拆为 `main.rs`（入口/App 状态/胶水）+ `theme.rs` + `pages/{general,library,menus,appearance,voice,ai,diagnostics}.rs` + `widgets.rs`；纯重构，独立提交。AI host 已有模块化基础。
   - 给 AI host 的文本提交/选区逻辑补单测；用 `egui_kittest` 给设置关键路径与 AI 文本输入做 headless smoke/截图基线（等字体稳定后）；建立真实 IME 手测矩阵（Win11 微软拼音 + Weasel + 可选搜狗/QQ 拼音；Win10 若仍支持）。
   - 升级后开启 AccessKit 并给自绘可点卡片/圆点/logo 补 `accessible_name`/`Role`；以 Narrator 能走完「选目录→检测→部署→选方案→改外观→保存」为验收。注意 ComboBox 弹层已知缺陷（#9302/#9339），必要时提供键盘替代。
   - 建 `imee-gui` / `imee-ai-host` release 体积、冷启动、内存基线；当前只有 debug AI host 14.97 MB 与安装器 24.75 MB，无法判断回归。
4. **可选探索（不影响主线）**：
   - Rune：条件触发后做 **1–2 周设置子页 PoC**（验收/止损见 §5.5 与 rune.md §8）。
   - GPUI + gpui-kit：仅当「AI 面板升级为富工作台」立项时做 **2–3 周 AI 面板切片 PoC**（验收见 §4.4 与 gpui.md §6）。
   - iced：若必须换库，先做 **3–5 人日**文本输入/IME/字体/体积切片 PoC，并等 0.15 稳定再做全量决策。
5. **暂不做**：全量迁移到 Rune/GPUI/iced；重写候选窗为 GPU；重写设置为 WinUI 3/WinForms；引入 WebView 前端。

### 8.2 什么时候需要重新评估「换库」

| 触发信号 | 动作 |
|---|---|
| egui 升级后出现无法在 1 周内解决的 IME/字体/崩溃回归，或未来升级跨度再次拉到 1 年以上 | 冻结版本评估；启动 iced 小 PoC；检查上游 issue/修复节奏 |
| AI 面板路线升级为「流式 Markdown + 代码/diff + 历史会话 + 数据表」的重工作台，且 egui 实现成本明显高 | 做 GPUI+gpui-kit（生产成熟度优先）或 Rune（agent 测试/设计体系优先）单面板 PoC，按 §4.4/§5.5 验收 |
| 无障碍成为硬性采购/合规要求 | 先做 egui 0.38 + AccessKit 实测；若 ComboBox/自定义控件/读屏质量不达标，再比较 Slint（默认 AccessKit）与 GPUI/gpui-kit |
| Rune 发布正式 semver、上 crates.io、连续 1–2 季度 Windows 中文 IME + UIA 无高优回归、出现第三方生产采用 | 重评 Rune；可从新窗口/新功能试点，不先动现网 |
| gpui 1.0 或明确稳定策略；#218/#165/#135/#118/#260/#826 关闭且微软拼音 + Rime/Weasel 实测通过 | 重评 GPUI + gpui-kit |
| 需要独立在线 Web 产品（词库市场、账号、帮助中心） | 单独评估 Tauri 2.13，不替换设置/AI 宿主 |

---

## 9. 研究边界与未验证项

- 所有结论基于 **2026-12-22** 的公开信息与仓库只读检查；Rune 处于每日变动期，GPUI 0.3 发布仅 13 天，事实可能很快变化。
- **未编译/运行**任何替代库，也未修改 Cargo 依赖或执行 `cargo build`；升级兼容性为对 0.38.1 crates.io 源码的签名级核对 + 官方 CHANGELOG，仍需在分支 `cargo check` 与真机回归确认。
- 未实测 GPUI、Rune、iced、Slint 的二进制大小、冷启动、内存、帧率；相关数字仅有官方口径或 issue 用户自报。Rune 的官方 hello 内存数据未经独立验证；GPUI/Rune 的编译耗时无可靠公开数据。
- 未在真实微软拼音/搜狗/微信输入法下运行 GPUI/Rune/iced 的 IME；只核实了源码实现、issue 状态和公开测试记录。Imee 现有 egui 0.31.1 的中文 IME 手感亦未在本轮重新实测。
- GitHub 未认证 API 配额在调研期间耗尽，部分 issue 仅核实标题/状态/日期，未读正文与修复 commit（各专题文档已逐项标注）；许可分析为工程解读，不构成法律意见（尤其 GPUI 许可证文本 NOASSERTION、Slint 三重许可、Rune 第三方资产）。
- crates.io 下载量包含 CI/镜像/重复拉取，不等于用户数；GitHub stars 受社交热度影响（Rune 的 13.9k 与 OpenCode 生态高度相关，推断）。

---

## 10. 关键来源（访问日期均为 2026-12-22）

- 本仓库：`crates/imee-gui/Cargo.toml`、`crates/imee-ai-host/Cargo.toml`、`Cargo.lock`、`crates/imee-gui/src/main.rs`、`crates/imee-ai-host/src/main.rs`、`docs/ARCHITECTURE.md`、`docs/TESTING.md`、`README.md`、`scripts/build-release.ps1`、`dist/Imee-Setup-0.14.1-win-x64.exe`。
- egui：<https://crates.io/crates/egui>、<https://crates.io/crates/eframe>、<https://github.com/emilk/egui>、<https://raw.githubusercontent.com/emilk/egui/master/CHANGELOG.md>、<https://github.com/emilk/egui/issues/9308>、<https://github.com/emilk/egui/issues/8763>、<https://github.com/emilk/egui/issues/2573>、<https://github.com/emilk/egui/issues/9302>、<https://github.com/emilk/egui/issues/9339>、<https://github.com/emilk/egui/issues/9342>、<https://github.com/emilk/egui/issues/9054>、<https://github.com/emilk/egui/issues/3165>。
- GPUI：<https://github.com/zed-industries/gpui>、<https://crates.io/crates/gpui>、<https://gpui.rs/docs/platforms/windows/>、<https://gpui.rs/docs/app/accessibility/>、<https://gpui.rs/docs/reference/versioning/>、<https://github.com/zed-industries/gpui/issues/218>、<https://github.com/zed-industries/gpui/issues/165>、<https://github.com/zed-industries/gpui/issues/135>、<https://github.com/zed-industries/gpui/issues/118>、<https://github.com/zed-industries/gpui/issues/826>、<https://github.com/zed-industries/gpui/issues/85>、<https://github.com/zed-industries/gpui/issues/260>、<https://github.com/zed-industries/gpui/issues/515>、<https://github.com/longbridge/gpui-kit>。
- Rune：<https://github.com/anomalyco/rune>、<https://github.com/anomalyco/rune/blob/dev/README.md>、<https://github.com/anomalyco/rune/blob/dev/crates/rune/README.md>、<https://github.com/anomalyco/rune/blob/dev/crates/rune-kit/README.md>、<https://github.com/anomalyco/rune/blob/dev/ARCHITECTURE.md>、<https://github.com/anomalyco/rune/blob/dev/CHANGELOG.md>、<https://github.com/anomalyco/rune/issues/5049>、<https://github.com/anomalyco/rune/issues/5050>、<https://github.com/anomalyco/rune/issues/9281>、<https://github.com/anomalyco/rune/issues/11623>、<https://github.com/anomalyco/rune/issues/6275>、<https://crates.io/api/v1/crates/rune-ui>（404）及 rune-rs 的 <https://crates.io/crates/rune>。
- 其他：<https://github.com/iced-rs/iced>、<https://crates.io/crates/iced>、<https://github.com/slint-ui/slint>、<https://crates.io/crates/slint>、<https://github.com/longbridge/gpui-kit>、<https://github.com/DioxusLabs/dioxus>、<https://github.com/tauri-apps/tauri>、<https://github.com/makepad/makepad>、<https://github.com/marc2332/freya>、<https://github.com/linebender/xilem>、<https://github.com/lapce/floem>、<https://github.com/vizia/vizia>、<https://github.com/RibirX/Ribir>；各具体 issue/文档链接见 [alternatives.md](research/gui/alternatives.md) 来源索引。

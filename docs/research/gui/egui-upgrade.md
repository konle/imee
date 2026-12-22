# egui / eframe：0.31.1 → 0.38.1 演进与 Imee 升级评估

- 调研日期：2026-12-22（Asia/Shanghai）；所有 URL 的访问日期均为 2026-12-22。
- 范围：`crates/imee-gui`、`crates/imee-ai-host`（仅这两处依赖 eframe/egui；`Cargo.toml` 中其余 crate 与 `.rs` 搜索均未发现 egui 引用，已核实）。
- 方法：① 通读 `emilk/egui` 官方 `CHANGELOG.md` 及 `eframe / epaint / egui-winit / egui_glow / egui-wgpu / egui_kittest` 各 crate 的 CHANGELOG；② 用 crates.io API 核实每个版本的发布时间、MSRV、feature 定义；③ 下载 crates.io 上 `egui 0.31.1 / 0.34.0 / 0.35.0 / 0.37.0 / 0.38.1`、`epaint 0.31.1 / 0.38.1`、`eframe 0.31.1 / 0.34.0 / 0.38.1` 源码，**逐项核对方法签名**；④ `cargo tree --offline -e features`（不编译）核实当前 feature 解析；⑤ GitHub issue HTML 核实状态/日期。
- 未执行 `cargo build`（任务约束），因此"能编译/行为不变"均为**源码签名级结论**，不是实测结论；凡属推断均标注「推断」。
- 标注约定：**【已核实】**＝官方 CHANGELOG / crates.io / 源码 / issue 页面直接可见；**【推断】**＝基于已核实事实的判断或工作量估计。

---

## 0. 结论速览（TL;DR）

1. **推荐：目标版本 0.38.0/0.38.1，以"分两步提交"的方式落地**——先 `0.31.1 → 0.34.3`（只做第一波机械改名，跑通全部回归），再 `0.34.3 → 0.38.1`（补第二波 Panel / `Context::style` / `CCursor` 改动，同时显式补齐 feature flag）。若人力紧，**直接从 0.31.1 跳到 0.38.1 也可接受**：全部破坏点都是机械的，0.34 只是降低单次 diff 风险，并不是收益终点。**不推荐停在 0.34/0.36/0.37**（理由见 §7）。
2. **保持 0.31.1 不动（A）只应在"近期发布冻结 / 无真机回归人力"时采用**；0.31.1 发布于 2025-03-05，已落后 9 个小版本、21 个月，且 0.32–0.38 正好集中了 Windows 中文/IME 的关键修复（见 §3）。
3. **本次升级最大的坑不是 API，而是 `default-features = false` 下的 feature 列表**：eframe 0.31.1/0.34.0 在依赖里**硬编码**了 `egui-winit` 的 `clipboard` 与 `links`；**0.36.0 起 `links` 改为 eframe 的可选 feature（默认开，`default-features = false` 时不再生效），0.37.0 起 `clipboard` 也改为可选 feature（默认开）**。若升级到 0.38 仍只写 `features = ["glow", "default_fonts"]`，**Ctrl+C/V、`ctx.copy_text`、超链接会静默失效**（终态若是 0.36.x 则仅超链接失效），AI host 的"Ctrl+V 粘贴文字/图片"逻辑（`crates/imee-ai-host/src/main.rs:950-976` 的注释明确依赖 egui-winit 行为）会直接受影响。必须改为 `features = ["glow", "default_fonts", "clipboard", "links"]`，并按需追加 `"accesskit"`、`"system_fonts"`。**【已核实：eframe 0.31.1/0.34.0/0.36.0/0.37.0/0.38.1 的 Cargo.toml】**
4. **源码核对后，真正会让 0.31.1 代码编译失败的只有 4+1 类**（详见 §4）：
   - `eframe::App::update` → 必须实现 `fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame)`（0.34 起 `update` 被弃用且 `ui` 为必需方法，0.35 删除 `update`）；`gui/main.rs:3772-3808`、`ai-host/main.rs:908-1048`。
   - `SidePanel::left(..).exact_width(..).show(ctx, ..)` → `Panel::left(..).exact_size(..).show(ui, ..)`；`CentralPanel::..show(ctx, ..)` → `.show(ui, ..)`（0.35 起；0.34 仅弃用）；`gui/main.rs:1244-1251, 3789-3791`、`ai-host/main.rs:980-982`。
   - `ctx.style()` / `ctx.set_style(..)` → `ctx.global_style()` / `ctx.set_global_style(..)`（0.34 弃用，0.35 删除）；`gui/main.rs:3867, 3877`、`ai-host/main.rs:894, 906`。
   - AI host 原生提交：`range.sorted()` 在 0.35 已不存在，且 `CCursor.index` 从 `usize` 变成 `CharIndex(pub usize)`；`ai-host/main.rs:48-78`（使用于 54/56-57/61-67）。
   - 仅告警：`egui::Id::new` 在 0.37 起 deprecated（仍存在）；`ai-host/main.rs:141-142`。
5. **以下曾被怀疑的点经源码核对是兼容的，无需修改**：`Frame::NONE` / `Frame::new()` / `.corner_radius(10.0)` / `.inner_margin(Margin::same(i8))`、`Margin`（仍为 `i8`）、`FontDefinitions` + `FontData::from_owned`、`TextEditState`/`load_state`/`store`/`set_char_range`/`CCursorRange::one|two`/`CCursor::new(usize)`、`ColorImage::from_rgba_unmultiplied` + `TextureOptions::LINEAR` + `ctx.load_texture` + `Image::new((TextureId, Vec2))`、`TextureHandle::id()`、`ViewportBuilder`/`ViewportCommand::{OuterPosition, InnerSize, Focus}`/`NativeOptions { viewport, .. }`/`eframe::run_native`/`CreationContext.egui_ctx`、`ComboBox::from_id_salt`+`selected_text(String/&str)`、`ui.selectable_label`、`Checkbox::without_text`、`Slider` 的 `custom_formatter/integer/step_by/logarithmic`、`Event::Key` 的字段、`Copy` trait 的 `ctx.copy_text`。**【已核实：0.38.1 源码】**
6. **工作量（推断）**：首轮编译修复约 **0.5–1 人日、净改约 60–110 行**（4 个文件：2 个 `Cargo.toml` + 2 个 `main.rs`，另有 `Cargo.lock`）；完成含 IME/剪贴板/字体/AccessKit/GPU 手测的可靠交付约 **3–5 人日**。风险等级：**中低**（机械性 API 破坏 + 需真机验证的视觉/IME 回归）。
7. **0.38.1 刚发布约 7 天是否要等 0.38.2 / 退回 0.37？** 0.38.1 中 `eframe` 与 `egui_glow` 的 CHANGELOG 均为 "Nothing new"，`egui` 仅一条文档澄清，实际改动集中在 `epaint`（文本渲染性能/位图着色）与 `egui-wgpu`（截图修复、Windows 新配置项），**0.38.0→0.38.1 无 API 变更**；0.38.0 本身已发布 3 周。**【已核实】** 因此无需为"等 0.38.2"推迟；用 `=0.38.1` 或 `Cargo.lock` 锁住即可。0.37.0 虽然已沉淀 2 个月，但**缺少 0.38.0 的 Windows 系统字体 CJK 修复（#8849、#8804 等，见 §3 0.38.0）与 IME 重聚焦不中断修复（#8885）**，作为终态不划算（§7）。

---

## 1. 版本时间线（crates.io 实时核实）

数据来源：`https://crates.io/api/v1/crates/{egui,eframe,egui_glow,egui-wgpu,egui-winit,epaint}` 的 `versions[].created_at / rust_version` 与 `features`，访问于 2026-12-22。发布时间原文为 UTC；括号内为北京时间（UTC+8）。

| 版本 | 发布时间（UTC，已核实） | egui MSRV | eframe 默认渲染后端 | 与 Imee 相关的 eframe feature 变化 |
|---|---|---|---|---|
| 0.31.1（当前锁定） | 2025-03-05 07:30 | 1.81 | **glow**（`default` 含 `glow`） | `egui-winit` 硬编码启用 `clipboard`、`links`；`accesskit` 为可选 feature（默认开，但 Imee 关） |
| 0.32.0 | 2025-07-10 14:51 | 1.85 | glow | 无关键变化 |
| 0.32.1 / .2 / .3 | 2025-08-15 / 09-04 / 09-12 | 1.85 | glow | 仅修复 |
| 0.33.0 | 2025-10-09 14:29 | 1.88 | glow | 仅修复/插件；`egui/accesskit` 仍可选 |
| 0.33.2 / .3 | 2025-11-13 / 12-11 | 1.88 | glow | 仅修复 |
| 0.34.0 | 2026-03-26 11:05 | 1.92 | **wgpu**（`default` 首次改为 `wgpu`，不再含 `glow`；`glow` 仍保留为可选 feature） | `accesskit` feature 被移除，egui **始终依赖 accesskit**；OS 适配仍由 eframe `accesskit`→`egui-winit/accesskit` 控制；`egui-winit` 依赖**仍硬编码 `clipboard` + `links`** |
| 0.34.2 / .3 | 2026-05-04 / 05-27 | 1.92 | wgpu | 仅修复 |
| 0.35.0 | 2026-06-25 18:37 | 1.92 | wgpu | 删除全部 deprecated（含 `App::update`、`SidePanel`、`Context::style`） |
| 0.36.0 | 2026-08-05 10:36 | **1.95** | wgpu | `egui-winit` 依赖只再硬编码 `clipboard`；**`links` 成为 eframe feature（在 `default` 中默认开；`default-features = false` 时需显式加）** |
| 0.36.2 | 2026-09-08 15:11 | 1.95 | wgpu | 修复（含 Windows glow 子视口） |
| 0.37.0 | 2026-10-15 14:49 | 1.95 | wgpu | `egui-winit` 依赖改为 `default-features = false`；**新增可选 `clipboard`**（#8392）；新增 `system_fonts`（**默认开**，#8512）；`default` 含 `accesskit, clipboard, default_fonts, links, system_fonts, ...`；`default_fonts` 不再是 egui 的默认 feature（但 eframe `default` 仍带 `default_fonts`） |
| 0.38.0 | 2026-12-01 16:28 | 1.95 | wgpu | 无 feature 变化 |
| **0.38.1（最新）** | **2026-12-15 14:21**（北京时间 22:21） | 1.95 | wgpu | 无变化；`eframe`/`egui_glow` 条目为 "Nothing new" |

补充核实：
- 官方 `CHANGELOG.md` 顶部写 `## 0.38.1 - 2026-12-14`，是发布者本地日期；crates.io 的 `created_at = 2026-12-15T14:21:09Z`。截至 2026-12-22 22:30（北京时间），0.38.1 发布约 **7 天**，0.38.0 约 **21 天**。**【已核实】**
- MSRV 轨迹：0.31 = 1.81 → 0.32 = 1.85 → 0.33 = 1.88 → 0.34/0.35 = 1.92 → 0.36+ = **1.95**。对应 CHANGELOG：#6848/#7279（1.85）、#7579（1.88）、#7793（1.92）、#8348（1.95）。**【已核实】**
- Imee 本地工具链：`rustc 1.99.1 (58cf8f9c3 2026-10-13)`、`cargo 1.99.1`；workspace `edition = "2024"`，根 `Cargo.toml` 无 `rust-version` 字段，仓库根未见 `rust-toolchain.toml`。**结论：MSRV 1.95 对当前开发机不构成阻塞**；对从源码构建的用户/CI，若其 Rust < 1.95 会被挡在 0.36+ 之外（CI 配置未核实）。**【已核实 + 推断】**
- `glow` 与 `egui_glow` 维护状态：`glow` crate 在 2026 年仍有 0.17.0（2026-03-07）、0.18.0（2026-07-09）；`egui_glow` 每个版本随仓库同步发布到 0.38.1（2026-12-15），0.37.0 还有兼容性改进（#8655）。**glow 路径仍在维护、并未被移除，只是不再是 eframe 默认渲染器**（0.34 起默认 wgpu，#7615）。Imee 显式启用 `glow` 时 `Renderer::default()` 仍为 `Glow`（只有 `glow` 一个后端被编译，见 eframe 0.38.1 `src/epi.rs:678+`）。**【已核实】**
- wgpu 在 0.32→0.38 期间大版本连续升级：wgpu 25（0.32）→ 26/27（0.33）→ 28/29（0.34）→ 30（0.36）；`wgpu 31.0.x` 于 2026-12-04/05 发布，但 0.38.1 的 egui-wgpu 仍按自身节奏跟进（是否已用 31 未核实）。**【已核实：egui-wgpu/eframe CHANGELOG】**

---

## 2. Imee 当前事实基线（已核实，2026-12-22）

- 两个 crate 的依赖一致：`eframe = { version = "0.31", default-features = false, features = ["glow", "default_fonts"] }`；`imee-gui` 另有 `rfd = "0.15"`，`imee-ai-host` 另有 `ureq 2.12`、`base64 0.22`、`image 0.25`、`windows`、`serde`。
- `Cargo.lock`：`eframe / egui / egui-winit / egui_glow / epaint = 0.31.1`，`glow 0.16.0`，`glutin 0.32.3`，`winit 0.30.13`，`rfd 0.15.4`，`ab_glyph 0.2.33`，`image 0.25.10`，`ureq 2.12.1`；另有 `ab_glyph_rasterizer`、`ttf-parser`、`epaint_default_fonts`、`ecolor`、`emath`、`arboard`、`smithay-clipboard`、`webbrowser`、`pollster`（425 个包，含整个 workspace）。
- `cargo tree --offline -p imee-gui -e features -i eframe` → 仅 `default_fonts`、`glow`；`-i egui-winit` → `egui-winit` 的 `clipboard`（`arboard`、`smithay-clipboard`、`bytemuck`）与 `links`（`webbrowser`）**被 eframe 0.31.1 无条件启用**；依赖树中**没有 `accesskit`**（0.31.1 中 eframe `accesskit` 为可选 feature，Imee 未开）。`egui` 解析到的 feature 为 `bytemuck`、`default_fonts`、`log`。
  - 源码佐证：`eframe-0.31.1/Cargo.toml` 与 `eframe-0.34.0/Cargo.toml` 的 `[target.'cfg(not(target_arch = "wasm32"))'.dependencies.egui-winit]` 都写死 `features = ["clipboard", "links"]`；`eframe-0.36.0` 改为只写 `features = ["clipboard"]`，并新增 eframe feature `links = ["egui-winit/links"]`（列入 `default`）；`eframe-0.37.0`/`0.38.1` 同一依赖仅为 `default-features = false`，`clipboard = ["egui-winit/clipboard"]` 与 `links = ["egui-winit/links"]` 都在 eframe 的 `default` 中。0.38.1 的 egui-winit features：`default = ["clipboard","links","wayland","winit/default","x11"]`，`clipboard = ["arboard","bytemuck","smithay-clipboard"]`，`links = ["webbrowser"]`。**【已核实】**
- 代码规模：`crates/imee-gui/src/main.rs` **3977 行**（单文件，7 个页面 + 主题/字体/入口，全部在 `impl App` / `impl eframe::App for App` 内）；`crates/imee-ai-host/src/main.rs` 1533 行，另有 `clipboard.rs`(229)、`context.rs`(420)、`diagnostics.rs`(40)、`hotkeys.rs`(198)、`image_input.rs`(444)、`provider.rs`(421)——这些辅助模块**不直接使用 egui**（扫描确认仅 `main.rs` 使用；`hotkeys.rs` 的 `store` 是 `AtomicBool::store` 误命中）。
- 实际用到的 egui 特性（源码扫描）：`TextEdit::singleline` ×10（GUI）、`TextEdit::multiline` ×3 + `TextEditState`/`CCursorRange`（AI host）；`ComboBox::from_id_salt` ×6（GUI）；`SidePanel::left` ×1、`CentralPanel::default` ×2；`ScrollArea::vertical` ×2；`Slider` 约 9 处（含 `custom_formatter`、`integer`、`logarithmic`、`step_by`）；`Checkbox::without_text`；大量 `Frame::NONE`/`Frame::new()` + `.fill/.stroke/.inner_margin/.corner_radius`；`ui.painter().circle_filled/text`；`allocate_exact_size` + `Response::interact(Sense::click())` 自绘可点卡片；`FontDefinitions/FontData::from_owned`；`ctx.load_texture` + `ColorImage::from_rgba_unmultiplied` + `TextureHandle` + `Image::new((TextureId, Vec2))`；`ViewportBuilder` + `NativeOptions` + `run_native`；AI host 用 `ctx.send_viewport_cmd(OuterPosition/InnerSize/Focus)`、`ctx.copy_text`、`ctx.input(|i| i.key_pressed(..))`、`ctx.request_repaint_after`、`TextEdit::load_state`/`state.store`、`Id::new`。**没有**使用 `menu_button`/`MenuButton`/`Context::menu`、`Window`、`Area`、`Modal`、`DragValue`、`ImageButton`、`SelectableLabel`（结构体）、`RawInput`、`PlatformOutput`、`TextureHandle::set`、`Painter::rect_stroke`、`ui.disable()`、`screenshot`、`open_url`（用的是 `ui.hyperlink_to`）、多视口 API、`wgpu`、`egui_extras`、`egui_kittest`。**【已核实】**

---

## 3. 逐版本变更（0.32.0 → 0.38.1）及对 Imee 的意义

> 条目后的 `#NNNN` 为官方 PR 号，链接形如 `https://github.com/emilk/egui/pull/NNNN`（见 §9）。"★" 表示对 Imee 有直接影响。

### 0.32.0（2025-07-10）"Atoms, popups, and better SVG support"
- **新增/变化**：`Atom`/`AtomLayout`/`IntoAtoms` 新布局原语（#5830）；`Button`、`Checkbox`、`RadioButton` 改用 atoms（#5830 等）；`Button::new`/`Checkbox::new`/`ui.button` 等改为接受 `impl IntoAtoms`；Popup/Tooltip/Menu 完全重写（#5713、#5716）；SVG 改进；文本更清晰（#5838、#7290、#7311）；`TextEdit` 方向键按 Unicode grapheme 移动（#5812）；`TextEdit` 的 `layouter` 改为 `TextBuffer`（#5712）；字体图集改为彩色图（#7298，为后续彩色 emoji 铺路）。
- **Breaking / 隐式行为变化**：菜单默认点击即关（`PopupCloseBehavior`，Imee 未用 `menu_button`，无影响）；旧 `Memory::popup` API 弃用，`Memory::is_popup_open` 需配 `keep_popup_open`（Imee 未用）；移除 `SelectableLabel` **结构体**（#7277；`ui.selectable_label` 方法在 0.38.1 仍存在，已核实）；移除一年前 deprecated 项（#7099）；MSRV 1.85、Rust edition 2024（#7279/#7280）。
- **对 Imee**：`Checkbox::without_text(&mut bool)`、`ui.selectable_label(bool, String/&str)`、`Button::new(RichText/&str)` 都有对应的 `IntoAtoms` 转换（0.38.1 源码 `atoms.rs:247` 泛型 impl + `WidgetText` 的 `From<&str>/<String>/<RichText>`），**不构成破坏**。ComboBox 的弹层随 Popup 重写，**需手测下拉行为/位置**。文本锐化属于正向视觉变化。**【已核实：源码 + CHANGELOG；视觉影响为推断】**

### 0.32.1 / 0.32.2 / 0.32.3
- 修复：字形覆盖率 clamp（#7415）、`WidgetText::Text` 忽略 fallback font（#7361）、单行 `TextEdit` 粘贴时去掉换行（#7441，**对 Imee 单行路径/URL/令牌输入是正向行为**）、ScrollArea debug panic、`TextEdit` RTL（#5547）；`ComboBox::popup_style`（#7360）；`Ui::place`（#7359）。无 breaking。**【已核实】**

### 0.33.0（2025-10-09）"`egui::Plugin`, better kerning, kitdiff viewer"
- **新增**：`egui::Plugin` trait（#7385）；`Ui::take_available_space`；`UiBuilder::global_scope/id`；`SurrenderFocusOn`；`Memory::move_focus`。
- **变化**：字距/kerning 改进（#7431，为 parley/harfrust 铺路）；**默认正文字号 12.5 → 13.0**（#7521）；`ImageButton` 弃用、移除 `WidgetType::ImageButton`（#7483）；AccessKit 0.21（#7550），AccessKit 节点按 `Ui` 分组（#7386）；**`screen_rect` 弃用**，改用 `viewport_rect`/`content_rect`（Imee 未用）；`egui::Mutex` 增加超时死锁检测（Imee 未用）；移除 `deadlock_detection` feature、`log` feature、`PlatformOutput` 旧字段（#7497/#7523/#7583）。MSRV 1.88。
- **对 Imee**：未用 `screen_rect`/`ImageButton`/`PlatformOutput`；没有破坏。默认字号变化只影响未显式 `.size()` 的少量按钮文字（如 AI host 的 `ui.button("关闭 Esc")`、`ui.button("复制结果")`、`ui.small_button("移除")`、`ui.button("重新生成")` 等），会使这些按钮略大；Imee 绝大多数文案已显式指定 `.size()`，影响有限。**【已核实 + 推断】**

### 0.33.1–0.33.3（2025-11-13 / 12-11）
- `ComboBox` 无障碍与可测试性改进（#7658）；`Response::total_drag_delta`；文本选择颜色变化（#7691）；`.` 作为分词符（#7741）；滑块/滚动条/控件抖动修复（#7680、#7689、#7710、#7713）。无 breaking。**【已核实】**

### 0.34.0（2026-03-26）"Sharper text, fade out edges of ScrollAreas, Ui as main entrypoint" ★★
- **字体/文本（正向且重要）**：渲染后端 **`ab_glyph` → `skrifa` + `vello_cpu`**，启用 font hinting，并带来可变字体 API（#7694、#7859）；应用首选字重（#7790）；修复截断省略过激（#7867）、选中换行符颜色（#7951）、subpixel binning 导致的 galley 宽度偏差（#7972）。官方说明变量字体"实时改轴"在此版有已知 bug，修复 PR #8029 未赶上发布（Imee 不使用可变字体轴，**无影响**）。
- **Ui 优先的新架构（Breaking 源头）**：新增 `Context::run_ui`（#7736）；`Ui` 实现 `Deref<Target = Context>`（#7770）；**`App::update` 被 `fn logic` + `fn ui(&mut self, ui: &mut egui::Ui, frame)` 取代**（#7775，`update` 保留为 deprecated 默认方法）；`Context::style` 更名 `global_style`（#7772）；`Context` 一批方法改名（#7773）；视口回调拿 `&mut Ui`（#7779）。
- **Panel 统一**：`Panel` 取代 `SidePanel`/`TopBottomPanel`（#5659）；**0.34 源码里 `SidePanel`/`TopBottomPanel` 仍是 `pub type ... = super::Panel` 的 deprecated 别名，`.exact_width(228.0)` 仍在，`Panel::show(ctx, ..)` 与 `CentralPanel::show(ctx, ..)` 仍可用但标 deprecated**（egui 0.34.0 `src/containers/panel.rs:506-525, 1047-1054, 1098-1105`，已核实）；在 `Context` 上直接用 `Panel` 被弃用（#7781），`CentralPanel::show` 被弃用（#7783），`Context::used_size/available_rect` 被弃用（#7788）。
- **AccessKit**：移除 `accesskit` feature，egui **始终依赖 accesskit**（#7701）；AccessKit 0.24（#7850）；滚动条/拖拽分隔线对 AccessKit 可见（#7804）。
- **其他**：`ScrollArea` 边缘渐隐（#8018）；`Ctrl-Q` 退出（#7985）；双击/三击距离阈值（#7817）；`TextEdit` 与 `LayoutJob` 对齐组合修复（#7831）；拖放文件重绘修复（#7953）；`Response` 体积缩小（#8011）；移除 `CacheTrait::as_any_mut`（#7833）。MSRV 1.92。
- **eframe**：**wgpu 成为默认渲染器**（#7615）；wgpu 29（#7990）；**"Much improved IME"**（#7967，egui-winit）；剪贴板 smithay→arboard 回退（#7976）；仅当窗口可见才运行 `App::ui`（#7950）；窗口外鼠标移动不再重绘（#7866）；不可见窗口行为改进；MSRV 1.92。
- **对 Imee**：**第一处硬编译失败点**——只实现 `update` 会因缺少必需方法 `ui` 而编译失败（`App::ui` 在 0.34 无默认实现，`update` 仅是 deprecated 默认方法；源码 `eframe-0.34.0/src/epi.rs:138-176` 已核实）。`ctx.style/set_style` 在 0.34 仍可用（仅 warning）。Panel 代码在 0.34 仍可编译（warning）。字体渲染换核会改变字形清晰度/基线/度量，需截图对比；性能影响需实测。**【已核实：签名；视觉/性能为推断】**

### 0.34.1 / 0.34.2 / 0.34.3
- 0.34.1："Nothing new"；0.34.2：修复居中/右对齐 `TextEdit` 选区与颜色（#8075、#8076、#8082）、大文档选区性能（#7917）；0.34.3：修复 `ScrollArea::scroll_to_*` 与 `stick_to_bottom`（#8033），`Default app_id = app_name`（#8172），eframe 暴露 `winit` window（#8205），wgpu 修复 surface 生命周期随机挂起（#8171）。Imee 可在回归稳定后把 0.34.3 作为过渡落点。**【已核实】**

### 0.35.0（2026-06-25）"Inspection, egui_mcp, classes and improved IME" ★★★
- **IME（对中文用户核心）**：IME 组合文本有正确的下划线/光标视觉（#8083）；改进 IME 处理，`Memory::owns_ime_events` 公开（#7983）；eframe/egui-winit 把 IME 中断处理下放给集成层（#8078）；修复退格残留问题（macOS，不涉及 Windows）。
- **文本**：**`harfrust` 替换旧 shaping，字距与连字更好**（#8031）；`TextOptions`/`FontTweak` 新增 `subpixel_binning`（#8072）；`FontTweak` 可配置 hinting target（#8262）；`AlphaFromCoverage` → `FontColorTransferFunction`（#8201）；**强类型 `CharIndex`/`ByteIndex`**（#8245）；修复可变字体字形缓存（#8189）。
- **Breaking（删除 deprecated，第二波硬失败）**：egui 与 eframe **移除所有 `#[deprecated]` 项**（#8105）→ 源码核实 0.35.0 中 **`SidePanel`/`TopBottomPanel`/`.exact_width()`/`Panel::show(ctx)`/`CentralPanel::show(ctx)`、`Context::style`/`set_style`、`App::update` 全部不存在**；`CCursorRange::sorted()` 在 0.34.0 源码仍存在（`cursor_range.rs:102`），**0.35.0 源码已无**；`CCursor.index` 变为 `CharIndex`（0.38.1 `epaint/src/text/cursor.rs:10-12`，`index.rs:31`）。移除 `impl Into<f32>` 参数（#8194，如 `Slider::step_by(0.05)` 传的是 f64 字面量、`.custom_formatter` 闭包参数已是 f64，不受影响）。
- **Panel/窗口**：`Panel` 方法重命名（#8192）；`Window` 只能拖标题栏移动（#8183）；面板动画、双击边线复位、拖拽开合；窗口 margin 重做、`clip_rect_margin` 归零（#7725）；动画时长 0.1→0.2s；`CollapsingHeader` 动画平滑。
- **新增**：inspection 协议 + `egui_mcp`（#8234，eframe `inspection` feature，`EGUI_INSPECTION=1` 监听 5719 端口）；`UiBuilder` 的 `Classes`（#7843）；`Context::set_cursor_image`（#8155）；`ViewportBuilder::with_monitor` + `ViewportCommand::SetMonitor`（#8140）；`egui::Key` 增加修饰键（#8127）；AccessKit 向读屏播报 selectable 按钮的 pressed 状态（#8130）；`LayoutJob::format_at_byte`。
- **eframe/winit**：Windows 未装饰窗口始终启用阴影（#8169）；`ViewportBuilder::with_monitor` 等；wgpu 低延迟默认、可运行时配 VSync/frame latency（#8114、#8203）；修复 "drunk text"（#8250）；glow 配置收拢为 `GlowConfiguration` struct（#8108；Imee 未自定义 glow 配置，无影响）。
- **对 Imee**：**第二处大面积硬失败点**。若从 0.34.3 升到 0.35+，需同时改 Panel、`ctx.style`、`App::update` 残留（若 0.34 已改成 `ui` 则无）、AI host `CCursor`。IME 视觉/处理改进直接利好设置页与 AI 输入框里的中文输入（egui 自身的 IME，不是 Imee 的 TSF 输入法）。**【已核实】**

### 0.36.0（2026-08-05）"Mobile keyboard, drag-to-open panels, window chrome theme sync"
- **Breaking/变化**：MSRV 1.92 → **1.95**（#8348）；`egui-winit` 依赖改为只硬编码 `clipboard`，**`links` 升级为 eframe feature（仍在 `default` 中默认开启；`default-features = false` 的应用需显式启用，否则 `ui.hyperlink_to` 等不再打开浏览器）**；`RawInput` 不再含 `Modifiers`，改为 `egui::Event`（#8336；Imee 未用 `RawInput`，无影响）；移除 `clip_rect_margin`（#8366）；"按下后移出控件算作拖动"（#8365）；`BoxedWidget`（#8378）；`WidgetText::size`；`LayoutJob::clear`；`extra_text_line_spacing`（#8040）；`Window::title_frame`；窗口装饰主题跟随应用主题（#8299）；面板拖拽开合（#8363）。wgpu 30（#8289）；eframe web 移动键盘与文本输入改进（#8045，主要 Web）。
- **修复（对 Windows/桌面有参考价值）**：0.36.2 "等待重绘时不再空转一个 CPU 核心"（#8398，**对 Imee 这类后台常驻面板的 CPU 占用是正向修复**）；"修复 Windows 上 glow 的透明子视口"（#8423）；`TextEdit::event_filter`（#8530，0.36.2）；`TextEdit` 正确遵守 `min_size`（#8420）；`ScrollArea` 水平/垂直滚动修复（#8275）；window with Grid 尺寸修复（#8386）；`Sense::drag` 误判（#8396，0.36.1）。
- **Imee**：除 `App::ui`/Panel 等已在 0.34/0.35 处理过的项外，无新增编译破坏；MSRV 提升到 1.95；0.36.2 的空转修复值得纳入。**【已核实】**

### 0.37.0（2026-10-15）"Colored emojis! 🚀" ★★★
- **字体/系统回退（本区间最大亮点）**：
  - `Context::add_glyph_rasterizer(GlyphRasterizer)`（#8490、#8545；eframe 在 Web 上使用）；
  - `Context::add_font_provider(Arc<dyn FontProvider>)`（#8512）；原生 eframe 通过新 crate **`egui_system_font_provider`**（用 `fontique` 枚举系统字体）接入，新增 eframe feature **`system_fonts`（默认开）**；**使用 `default-features = false` 的应用必须显式启用**。效果：可渲染系统字体支持的任何字形，包括**彩色 emoji** 和非拉丁文字。
  - `default_fonts` **不再是 egui 的默认 feature**（#8583）；eframe 的 `default` 仍包含它，Imee 也显式列出，保持即可。
  - epaint 修复 **"Windows 上系统字体缺失中文字符"（#8688）**；`FaceStore`、`GlyphAtlas`、`Family` 重构（#8500–#8503）；无字体族绘制 tofu、新增 `MissingGlyphPolicy`（egui_kittest 默认 panic）（#8601）；`set_fonts`/`add_font` 在尚未排版时立即生效（#8602、#8609）。
- **IME/剪贴板**：
  - egui-winit **把 IME 候选窗定位到文本光标处**（#8681，Windows 输入法体验直接受益）；
  - 只有不带额外修饰键的 Cmd/Ctrl+X/C/V 才视为剪切/复制/粘贴（#8668）；
  - 新增选项可关闭默认剪贴板快捷键（#5615）；
  - **剪贴板功能改为可选 feature**（#8392）；`Clipboard::new` 改为 unsafe（#7826，仅内部/自定义集成相关）；
  - 无修饰键的 `Event::Paste` 处理照旧；Imee AI host 的 `Ctrl+V` 文本粘贴 / 图片附件分支需在 0.37+ 重测。
- **AccessKit（大版本推进）**：
  - 弹窗、菜单、模态、面板的 AccessKit 树改进（#8581）；面板缩放手柄可访问（#8578）；
  - **`WidgetType` 替换为 `accesskit::Role`（egui 重导出为 `egui::Role`）**（#8555）；新增 `Response::accessible_name`、`Ui::label_inputs_by`/`name_inputs`、`Area::role`（#8604、#8608、#8612）；
  - 不可见控件从无障碍树隐藏（#8621）；菜单方向键导航（#8548）；**`TextEdit` 支持 AccessKit `SetValue` 与 `ReplaceSelectedText`**（#8701）；
  - accesskit / accesskit_consumer / accesskit_winit 升级（#8496）；kittest 对缺少 accessible name 的输入控件直接失败（#8589、#8611，只读文本例外）。
- **其他 Breaking/弃用**：
  - `ViewportCommand::Screenshot` 改为回调（#8489；Imee 未用）；
  - **`Id::new`、`AsId`、`From<&str> for Id` 全部 deprecated**（#8534、#8586）；新增 `Id::unique`、`IdSaltSet`、`IdSaltMap`（#8534、#8590）；**`AsId` trait 被移除**（#8584）；`Panel` 构造器改收 `impl AsIdSalt`（#8592；`&str`/`String` 均满足 blanket impl，源码 `id_salt.rs:7-9`）；`Ui::id` 更名 `Ui::scope_id`（#8542）；
  - `CollapsingHeader` 改收 atoms（#8780）；**`ComboBox` 改为基于 atoms 构建并接受 `impl IntoAtoms`**（#8618）；`global_theme_preference_switch` 弃用；
  - 移除 `Font` borrow-bag（#8504）；`DroppedFile::web_file` 改为 opt-in（#8669）；`Error`/`Warn` 等若干细节。
- **渲染/Windows**：
  - **eframe/egui_glow 回退到 compatibility-profile OpenGL 上下文**（#8655，利于老驱动/远程桌面/VM——对 Imee 当前 glow 后端是正向兼容改进）；
  - Windows 单视口每帧不再切换两次 GL 上下文（#8461，性能）；
  - 修复 Windows 主题切换后标题栏不刷新（#8402）、`transparent` 视口的 Windows 保留（#8616）、仅根视口保存窗口设置（#8661）；
  - wgpu：`Frame::set_wgpu_surface_config` 生效（#8442）；"drunk text" 修复（#8250 在 0.35）。
- **文本/排版/交互**：`TextEdit` 自定义 margin 导致布局漂移修复、无裁剪 `TextEdit` 随文本增长（#8628）；**CJK 行首禁则：不让全角收尾标点出现在行首**（#8658，对中文说明文字的换行观感是正向）；双击/三击判定修复（#7915）；窗口重启后保留位置（#8637）；重绘截止前的突发重绘修复（#8595）；跨视口 GalleyCache 驱逐避免（#8528）；样式微调：按钮更宽松、圆角更大（#8617、#8445）；滚动惯性回弹（#8662、#8663）。
- **对 Imee**：`Id::new` 产生 deprecation warning（AI host 两处，不阻断）；`ComboBox::selected_text(String)`/`selectable_label(String)` 经 `IntoAtoms` 仍兼容（已核实 `WidgetText` From 与 blanket impl）；真正需要动作的是 **`system_fonts`/`clipboard`/`links`/`accesskit` 的 feature 显式化**（`links` 自 0.36.0 起、`clipboard` 自 0.37.0 起不再被 eframe 硬编码）。系统字体回退开启后，Imee 手动加载的微软雅黑仍在链中（追加在默认字体之后），但 epaint 会在自备字体都找不到字形时再去查系统字体——**#8688/#8849/#8804 这些 CJK 修复只在这一路径生效**。`#8763`（0.37 引入的 `TextEdit` 选区回归，见 §5.3）需在 0.38.1 上实测。**【已核实】**

### 0.38.0（2026-12-01）"`egui::EmbeddedView`" ★★
- **新增**：`egui::EmbeddedView` 嵌入原生视图（#8854，配套仓 `egui_webview`，Windows 系统 WebView 后端尚未完成）；`focused_via`（#8878）；`Ui::resize_line_stroke`；`LayoutSection::wrap_indent`；`CodeVisuals::stroke`/`TextFormat::background_stroke`；`ViewportInfo::monitor_refresh_rate`（#8950）；`TableStyle`/`GridStyle`。
- **变化**：**`ColorImage` 内部字段改为私有**（#8714；构造函数 `new/from_rgba_unmultiplied/from_rgba_premultiplied/from_rgb/from_rgb` 仍在，`epaint-0.38.1/src/image.rs:72-200` 已核实）；更多小型 plain-data 类型派生 `Copy`；导出此前"可达但不可命名"的类型；`CollapsingHeader` 改收 atoms；`Grid` 有自己的 `TableStyle`、默认斑马纹、单元格 padding（Imee 未用 `Grid`/`Table`）；**`TextEdit` 文本对齐到像素网格（#9000）**；resize 线/滚动条高亮延迟淡入；child UI 可选择退出继承 sizing mode；移除未使用的 `Style::compact_menu_style`。
- **修复（与中文/IME/文本强相关）**：
  - epaint：**修复系统字体中缺失的全角形式与 CJK 标点（#8849）**；**修复 CJK 字形位置偏高并被裁切（#8804）**；不在此处断行 U+202F/U+2007（#8845）；修复 `vello_cpu` `multithreading` 渲染/光栅化性能（#8641、#8935）；`TextFormat::line_height` 与文本背景/下划线（#8941）；
  - egui：**重新请求已有焦点时不再打断 IME 组合（#8885）**（对应 issue #8813，已关闭）；**单行 `TextEdit` 文本默认垂直居中（#8993）**；`DragValue` 的 Escape/重复上报修复；右键菜单二次点击关闭修复；`CompletionPopup` Escape 后不重现；`Window` 标题栏拖动应用 `current_pos`；`Context::fonts` 在首帧前 panic 修复；atoms 文本对齐修复；**"Fix missing Chinese characters from system fonts on Windows"（#8688 在 0.37）之后，0.38 再补全角/CJK 标点与裁切**。
- **性能**：字形光栅器提速（#8789）；epaint 0.38.1 另提速混字号文本渲染（#8911）。
- **eframe/Windows**：**修复 Windows 触控板惯性滚动卡顿（#8938）**；窗口移动不再重绘（#8947）；修复即时视口 `ViewportCommand::Screenshot` 永不完成（#8743）与即时视口 panic（#8832）；`Frame::set_wgpu_surface_config` 生效；复制图片到剪贴板的预乘 alpha 修复（#8715）；Wayland 文本编辑焦点连续重绘修复（#8906）。
- **egui-wgpu**：透明子视口修复（#8963）；`present` 与 embedded view 同步（macOS）；新增 `web` feature。
- **对 Imee**：`ColorImage` 仅字段私有，AI host 只调用 `from_rgba_unmultiplied([w,h], &rgba)`（`ai-host/main.rs:527-529`）与 `texture.id()`，**不破坏**；`TextEdit` 像素对齐 + 单行垂直居中会让单行输入框内文字位置有 1px 级变化，`gui/main.rs` 的 10 个 `TextEdit::singleline`（999、1415、2441、2934、2943、2957、2967、2976、3205、3405）需目检；AI host 多行框也可能有 1px 级字位变化。中文/IME 修复显著，**这是必须到 0.38 的主要理由之一**。**【已核实：CHANGELOG + 源码；视觉影响为推断】**

### 0.38.1（2026-12-15；CHANGELOG 标题写 2026-12-14）
- `egui`：仅澄清 `Response::interact_pointer_pos` 文档（#9032）。`eframe`：**Nothing new**。`egui_glow`：**Nothing new**。`egui-winit`：仅文档修正（#9035）。
- `epaint`：混用字号时文本渲染提速（#8911）；为单色 EBDT/CBDT 位图按文字颜色着色（#9033，涉及彩色/位图字体路径）。
- `egui-wgpu`：修复 CPU 未缓存时 wgpu 截图慢（#9034）、隐藏窗口截图不到（#9285）；新增 `WgpuConfiguration::present_above_child_windows` 以在 Windows 上绘制到子窗口之上（#9055）。
- `egui_kittest` / `egui_extras`：Nothing new / 仅表格改动。
- **对 Imee**：若继续用 glow，0.38.1 相对 0.38.0 只多两条 epaint 修复（正向）；wgpu 条目与 Imee 无关。**0.38.1 是低增量风险的补丁版**，发布仅 7 天只是"观察窗口短"，并不代表改动大。**【已核实】**

---

## 4. Imee 代码逐项对照（0.38.1 源码级核对）

> 位置均为当前 HEAD 文件行号：`G = crates/imee-gui/src/main.rs`，`A = crates/imee-ai-host/src/main.rs`。  
> "最早破坏版本"指从该版本起当前写法无法编译/行为静默变化；"源码核对"基于 crates.io 解包的对应版本源码。

### 4.1 会编译失败 / 必须改

| # | 当前用法（位置） | 0.38.1 现实（已核实） | 最早破坏 | 迁移改法 | 规模 |
|---|---|---|---|---|---|
| 1 | `impl eframe::App for App { fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {..} }`（G:3772-3808）；`impl eframe::App for AiApp { fn update(..) }`（A:908-1048） | `eframe::App` 0.38.1 只有 `fn logic(ctx, frame)`（默认空）与必需方法 `fn ui(&mut self, ui: &mut egui::Ui, frame: &mut Frame)`；`update` 不存在（`eframe-0.38.1/src/epi.rs:164-197`）。0.34.0 起 `ui` 为必需、`update` 仅为 `#[deprecated]` 默认方法（`eframe-0.34.0/src/epi.rs:138-176`）；0.35 删除 `update`（#8105） | **0.34.0** | GUI：`fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame)`；开头 `let ctx = ui.ctx().clone();`（后续 `sync_preview_font(&ctx)`、`poll_task(&ctx)` 不变）；`self.sidebar(ui)`；`CentralPanel...show(ui, ..)`。AI：同样把 `fn update(&mut self, ctx: &egui::Context, ..)` 改为 `fn ui(&mut self, ui: &mut egui::Ui, ..)` + `let ctx = ui.ctx().clone();`，`CentralPanel...show(ui, ..)`；其余大量 `ctx.*` 调用可原样保留 | ~20–35 行（G），~5–10 行（A） |
| 2 | `egui::SidePanel::left("imee_sidebar").exact_width(228.0).frame(..).show(ctx, |ui| {..})`（G:1244-1251，方法 `fn sidebar(&mut self, ctx: &egui::Context)` G:1243，调用 G:3788） | 0.38.1 仅有 `Panel` 与 `CentralPanel`；`Panel::left(id_salt: impl AsIdSalt)`，尺寸方法为 `exact_size(f32)`/`min_size`/`max_size`/`size_range`/`default_size`，**无 `exact_width`**；`Panel::show(self, ui: &mut Ui, ..)`（`panel.rs:252, 325-425`）。0.34 时 `SidePanel = Panel` 别名 + `exact_width` + `show(ctx)` 仍在（仅 deprecated）；0.35 全部移除 | **0.35.0**（0.34 仅 warning） | `fn sidebar(&mut self, ui: &mut egui::Ui)`；`egui::Panel::left("imee_sidebar").exact_size(228.0).frame(...).show(ui, |ui| {..})`；调用处 `self.sidebar(ui)` | ~5–8 行 |
| 3 | `egui::CentralPanel::default().frame(..).show(ctx, |ui| {..})`（G:3789-3791；A:980-982） | 0.38.1 `CentralPanel::show(self, ui: &mut Ui, ..)`（`panel.rs:1370`），不再接受 `&Context`；`show_inside` 为 deprecated 别名。0.34 时 `show(ctx)` 仍可用（deprecated） | **0.35.0**（0.34 仅 warning） | `.show(ui, |ui| {..})`；AI host 内部 `self.result_view(ui, ctx, running)` / `command_view(ui, ctx)` 仍可把克隆的 `ctx` 传下去 | 2 行 |
| 4 | `(*ctx.style()).clone()`、`ctx.set_style(style)`（G:3867、3877；A:894、906） | 0.38.1 `Context` 只有 `global_style()` 与 `set_global_style(impl Into<Arc<Style>>)`（`egui-0.38.1/src/context.rs:2618, 2643`）；`style()`/`set_style()` 不存在。0.34 时两者仍存在但 deprecated（`context.rs:2095, 2153`）；0.35 删除 | **0.35.0**（0.34 仅 warning） | `let mut style = (*ctx.global_style()).clone(); ... ctx.set_global_style(style);`（或 `ctx.all_styles_mut(|style| {..})`，注意它对所有主题生效） | 4 行 |
| 5 | `let [a, b] = range.sorted();` + `a.index.min(b.index).min(chars)` / `nth(char_index)`（A:48-78，`edit_text_in_place`） | 0.38.1：`CCursorRange` 只有 `sorted_cursors()`，**`sorted()` 已删除**（0.34.0 源码仍有，0.35.0 无；`egui-0.38.1/src/text_selection/cursor_range.rs:98`）；`CCursor.index: CharIndex(pub usize)`，不再是 `usize`（`epaint-0.38.1/src/text/cursor.rs:10-12`、`index.rs:31`），`.min(chars)` 与 `nth(usize)` 类型不匹配 | **0.35.0**（随 #8245） | `let [a, b] = range.sorted_cursors(); let (Some(a), Some(b)) = (usize::try_from(a.index).ok(), usize::try_from(b.index).ok()) ...`，或直接 `let start = a.index.0.min(b.index.0).min(chars); let end = ...`；函数签名 `CCursorRange`、返回 `usize` 不变 | ~8–12 行（含类型适配） |

### 4.2 仅告警 / 静默行为变化（必须处理 feature，否则不报错但功能退化）

| # | 当前用法（位置） | 0.38.1 现实 | 等级 | 处理 |
|---|---|---|---|---|
| 6 | `eframe = { version = "0.31", default-features = false, features = ["glow", "default_fonts"] }`（两个 `Cargo.toml`） | 0.38.1 `eframe` 的 `egui-winit` 依赖为 `default-features = false`，`clipboard`、`links` 均为 eframe feature（默认开）。**只保留 `glow`+`default_fonts` 将失去 OS 剪贴板与链接打开**：`links` 自 **0.36.0** 起失去（0.36 只再硬编码 clipboard），`clipboard` 自 **0.37.0** 起失去。当前 0.31.1 下 `cargo tree` 证明 clipboard/links 是开启的 | **高（静默）**：links 0.36.0 起；clipboard 0.37.0 起 | 两个 `Cargo.toml` 改为 `features = ["glow", "default_fonts", "clipboard", "links"]`；`version = "0.38"`。`rfd` 保持 `0.15` 不动 |
| 7 | 文本编辑器的复制/粘贴/剪切；AI host `ctx.copy_text(...)`（A:1256、1277、1295、1313、1325，"复制结果"按钮） | `Context::copy_text` 在 0.38.1 仍存在（`context.rs:2014`），但把文本写入 OS 剪贴板依赖 egui-winit 的 `clipboard` feature。缺失时按钮点击无效果、TextEdit 的 Ctrl+C/V 失效；AI host 的 Ctrl+V 图片附件逻辑（A:950-976）依赖 egui-winit 消费 Ctrl+V 并合成 `Event::Paste`/检查物理键 | **高（静默）**，0.37.0 起（#8392） | 同 #6；升级后必须手测：单行/多行框 Ctrl+C/V/X/A、`ctx.copy_text` 后读取 Windows 剪贴板、AI 面板"有文字粘贴文字 / 仅图片附加 / Ctrl+Shift+V 强制图片"三条路径 |
| 8 | `ui.hyperlink_to(RichText, "https://github.com/settings/personal-access-tokens")`（G:1099-1102） | 打开系统浏览器依赖 egui-winit `links`（`webbrowser`）；缺失时超链接不工作 | 中（静默），**0.36.0 起**（links 变为 eframe 可选 feature） | 同 #6；手测该链接 |
| 9 | `egui::Id::new("imee-ai-context-input")` / `"imee-ai-instruction-input"`（A:141-142） | 0.37 起 `Id::new` 标记 `#[deprecated]`（`egui-0.38.1/src/id.rs:101-102`），仍可用；`AsId` trait 已移除（Imee 未用） | 低（仅 warning） | 可选改为 `egui::Id::unique("imee-ai-context-input")`（需实测稳定）；或保留 `Id::new` 接受 warning。`TextEdit::load_state(ctx, id)` 的 `id` 必须与 `.id(...)` 一致，改动时两处同步（A:141-142、316、1146、1149） |
| 10 | AccessKit 当前未启用（依赖树无 accesskit） | egui 0.34+ 始终编译 accesskit，但 OS 适配需 eframe `accesskit` feature；0.37 起 UIA 相关修复密集 | 机会项 | 若要无障碍：加 `"accesskit"` 并做 NVDA/讲述人测试；已知限制见 §5.2 |
| 11 | 自定义字体：`FontDefinitions::default()` + `font_data.insert(.., Arc::new(FontData::from_owned(bytes)))` + `families.entry(Proportional/Monospace).or_default().push(..)`（G:3811-3835、3844-3863；A:871-893） | 0.38.1 `FontDefinitions { font_data: BTreeMap<String, Arc<FontData>>, families: BTreeMap<FontFamily, Vec<String>> }` 不变；`FontData::from_owned(Vec<u8>)` 仍在（`epaint-0.38.1/src/text/font_definitions.rs`、`font_data.rs:27-43`）；`FontFamily::Name(Arc<str>)`、`ctx.set_fonts` 不变。注意 0.37 起系统字体回退默认只在 `system_fonts` feature 下可用 | 不破坏；机会项 | 保留 `default_fonts`；可选 `"system_fonts"` 以获得 emoji/全角标点/缺字回退（依赖 `egui_system_font_provider`+`fontique`）。手测 `msyh.ttc`/`msyhbd.ttc` 经 skrifa 解析、中文正文、粗体、自定义预览字体族 `imee-preview-user`、AI 面板深色主题文字 |

### 4.3 源码核对兼容（无需改动；列证据以免误改）

| API（位置） | 0.38.1 核对结果 |
|---|---|
| `Frame::NONE`（G 28 处，如 972、1247、1388、3790）；`Frame::new()`、`.corner_radius(10.0)`/`(8.0)`（A:1062、1094-1097、1186-1189） | 兼容。`Frame::NONE`/`Frame::new()` 仍是构造器；`.fill(Color32)`、`.stroke(impl Into<Stroke>)`、`.inner_margin(impl Into<Margin>)`、`.corner_radius(impl Into<CornerRadius>)` 不变（`egui-0.38.1/src/containers/frame.rs:160-166, 247-295`）；`From<f32> for CornerRadius` 仍在（`epaint-0.38.1/src/corner_radius.rs:41`）。**不需要把 `.corner_radius(10.0)` 改成 `.corner_radius(10)`**；`Frame::none()`/`.rounding()` 早已弃用且 Imee 未用 |
| `Margin::same(12)`、`Margin::symmetric(20, 26)`（G 30 处；A 多处） | 兼容。`Margin` 仍为四个 `i8` 字段，`same(i8)`、`symmetric(i8, i8)` 签名不变（`epaint-0.38.1/src/margin.rs:13-49`） |
| `TextEdit::singleline/multiline` + `.font(FontId)` / `.desired_width(f32)` / `.desired_rows(usize)` / `.hint_text(&str)` / `.margin(Margin)` / `.id(Id)` / `.text_color(Color32)` / `.background_color(Color32)` / `.interactive(false)`（G:999-1015、1415-1425、2441-2447、2934-2980、3205-3210、3405-3410；A:1146、1149、1222-1228） | 兼容。全部方法在 `egui-0.38.1/src/widgets/text_edit/builder.rs` 仍存在（`id` 183、`hint_text` 224、`background_color` 250、`font` 264、`text_color` 270、`interactive` 318、`margin` 332、`desired_width` 340、`desired_rows` 349）；`hint_text` 改收 `impl IntoAtoms<'static>`，`&str`/`String`/`RichText` 均可（`WidgetText` From 实现）；`.id(Id)` 仍存在（未被 `id_salt` 取代，仅 `id_source` 改名/弃用） |
| `egui::TextEdit::load_state(ctx, id)`、`state.cursor.char_range()`、`state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(caret))))`、`state.store(ctx, id)`（A:316-335） | 兼容。`TextEdit::load_state`（builder.rs:116）、`TextEditState::load/store`（`state.rs:66-70`）、`TextCursorState::char_range/set_char_range`（`text_cursor_state.rs:80, 95`）仍在；`CCursorRange::one/two`、`CCursor::new(impl Into<CharIndex>)`、`CCursorRange::two(min: impl Into<CCursor>, max: impl Into<CCursor>)` 兼容 `usize` 字面量与 `CCursor` 实参（`cursor_range.rs:29-44`；`cursor.rs:29-33`）。**测试 A:1482-1522 只调用构造器，可继续编译** |
| `ColorImage::from_rgba_unmultiplied([w,h], &rgba)`、`ctx.load_texture(name, image, TextureOptions::LINEAR)`、`texture.id()`、`egui::Image::new((id, size))`（A:527-534、81、1107） | 兼容。`ColorImage::from_rgba_unmultiplied(resolution: [usize; 2], rgba: &[u8])` 仍在（`epaint-0.38.1/src/image.rs:120`）；`Context::load_texture` 仍在（`context.rs:2833`）；`TextureOptions::LINEAR` 仍在；`Image::new(impl Into<ImageSource>)` + `From<(TextureId, Vec2)> for SizedTexture` + `From<T: Into<SizedTexture>> for ImageSource`（`load.rs:481`、`image.rs:818`）成立。0.38 的 `ColorImage` 字段私有（#8714）只影响直接访问 `.pixels`/`.size` 的代码——AI host 未用 |
| `ComboBox::from_id_salt(..)`、`.selected_text(..)`、`.width(f32)`、`.show_ui(ui, ..)`、`ui.selectable_label(bool, impl IntoAtoms)`（G:814-847、2413-2435、2905、3156、3294；A 无） | 兼容。`ComboBox::from_id_salt`/`width`/`selected_text(impl IntoAtoms<'a>)`/`show_ui` 均在（`combo_box.rs:100, 119, 148, 236`）；`String`/`&str`/`RichText` 均实现 `Into<WidgetText>` 进而 `Into<Atom>`（`atoms.rs:247`、`widget_text.rs:892-934`）；`Ui::selectable_label` 在（`ui.rs:2178`）。0.37 起 ComboBox 内部改 atoms/更可访问，外观可能有细微变化，需目检 |
| `egui::Checkbox::without_text(&mut checked)` + `ui.add_enabled(!busy, ..)`（G:1900）；`ui.add_enabled_ui` 未用 | 兼容（`widgets/checkbox.rs:42`；`ui.rs:1837`） |
| `Slider::new(&mut f32/i32/u32, range)` + `.text(..)`/`.step_by(f64)`/`.integer()`/`.logarithmic(true)`/`.custom_formatter(|v,_| ..)`（G:2372-2374、2997-3009、3330-3395） | 兼容（`widgets/slider.rs:77, 111, 119, 203, 244, 405`）。0.35 的"移除 `impl Into<f32>` 参数"（#8194）不影响这些调用（`.step_by(0.05)`/`(256.0)` 为 `f64`，`custom_formatter` 闭包参数为 `f64`） |
| `egui::Button::new(..).fill(..).stroke(Stroke::NONE).min_size(Vec2)`、`.small()`（G:852-854、1304-1311、1435-1442、1534-1550；A 多处） | 兼容（`widgets/button.rs:60, 156, 164, 174, 217`） |
| `egui::ScrollArea::vertical().auto_shrink([false; 2])`/`([false, false])`/`([false, true])`、`.max_height(300.0)`、`.show(ui, ..)`（G:3792-3806；A:1028-1030、1217-1220） | 兼容；`auto_shrink` 仍接受 `[bool; 2]`（Vec2b 转换）。0.34 起滚动条边缘有渐隐效果、0.37 起惯性滚动/滚动条高亮变化，属视觉/手感差异 |
| `ui.allocate_exact_size(Vec2, Sense::hover())`、`ui.painter().circle_filled(center, r, color)`、`ui.painter().text(pos, Align2::CENTER_CENTER, "i", FontId, Color32)`（G:1253-1265、1329-1331、2205-2210） | 兼容（`ui.rs:1400, 497`；`painter.rs:356, 469`）。`Painter::text` 仍收 `impl ToString`；自绘内容不进入 AccessKit 树（见 §5.2） |
| `Frame::NONE...interact(Sense::click()).clicked()`（G:2325-2357） | 兼容（`response.rs:913`）。自绘可点卡片（配色选择）没有无障碍语义，如启用 AccessKit 需补 `Response::accessible_name`/`Role` |
| `ui.hyperlink_to(..)`（G:1099）、`ui.horizontal/horizontal_wrapped/vertical/with_layout(Layout::right_to_left(Align::Center))/add_space/set_width/available_width/available_height/cursor()/label/button/small_button/add/add_enabled` 等 | 均在 0.38.1 `ui.rs` 中存在（`hyperlink_to` 2044、`set_width` 855、`available_width` 894、`available_height` 901、`cursor` 1540、`button` 2097、`small_button` 2107 等）。仅 `hyperlink_to` 的实际打开行为依赖 `links` feature（#8） |
| `egui::ViewportBuilder::default().with_inner_size/with_min_inner_size/with_title/with_position/with_decorations/with_resizable/with_always_on_top()/with_taskbar/with_visible`（G:3966-3969；A:1391-1403） | 全部仍在（`egui-0.38.1/src/viewport.rs:361-710`），参数类型不变（`with_always_on_top(self)` 无参）。0.35 起 Windows 未装饰窗口始终带阴影（#8169），AI host 的无边框置顶面板需目检阴影/透明效果 |
| `NativeOptions { viewport, ..Default::default() }`、`eframe::run_native(name, options, Box::new(|cc| Ok(Box::new(App::new(cc)))))`、`cc.egui_ctx`（G:131-132、3965-3976；A:1390-1420） | 兼容。`NativeOptions.viewport` 仍在（`epi.rs:325-332`）；`run_native(&str, NativeOptions, AppCreator)` 签名不变（`lib.rs:293-297`）；`CreationContext.egui_ctx` 仍存在；Imee 只启用 `glow` 时 `Renderer::default()` 解析为 `Glow`（`epi.rs:678+`），虽然上游默认已是 wgpu |
| `ctx.send_viewport_cmd(egui::ViewportCommand::{OuterPosition(..), InnerSize(egui::vec2(..)), Focus})`（A:244-251、411、725、756） | 兼容：三个 variant 仍在（`viewport.rs:1111, 1114, 1175`）。行为注意：0.37 eframe 不再在窗口移动时重绘（#8947）；0.38.1 修复连续 resize 的逻辑 pass 问题但另有 IME 相关 open issue #9308（见 §5.1） |
| `ctx.input(|i| i.key_pressed(egui::Key::Escape/Enter))`、`i.modifiers.ctrl/shift`、`i.pointer.any_click()`、`i.events.clone()`、`Event::Key { key, pressed, repeat, modifiers, .. }`（G:1030、1426、2392、2856-2863、3113-3121；A:936、945、1171、1320-1322） | 兼容。`Event::Key` 仍含 `key/physical_key/pressed/repeat/modifiers`（`egui-0.38.1/src/data/input/event.rs:58+`）；`InputState::key_pressed`、`modifiers`、`pointer.any_click`、`events` 不变 |
| `ctx.request_repaint()` / `ctx.request_repaint_after(Duration)`（G:767、3778；A 多处） | 兼容（`context.rs:2147, 2198`） |
| `Key::A..Z / Num0..9 / F1..F12 / Space / Enter / Escape`（G:3880-3933） | 兼容；0.37 只是新增了修饰键/Windows/Mac 专用 Key，原有变体未删 |
| `egui::Layout::right_to_left(egui::Align::Center)`、`egui::Align2::CENTER_CENTER`、`egui::vec2/pos2/Vec2/Color32/Stroke/FontId/RichText` | 兼容（0.38.1 源码中存在并被 Imee 使用）。`Align`、`Color32`、`FontId`、`Frame`、`Layout`、`Margin`、`RichText`、`Stroke`、`Vec2` 的 `use eframe::egui::{..}`（G:3；A:10）导入路径不变 |
| `rfd::FileDialog::new().set_title(..).pick_folder()/pick_file()/save_file()` 等（G:1446、2455、3239） | 与 egui 版本无关，`rfd 0.15.4` 在 lock 中，升级 eframe 不需要动 `rfd`（rfd 0.16–0.18 已发布，但本次不必顺带升级）。`rfd` 的 Windows 对话框可能阻塞事件循环，属现有行为，非本次回归 |

### 4.4 迁移工作量估算（推断）

| 项 | GUI (`imee-gui`) | AI host (`imee-ai-host`) | 合计 |
|---|---|---|---|
| `Cargo.toml` 改动 | 1 行（version + features） | 1 行 | 2 行 |
| 编译必需的生产代码改动 | `update`→`ui`、sidebar/CentralPanel、`global_style`：约 40–60 行（G:1243-1251、3772-3808、3867/3877 及调用链） | `update`→`ui`、CentralPanel、`global_style`、`edit_text_in_place`：约 18–28 行（A:48-78、894/906、908-982） | **约 60–90 行净改**（不含 `cargo fmt` 重排；涉及 4 个文件 + `Cargo.lock`） |
| 可选清理 | `Id::new` 不涉及；自绘控件 accessible name（若开 AccessKit）约 10–30 行 | `Id::new`→`Id::unique` 2–6 行；给输入框补 accessible name/label 关联（若开 AccessKit + kittest） | 约 10–35 行 |
| 首轮编译通过 | 0.25–0.5 人日 | 0.25–0.5 人日 | **0.5–1 人日** |
| 功能/回归验证 | 7 个设置页逐页目检、10 个单行输入、ComboBox、Slider、滚动、字体预览、文件对话框 | AI 面板：中文输入（IME）、多行编辑/选择/撤销、复制粘贴/Ctrl+V 文本与图片、原生提交插入/替换选区、显示/隐藏（OuterPosition/InnerSize/Focus）、Escape/Ctrl+Enter | **1–2 人日** |
| 含真机矩阵（Win10/11、RDP/VM/多显示器 DPI、NVDA/讲述人如启用 AccessKit）与打包回归 | — | — | **合计 3–5 人日**（推断；若只算开发自测可压到 1.5–2.5 人日） |

风险评级（推断）：**中低**。全部编译破坏点集中在 5 类、约 10 处调用；真正的不确定性在"不用编译就能发现的"feature 漏配（已给出）、文本渲染换核后的视觉/度量变化、以及 0.37 引入的 `TextEdit` 选区回归（#8763）在 AI host "替换选中原文"场景是否触发（见 §5.3）。

---

## 5. 行为变化、已知 issue 与回归风险

### 5.1 IME / 中文输入（egui 文本控件；与 Imee 自身 TSF 输入法相互独立）
- **已核实的时间线（正向）**：#7967 "Much improved IME"（0.34.0，egui-winit）→ #8083 组合文本下划线/光标视觉、#7983 `owns_ime_events`、#8078 IME 中断下放（0.35.0）→ **#8681 把 IME 候选窗放到文本光标位置**（0.37.0，Windows 中文输入法候选窗不再固定/错位）→ **#8885 对已有焦点再次 `request_focus` 不再打断 IME 组合**（0.38.0，关闭 issue #8813）。issue #8813 页面显示 `CLOSED`，创建 2026-11-01。
- **仍 open 的 Windows 相关 issue（已核实页面状态）**：
  - **#9308**「Windows: continuous window resize for >250 ms triggers a logic-only pass, which interrupts IME composition」——`OPEN`，创建 **2026-12-16**（即 0.38.1 发布后一天，0.38.1 用户很可能暴露）。仅当窗口持续 resize >250ms 时触发；Imee 设置窗口是普通可调整大小窗口（用户拖拽尺寸），AI 面板仅显示时发一次 `InnerSize`（A:245），推断暴露面小，但建议在 0.38.1 上实测"拖拽调整设置窗口大小时在 AI 面板/输入框里打中文"。
  - **#2317**「Can't shift IME in Windows 11」——`OPEN`，创建 2022-11-17，基于 egui 0.19，Ctrl+Space 切换微软拼音；年代久远，是否仍复现**未核实**，仅作"Windows IME 历史问题"参考。
  - 其余搜索命中的多数为 macOS/Linux/Android/Web 或旧版本；**未逐一复现**。
- **对 Imee 的含义**：Imee 的候选窗/菜单由 TSF/独立宿主负责，不走 egui 的 IME；egui IME 只影响设置页输入框（路径、令牌、搜索、模型目录）和 AI 面板两个多行输入框（A:1146、1149）。对中文用户，从 0.31.1 升到 0.38.1 的 IME 体验是**净改善**（组合文本可视化 + 候选窗跟随光标 + 不中断）。

### 5.2 AccessKit / UI Automation（Windows 读屏）
- **能力现状（已核实）**：egui 0.34+ 始终依赖 accesskit；eframe 需 `"accesskit"` feature 才会经 `egui-winit/accesskit` 创建 OS 适配器（Imee 当前未启用）。0.37 起：`WidgetType`→`egui::Role`（#8555）、弹窗/菜单/模态/面板树改进（#8581）、`Response::accessible_name`/`label_inputs_by`/`name_inputs`/`Area::role`（#8604/#8608/#8612）、`TextEdit` 支持 `SetValue`/`ReplaceSelectedText`（#8701）、不可见控件隐藏（#8621）、kittest 强制输入控件有 accessible name（#8589）。**【已核实】**
- **仍 open 的问题（页面状态 `OPEN`，2026-12-22 核实）**：
  - **#9302**「Popup menus lose UI Automation hit tests to widgets drawn below them (`accessibility_parent` puts the popup under its anchor)」——`OPEN`，创建 2026-12-19；报告版本 egui 0.37.0 / accesskit 0.25.2 / accesskit_windows 0.35.2，Windows 11；弹层（MenuButton/Popup）UIA 命中被下方控件抢走。**Imee 的 ComboBox 下拉与自绘可点卡片可能受影响**（推断）。
  - **#9339**「`ComboBox`: the open list has no name, its options are toggle buttons, and the expanded state is not set」——`OPEN`，创建 2026-12-20；明确指出在 **0.38.1** 的 `combo_box.rs` 中仍存在。
  - **#9342**「eframe: AccessKit is initialised only for the root viewport, so immediate and deferred viewports expose no accessibility tree」——`OPEN`，创建 2026-12-21；0.38.1 只给根视口建适配器。Imee 两个窗口都是各自的根视口（独立进程），**不受此条影响**（推断）。
  - **#9054**「AccessKit: a long `TextEdit` builds a `TextRun` node for every row on every frame (38 ms for 20,000 rows)」——`OPEN`，创建 2026-12-07；长文本编辑开启 AccessKit 有每帧开销。Imee 输入框通常不长，AI 结果框是 `interactive(false)` 只读（A:1222-1229），风险低（推断）。
  - **#8763**「`TextEdit` loses its selection before the clicked widget runs (regression in 0.37)」——`OPEN`，创建 2026-10-22；不影响编译，见 §5.3。
- **结论**：可以开启 root 窗口的 AccessKit 获得按钮/标签/文本输入/复选/滑块的 UIA 基础可访问性，但 **ComboBox 弹层、自绘控件（G:1253-1265 的 logo、G:2205-2210 的圆点、G:2325-2357 的配色卡片）目前没有完整语义**；若产品把"读屏可用"当卖点，需要预留补 `Role`/`accessible_name`/键盘替代的工时，并以 NVDA/讲述人实测为准（未实测）。

### 5.3 文本编辑 Regression 对 AI host 的潜在影响（需实测）
- `#8763`：0.37.0 起，点击聚焦 `TextEdit` 外的按钮时，字段选区会在同一 pass 内、按钮代码运行前被折叠。AI host 的"替换选中原文"按钮（A:1262-1279）会调用 `apply_result(ctx, true)`；而原生提交路径 `apply_native_edit`（A:308-340）依赖 `TextEdit::load_state(ctx, id)` 的 `char_range()`，并在 `poll_native_commits`（在 UI 之后运行，A:1042-1047）里取范围。若点击按钮导致选区在读取前被折叠，`CommitIntent::ReplaceSelection` 且 `start == end` 时 `edit_text_in_place` 返回 `Err(CommitStatus::UnsupportedIntent)`（A:58-60）——用户会觉得"替换选中原文"偶尔无效或只插入。**此为基于 issue 描述与代码结构的推断，未实测；升级后应列为 P0 手测项**（步骤：在 AI 指令框选中一段文字 → 点"替换选中原文" → 检查是否整段被替换；同时测键盘 Enter 替代路径）。若复现，缓解方案：点击按钮前捕获的 `context_text` 作为替换目标（业务层已有原文副本），或跟踪上游修复/在 0.38.x 后续版本升级。

### 5.4 视觉/排版变化（截图基线会变）
- 默认字号 12.5→13.0（0.33，#7521）；字距/kerning 改进（0.33 #7431、0.35 #8031）；skrifa+vello_cpu 的 hinting/清晰度（0.34 #7694）；`TextEdit` 像素网格对齐（0.38 #9000）、单行垂直居中（0.38 #8993）；按钮更宽松/圆角更大（0.37 #8617/#8445）；ScrollArea 边缘渐隐（0.34 #8018）与惯性回弹（0.37）；`Window`/Panel margin 重做（0.35 #7725）；CJK 行首禁则（0.37 #8658）会改变中文长说明的换行位置；Skrifa 渲染的 `msyh.ttc` 字形基线/宽度可能与 ab_glyph 有亚像素差异。Imee 大量使用自定义 `Frame` 与显式字号，整体布局应稳定，但**任何像素对比测试/截图文档都需重新生成**（docs/assets 下现有 settings-*.png 是旧版截图，属文档同步范围，本次未改）。**【已核实：条目；影响程度为推断】**

### 5.5 GPU / glow / wgpu（Windows 实际兼容性）
- **glow = OpenGL 路径**：egui_glow 要求 **OpenGL 2.0+**（issue #3165 标题原文 "egui_glow requires opengl 2.0+"，`OPEN`，2023-07-17；报告者经 VS Code Remote SSH 到 Windows 10 + Intel UHD 630 仍报错，说明远程/会话环境下 GL 版本协商可能异常）。**RDP**：issue **#2573**「egui_glow will crash when use it from windows RDP」——`OPEN`，创建 **2023-01-11**；描述"gl init failed in windows remote desktop；用 egui_wgpu 正常，但 egui_wgpu 在 Windows 7 不可用；希望有图形初始化失败的 fallback"。这是 2023 年针对旧版 egui/glow 的报告，**在 0.38.1 是否仍复现未核实**；但 0.37.0 的 eframe/egui_glow 改动「回退到 compatibility-profile OpenGL 上下文」（#8655）正是针对老驱动/受限 GL 环境的加固（**推断为改善**）。另有 **#1876** 旧集成显卡渲染异常（`OPEN`，2022-07-31，Windows 8.1 + Mobile Intel 4 Series）、**#4821** "Glutin error: extension to create ES context with wgl is not present"（`OPEN`）等历史问题。
- **wgpu = 默认但非"万能"**：上游 0.34 起把 eframe 默认切换为 wgpu（#7615），测试重心随之迁移；Windows 上 wgpu 仍可能遇到适配器/驱动/表面问题（如 issue **#5269**「Enabling the wgpu feature results in a panic "The surface isn't supported by this adapter"」，`OPEN`，2024-10-15，Linux 报告；Windows 上也有 #4451 透明窗口等历史问题——未逐一核实）。wgpu 的 Windows 后端选择顺序、对 DX12/Vulkan/GL 的具体回退策略**未核实**（不凭记忆断言）。
- **对 Imee 的建议**：维持 `glow` 作为默认（体积小、编译快、现有代码已验证；且 0.37 的 compatibility-profile 回退提升了老环境存活率）；**不要在这次升级里顺手切 wgpu**。若产品明确要求覆盖 RDP/VDI/老显卡/混合显卡，把"可选 wgpu 后端"作为独立立项：同时启用 `glow`+`wgpu` feature 后在 `NativeOptions.renderer` 里按配置/探测选择，准备真机矩阵（RDP、Hyper-V/VMware、Win10 老核显、双显卡笔记本、多显示器不同 DPI），并接受二进制与编译时间上升（推断）。本次只做 glow 路径的 0.38.1 回归即可。

### 5.6 二进制体积 / 启动 / 内存（未实测）
- 本次任务禁止 `cargo build`，**没有实测数据**。可核实的事实：0.34 起 egui 始终编入 accesskit；0.34 字体栈从 `ab_glyph` 变为 `skrifa`+`vello_cpu`；0.35 引入 `harfrust`；0.37 若开 `system_fonts` 则额外引入 `egui_system_font_provider`+`fontique`（含系统字体枚举/解析）；wgpu 会引入 wgpu-core/wgpu-hal/naga 等（Imee 当前未启用 wgpu，lock 中无 `egui-wgpu`/`wgpu`）。**推断**：0.38.1 + glow 的二进制增量主要来自字体/文本栈与 accesskit，预计为百 KB～低 MB 量级；开 `system_fonts` 与 `accesskit` 再增一些；启动时 `system_fonts` 可能枚举系统字体（首次回退有额外开销），但 Imee 自备微软雅黑用于全部中文正文，系统字体只在缺字/emoji 时被查询。需要在真实构建后测量（体积、冷启动、空闲 CPU/内存、滚动帧率）；0.36.2 的 #8398 与 0.38 的 #8947 对空闲/移动窗口 CPU 是正向修复。

### 5.7 MSRV / 工具链
- 0.36+ 要求 Rust **1.95**；本机 1.99.1 满足。若 Imee 有外部源码构建者或 CI 使用较早 stable，需要在发布说明/CI 中同步（CI 未核实）。workspace 已是 edition 2024，无额外迁移成本。

---

## 6. egui 本身的优劣势（有据可查）

### 6.1 即时模式 vs 复杂设置页的可维护性
- **事实**：egui 是即时模式（每帧重建 UI）；无保留式控件树/数据绑定/声明式样式表；状态由应用自己持有（Imee 的 `App` 结构体 + 各页方法）。egui 0.34–0.38 仍在快速演进 API：`App::update`→`ui/logic`、`SidePanel`→`Panel`、`Context::style`→`global_style`、`Id::new` 弃用、ComboBox/Button 改 atoms——**这些恰是 Imee 升级要改的点**，说明其 API 尚未稳定（已核实）。
- **Imee 现状**：`imee-gui/src/main.rs` 单文件 3977 行，7 个页面全部以 `fn *_page(&mut self, ui: &mut egui::Ui)` 形式挂在 `impl App` 上，页内大量 `ui.horizontal(|ui| ...)` 闭包 + `self` 可变借用；`changed` 标志、`task_rx` 轮询、`sync_preview_font` 等手动状态机。优点：无隐藏状态、重绘逻辑直白、容易做高度定制视觉（Imee 的暖色卡片风格、自绘 logo/圆点/配色卡、AI 深色面板都能实现）；缺点：编译期借用检查与闭包嵌套让大页面难拆、难单测；样式分散在各处 `Frame::NONE...` 字面量里，无统一设计 token（颜色常量已有，但间距/圆角/字号硬编码）；升级时 API 面暴露大。
- **判断（推断）**：对 Imee 这种"7 页设置 + 一个 AI 面板"的规模，egui 的即时模式**可维护性中等**——不需要引入 retained 框架的绑定样板，但 3977 行单文件已经超过舒适区，应拆模块（§7.3）。这次升级的 60–90 行改动也印证：破坏面广（10 处）但每处很浅。与"换成 Slint/iced/Dioxus/WinUI"相比，换库成本是数周级且会丢掉现有视觉与已调试的 IME 行为，**不建议仅因本次 API 变动换库**。

### 6.2 AccessKit / UI Automation 支持程度
- 见 §5.2。**事实**：0.34 起 accesskit 常驻；0.37 大幅补齐角色/命名/菜单面板树/TextEdit SetValue；kittest 用 AccessKit 树做查询。**局限**：ComboBox 弹层命名/角色（#9339，0.38.1 仍在）、弹层 UIA 命中（#9302，Windows 11）、非根视口（#9342）、长文本性能（#9054）、0.37 选区回归（#8763）均 open；自绘控件不会自动可访问。**判断（推断）**：对"能用读屏走完设置流程"的基本目标，0.38.1 已可用（需开启 feature 并补少量 accessible name）；对"完整、稳定的 Win11 UIA 体验"还不够成熟，应作为渐进目标，不建议把它当成升级的主要卖点。

### 6.3 中文输入 / IME
- 见 §5.1。**事实**：egui 自身不做输入法，只做文本控件 + winit IME 事件转发；0.34–0.38 是 IME 修复最密集的时期（#7967、#8083、#8681、#8885）；Windows 仍有 open 的 #9308（连续 resize 打断组合，2026-12-16）与陈旧的 #2317。**判断（推断）**：对设置页/AI 面板这类"少量中文文本输入"，0.38.1 明显好于 0.31.1（尤其候选窗定位与组合可视化）；但与原生 WinUI/TSF 控件相比，长文本/复杂输入法/手写/语音等场景的打磨仍有限；Imee 的核心输入法（TSF 候选窗）不在 egui 内，因此 egui 的 IME 缺陷不会影响主打字体验，只影响辅助窗口。

### 6.4 文本编辑（复制粘贴、撤销、选择、光标、多行）
- **事实**：`TextEdit` 支持单选/多行、光标与选区、双击/三击/拖选（0.37 修双击误判三击 #7915）、撤销/重做、复制/剪切/粘贴（经集成层 `clipboard` feature）；0.32 起按 Unicode grapheme 移动箭头（#5812）、`TextEditState` 可编程读取/写入光标与选区（AI host 的 `load_state`/`CCursorRange`/`store` 已验证 0.38.1 仍可用）；0.38 修了像素对齐与单行垂直居中。**局限**：没有富文本编辑；`#8763` 选区回归影响"选中后点按钮"类交互（AI host 需实测）；长文档/多行有历史性能问题（0.34.2 优化大文档选区 #7917、0.38 AccessKit 每行节点开销 #9054）；中文 IME 组合依赖 winit。**判断（推断）**：AI host 的文本编辑需求（多行中文输入、选择后提交、只读结果框）在 0.38.1 上可满足，但要把 #8763 列为验收项。

### 6.5 字体渲染（ab_glyph → skrifa/vello_cpu、CJK 回退、emoji、可变字体）
- **事实**：0.31/0.32 用 `ab_glyph`（lock 中 ab_glyph 0.2.33）；0.34 换 `skrifa`+`vello_cpu`，支持字体 hinting 与可变字体轴；0.35 用 `harfrust` 做 shaping/kerning/ligatures；0.37 增加系统字体提供器（`fontique`）从而支持**任意系统字形与彩色 emoji**，并修复 Windows 系统字体缺中文字形（#8688）；0.38 修复全角/CJK 标点缺失（#8849）与 CJK 字形偏高裁切（#8804）；`msyh.ttc`/`msyhbd.ttc` 由 epaint 用 skrifa 解析（`FontData::from_owned` 的 `index` 默认 0；TTC 能解析但紧贴基线的 hinting 效果需目测）。**未核实/推断**：是否使用子像素 RGB 抗锯齿（从 coverage/颜色传递函数与 vello_cpu 路径看更可能是灰度抗锯齿+亚像素定位，不宣称 LCD 子像素）；彩色 emoji 需 `system_fonts`；微软雅黑在 vello_cpu hinting 下与旧 ab_glyph 的观感差异未实测。
- **判断（推断）**：若继续用 0.31.1，只能吃 ab_glyph 的旧渲染；升到 0.38.1 并在真机确认字体观感，是中文界面观感/清晰度提升最直接的一项。Imee 已自备微软雅黑并显式指定字号，不依赖 egui 默认字体显示中文——这降低了对 `default_fonts`/系统字体的依赖，但也意味着 0.37/0.38 的 CJK 修复只影响"雅黑缺字/全角标点/emoji"这些边缘字形；开启 `system_fonts` 后收益才完整。

### 6.6 原生观感
- **事实**：egui 控件是自绘的跨平台样式（默认字体 Ubuntu/Hack + emoji 图标字体；0.37 起默认按钮更圆更大），不是 WinUI/Fluent；窗口外框/标题栏由 winit 提供原生装饰（GUI 窗口如此），AI 面板用 `with_decorations(false)` 自绘无边框。egui 不提供原生菜单栏/原生系统控件；文件对话框由 `rfd` 提供原生 Win32 对话框（Imee 已用）。**判断（推断）**：Imee 的界面本来就是强品牌化自绘（NAVY 侧栏、暖色卡片、ACCENT 橙、AI 深色主题），"不够原生"不是实际损失；真正要关注的是高 DPI 缩放、字体清晰度、标题栏/阴影跟随系统主题（0.36 起同步、0.37 修 Windows 标题栏刷新），这些在 0.38.1 更好。

### 6.7 GPU 要求与兼容性
- 见 §5.5。**事实**：glow 走 OpenGL 2.0+；wgpu 自 0.34 为上游默认；0.37 给 glow 加了 compatibility-profile 回退。**判断（推断）**：Windows 实体机上 OpenGL 通常由显卡驱动提供，Imee 目前用 glow 跑设置页属于低负载 2D，绝大多数环境没问题；RDP/VDI/老核显是已知风险区（#2573/#3165/#1876）。wgpu 在这些环境未必更稳（取决于是否有可用 D3D12/Vulkan 适配器；Windows 7 明确不支持 wgpu 是 #2573 报告者的说法，已在 0.34+ 不再作为支持目标，未核实）。**结论**：保持 glow；把 wgpu 当"可选后备/独立实验"，不要在本次升级中替换。

### 6.8 二进制体积与依赖、启动/内存
- 见 §5.6。**事实**：Imee 当前 egui 路径只有 glow（`cargo tree` 无 egui-wgpu/wgpu/accesskit）；0.38.1 的 glow 路径会新增 skrifa/vello_cpu/harfrust 等，accesskit 始终编入（即便 feature 关闭，egui 仍依赖该 crate，只是不建 OS adapter），`system_fonts` 可选。**判断（推断）**：二进制增量可控但需实测；wgpu 显著更重；启动/内存无实测数据，不下结论。

### 6.9 测试自动化（egui_kittest / AccessKit / egui_mcp）
- **事实**：`egui_kittest 0.38.1` 是官方测试框架：基于 AccessKit 节点查询（`get_by_label` 等）、可用软件渲染做像素快照（0.33 起 `HarnessBuilder::with_os`、`rendering` 可选）、`Harness::spawn_eframe_app`（0.35 #8120，可直接驱动 eframe App）、`HarnessBuilder::with_context_setup`（0.37 #8686）、mp4 录制（0.37 #8118）、`kittest.toml`（0.34）、拖放助手（0.33.3 #7690）、`UPDATE_SNAPSHOTS=force`（0.33）；0.37 起**输入控件缺 accessible name 会直接 fail**（#8589），并提供 `Ui::label_inputs_by`/`Response::accessible_name` 解决（#8604/#8608）。0.35 起 eframe 有 `inspection` feature + `egui_inspection` 插件（`EGUI_INSPECTION=1` 监听 5719，配合 `egui_mcp` 让 agent 操作运行中的 egui 应用，见 §3 0.35）。Imee 目前**没有** egui_kittest 依赖（已核实 `Cargo.toml`）；AI host 有 3 个针对 `edit_text_in_place` 的纯单测（A:1482-1522），不依赖窗口。
- **判断（推断）**：迁移本身不必引入 kittest；迁移完成后，可优先为 AI host 的 `edit_text_in_place`/选区提交补单测（成本低、防 #8763 类回归），再考虑对设置页关键路径（选择字体/方案、保存）加 kittest smoke；快照测试需固定字体/DPI 且会受本次文本渲染变化影响，投入中等。`inspection`/`egui_mcp` 对自动化验收很有用，但 0.38.1 才起步，属可选实验项。

---

## 7. 方案对比与推荐

### 7.1 A / B / C 对比

| 方案 | 内容 | 优点 | 缺点/风险 | 适用条件 |
|---|---|---|---|---|
| **A 保持 0.31.1** | 不动依赖 | 零回归风险、零开发成本 | 继续落后 21 个月；无 0.34–0.38 的 IME/IME 候选窗定位、CJK 标点/裁切修复、彩色 emoji/系统回退、AccessKit 改进、0.36.2 空闲 CPU 修复、Windows 滚动/标题栏修复；未来跨度只会更大（0.34 已是 9 个月前），且生态 crate（rfd 等）后续升级可能要求新 egui；`glow` 路径虽在维护但已非上游默认，测试重心在 wgpu | 近期发布冻结、无回归人力；或当前 RDP/老显卡现场稳定且不能冒字体/IME 变化风险 |
| **B 小步升级到中间版本** | 例：`0.31.1 → 0.34.3`（第一波）→ `0.36.2` 或 `0.37.0` 或继续 `0.38.1` | 0.34.3 后编译器帮你找齐 App/Panel 弃用点；每步 diff 小、易回滚；0.36.2 已含 improved IME/组合视觉/CPU 空转修复；0.37.0 有系统字体/候选窗定位/AccessKit 大补 | **若终态停在 0.36.2**：同样付了 App/Panel/style/CCursor 全部代价，却拿不到 0.37 的 IME 候选窗定位与 0.38 的 Windows CJK 字体修复——**不推荐作为终态**。**若终态停在 0.37.0**：沉淀 2 个月、较稳，但缺 0.38.0 的 #8849/#8804/#8885/#9000 与 0.38.1 的 epaint 文本修复；到 0.38 时还要再改一轮（量小） | 想要"每步可发布、可回滚"的团队节奏；建议把 0.34.3 当**中间检查点**而非终点，最终仍落到 0.38.1 |
| **C 直升 0.38.1** | 一次改完 5 类破坏点 + feature 修正 | 一次到位；直接拿到全部中文/IME/字体/AccessKit 修复；改动集中、易于在 1 个 PR 里审查（约 60–90 行）；没有"中间版本已废弃 API 的二次改名"成本 | 单次 diff 稍大；0.38.1 发布仅 7 天，线上样本少；文本渲染换核 + 4 个版本的视觉变化叠加，回归定位需逐项排查；需真机验证 IME/剪贴板 | 有 1–2 天回归窗口、能准备 Win10/11 测试机；推荐作为**实际落地方式** |

### 7.2 明确推荐

**推荐：以 0.38.1 为落点（C 的目标），用两步提交执行（B 的节奏）：`0.31.1 → 0.34.3`（只改 `App::update→ui`，可选顺带把 Panel/style 的弃用警告一并清掉并验证）→ `0.38.1`（完成剩余改名 + 显式 feature）。** 如果排期只允许一次改动，**直接升 0.38.1 可以接受**（不推荐先升到 0.34 再长期停留）。**不建议选择 0.38.2 等待策略**：0.38.1 无 eframe/egui_glow 改动，主要风险项（AccessKit 新 issue）只在启用 `accesskit` 时才相关；若发版窗口极紧，可先合入、pin `=0.38.1`、等 0.38.2 再放宽。**不建议退回 0.37.0 作为终态**：失去的正是 Windows 中文渲染与 IME 的关键修复。

**触发条件**：
- 建议**现在升级到 0.38.1**，如果满足任一：① 下个版本需要修 Windows 中文输入体验（候选窗位置、组合文本、emoji/生僻字/全角标点缺字）；② 计划对外宣称无障碍/UIA 支持；③ 团队有 1–2 天真机回归窗口，愿意一并把 feature 显式化与截图基线更新；④ 需要避免"再拖一年、跨度到 0.40+"的迁移债。
- 建议**暂留 0.31.1（并在 0.31.1 上先做零风险改动：仅加 `"accesskit"` feature 试水）**，如果：① 未来 2–4 周内有发布冻结且没有回归人力；② 有 RDP/老显卡/Windows 10 低配现场正在稳定运行且无法提供测试机；③ 上游尚未出现修复 #8763/#9308 的版本而你高度依赖"选中后点按钮替换"。
- **不要选择**：停在 0.34/0.36/0.37 作为最终版本；或本次顺带切 wgpu；或升级同时大改 UI 视觉。

### 7.3 若不换库：egui 内部高性价比改进（按性价比排序，推断）

1. **显式化 feature（最高性价比，1 行 ×2）**：升级时两个 `Cargo.toml` 写全 `["glow", "default_fonts", "clipboard", "links"]`；按需 `"accesskit"`、`"system_fonts"`。若暂不升级：在 0.31.1 上先加 `"accesskit"` 做一次 UIA 试水（0.31.1 的 eframe `accesskit` feature 存在），为将来决策积累证据。
2. **拆分 `imee-gui/src/main.rs`（3977 行）**：建议 `main.rs`（入口/App 状态/eframe 胶水）+ `theme.rs`（颜色/字号/间距常量、`install_fonts`、`ui_font_definitions`）+ `pages/{general,library,menus,appearance,voice,ai,diagnostics}.rs` + `widgets.rs`（card/banner/header/problem_card 等复用件）。AI host 可把 `install_fonts`、`AiTextField`、文本编辑逻辑拆出。纯重构、低风险，最好在升级前或与升级同一 PR 但独立 commit 完成；之后每次 egui 升级只需改入口胶水。
3. **字体策略**：继续自备 `msyh.ttc`/`msyhbd.ttc` 作为中文主字体（不依赖系统枚举）；升级后开启 `system_fonts` 让生僻字/emoji/全角标点走系统回退；目测 `FontTweak`（hinting/scale）必要时微调；保留 `default_fonts`。
4. **渲染后端**：维持 glow。把"wgpu 可选后备"列为独立项目，仅在 RDP/VM/老显卡工单达到阈值（如 ≥3 个可复现现场）时启动；届时加 `wgpu` feature + `NativeOptions.renderer` 选择 + 真机矩阵。
5. **测试与自动化**：先给 AI host 的 `edit_text_in_place`/选区行为加单测（现有 3 个 + 建议新增"点击按钮后 ReplaceSelection"的集成级用例或手工脚本）；再用 `egui_kittest`（0.38.1）为设置页关键路径写 2–3 个 smoke（选目录→检测→显示、字体选择、保存），用 `AccessKit` 名称定位；像素快照测试待字体稳定后再加。`inspection`+`egui_mcp` 可用于 CI/人工验收辅助（可选）。
6. **代码卫生**：`Id::new`→`Id::unique`（A:141-142，改后手测 `load_state` 仍能取到状态）；`ctx.style/set_style`→`global_style/set_global_style`；统一用 `ctx.all_styles_mut` 时留意主题；给自绘可点卡片/圆点/logo 补 `accessible_name`/`Role`（若开 AccessKit）；`TextEdit` 尽量保留显式 id 以便测试与原生提交。
7. **AccessKit 范围控制**：先以"读屏能完成：导航按钮、单行输入、多行输入、Checkbox、Slider"为目标验收；ComboBox 弹层与自绘候选预览标注为已知限制（#9302/#9339），必要时提供键盘/纯按钮替代路径。

---

## 8. 未核实 / 未查完事项（诚实边界）

- **未在 0.38.1 上实际编译或运行**（任务禁止 `cargo build`）；所有"兼容/不破坏"结论来自 0.38.1 crates.io 源码签名核对与官方 CHANGELOG，仍需在分支执行 `cargo check -p imee-gui -p imee-ai-host` 与实测确认。`cargo tree` 为只读依赖图解析（`--offline`），未修改 `target`。
- 0.38.1 的 PR 详情页通过 GitHub HTML 抓取时只得到通用 Pull requests 列表页（可能是反爬/重定向），PR 内容依据官方 CHANGELOG 条目；issue 页面（#9308、#8720、#2573、#3165、#9302、#9339、#9342、#9054、#8763、#2317、#5269、#1876、#8813）已抓取标题/状态/创建时间/描述摘要。
- `#2573`/`#3165`/`#1876` 等 glow/RDP/老显卡 issue 为 2022–2023 年报告，未在 0.38.1 复现；0.37 的 compatibility-profile 回退（#8655）对其改善程度未实测。
- wgpu 在 Windows 的默认 backend 选择/回退顺序、RDP/VDI 下表现、wgpu 31 与 egui-wgpu 0.38.1 的对应关系未核实。
- AccessKit 在 NVDA/Windows 讲述人/Inspect.exe 下的实际表现未测试；#9302/#9339/#9342/#9054 未逐一复现；Imee 自绘控件补语义的成本为估计。
- `#8763` 是否在 AI host "替换选中原文"路径触发为代码推断，**未实测**；`#9308` 对 Imee 调整窗口大小/输入中文的实际影响未实测。
- 二进制体积、启动时间、内存/CPU、滚动帧率无实测（未构建）。
- README/CI 对 Rust 工具链的声明未核对；只确认本机 rustc 1.99.1、edition 2024、根 Cargo.toml 无 `rust-version`。
- 未验证 `msyh.ttc`/`msyhbd.ttc` 在 skrifa/vello_cpu 下的具体视觉差异；未做字体截图对比。
- egui_kittest 接入成本未做原型；`inspection`/`egui_mcp` 未试用。
- 0.38.1 发布仅 7 天，社区回归样本有限；0.38.2 是否/何时发布未知（未核实路线图）。

---

## 9. 参考来源（均为 2026-12-22 访问）

**官方 CHANGELOG（raw.githubusercontent.com，master 分支）**
- egui（核心）：<https://raw.githubusercontent.com/emilk/egui/master/CHANGELOG.md>（已本地存档并通读 0.32.0–0.38.1，即文件第 17–984 行）
- eframe：<https://raw.githubusercontent.com/emilk/egui/master/crates/eframe/CHANGELOG.md>
- epaint：<https://raw.githubusercontent.com/emilk/egui/master/crates/epaint/CHANGELOG.md>
- egui-winit：<https://raw.githubusercontent.com/emilk/egui/master/crates/egui-winit/CHANGELOG.md>
- egui_glow：<https://raw.githubusercontent.com/emilk/egui/master/crates/egui_glow/CHANGELOG.md>
- egui-wgpu：<https://raw.githubusercontent.com/emilk/egui/master/crates/egui-wgpu/CHANGELOG.md>
- egui_kittest：<https://raw.githubusercontent.com/emilk/egui/master/crates/egui_kittest/CHANGELOG.md>
- egui_extras：<https://raw.githubusercontent.com/emilk/egui/master/crates/egui_extras/CHANGELOG.md>

**crates.io API（发布时间、MSRV、feature 定义）**
- <https://crates.io/api/v1/crates/egui>、`/eframe`、`/egui_glow`、`/egui-wgpu`、`/egui-winit`、`/egui_kittest`、`/epaint`、`/egui_extras`、`/glow`、`/winit`、`/rfd`、`/accesskit`、`/accesskit_winit`、`/wgpu`、`/skrifa`、`/vello_cpu`、`/fontique`、`/harfrust`（脚本按 `versions[].created_at / rust_version / features` 读取）

**crates.io 源码包（方法签名核对）**
- <https://static.crates.io/crates/egui/egui-0.38.1.crate>、`egui-0.34.0.crate`、`egui-0.35.0.crate`、`egui-0.37.0.crate`、`egui-0.31.1.crate`
- <https://static.crates.io/crates/epaint/epaint-0.38.1.crate>、`epaint-0.31.1.crate`
- <https://static.crates.io/crates/eframe/eframe-0.38.1.crate>、`eframe-0.34.0.crate`、`eframe-0.31.1.crate`
- 关键核对位置：`eframe-0.38.1/src/epi.rs:164-197, 325-332, 678+`；`eframe-0.34.0/src/epi.rs:138-176`；`egui-0.38.1/src/containers/panel.rs:252-431, 1345-1380`；`egui-0.38.1/src/context.rs:2014, 2524-2723, 2833, 4585`；`egui-0.38.1/src/text_selection/cursor_range.rs:12-105`；`egui-0.38.1/src/id.rs:91-133`；`egui-0.38.1/src/containers/frame.rs:160-166, 247-295`；`epaint-0.38.1/src/margin.rs:13-49`；`epaint-0.38.1/src/corner_radius.rs:13-59`；`epaint-0.38.1/src/text/font_data.rs:27-43`；`epaint-0.38.1/src/text/index.rs:19-31`；`epaint-0.38.1/src/text/cursor.rs:10-33`；`epaint-0.38.1/src/image.rs:72-200`；`egui-0.38.1/src/widgets/text_edit/{builder.rs,state.rs}`；`egui-0.38.1/src/atomics/atoms.rs:247`；`egui-winit 0.38.1` / `eframe 0.38.1` 的 `Cargo.toml` feature 表。

**GitHub issue（状态/日期以页面为准）**
- #9308 Windows 连续 resize 打断 IME 组合（OPEN，2026-12-16）：<https://github.com/emilk/egui/issues/9308>
- #8813 IME 组合被对已聚焦控件重复 `request_focus` 打断（CLOSED，2026-11-01；由 0.38.0 #8885 修复）：<https://github.com/emilk/egui/issues/8813>
- #8720 Add native Chinese support（OPEN，2026-10-15；请求内置 zh-CN 本地化/文档，非文本渲染 bug）：<https://github.com/emilk/egui/issues/8720>
- #2317 Can't shift IME in Windows 11（OPEN，2022-11-17，egui 0.19 时代）：<https://github.com/emilk/egui/issues/2317>
- #8763 `TextEdit` loses its selection before the clicked widget runs (regression in 0.37)（OPEN，2026-10-22）：<https://github.com/emilk/egui/issues/8763>
- #2573 egui_glow will crash when use it from windows RDP（OPEN，2023-01-11）：<https://github.com/emilk/egui/issues/2573>
- #3165 "egui_glow requires opengl 2.0+."（OPEN，2023-07-17）：<https://github.com/emilk/egui/issues/3165>
- #1876 Broken rendering on integrated graphics（OPEN，2022-07-31）：<https://github.com/emilk/egui/issues/1876>
- #5269 wgpu "The surface isn't supported by this adapter"（OPEN，2024-10-15）：<https://github.com/emilk/egui/issues/5269>
- #9302 Popup menus lose UIA hit tests to widgets drawn below them（OPEN，2026-12-19）：<https://github.com/emilk/egui/issues/9302>
- #9339 ComboBox open list unnamed/toggle buttons/expanded state（OPEN，2026-12-20，0.38.1 仍存在）：<https://github.com/emilk/egui/issues/9339>
- #9342 eframe AccessKit only initialised for root viewport（OPEN，2026-12-21）：<https://github.com/emilk/egui/issues/9342>
- #9054 AccessKit long TextEdit builds TextRun per row every frame（OPEN，2026-12-07）：<https://github.com/emilk/egui/issues/9054>

**本仓库被检查的代码（只读，未修改）**
- `crates/imee-gui/Cargo.toml`、`crates/imee-ai-host/Cargo.toml`、`Cargo.toml`、`Cargo.lock`
- `crates/imee-gui/src/main.rs`（3977 行）、`crates/imee-ai-host/src/main.rs`（1533 行）及 `crates/imee-ai-host/src/*.rs`
- `cargo tree --offline -p imee-gui -e features -i eframe|egui|egui-winit`、`-p imee-ai-host -e features -i eframe`（只读）

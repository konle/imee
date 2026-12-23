# 用 Rune 替换 egui：Imee 设置页与 AI 面板移植体验报告

> 日期：2026-12-23（Asia/Shanghai）
>
> 实验分支：`feat/rune-ui`（基于已推送的 `main` 提交 `0c20ec8`）
>
> 性质：**技术预研 / 可运行移植**，不是建议直接合并发布的最终交付。

![Rune 渲染的 Imee 设置页 · 通用设置](assets/rune-settings-general.png)

## 1. 先给结论

| 问题 | 实测答案 |
| --- | --- |
| 能不能把 Imee 两个 egui 表面都换成 Rune？ | **能。** `imee.exe`（设置）和 `imee-ai-host.exe`（AI 面板）现在都直接依赖并运行 `rune`；两个 crate 的 `Cargo.toml` 不再声明 `eframe`/`egui`，锁文件中 `eframe`、`egui`、`egui-winit`、`egui_glow`、`winit` 条目均为 0。候选窗、托盘、语音胶囊仍保持原生 Win32/GDI，本来就不是 egui。 |
| 用的是哪个 Rune？ | **`anomalyco/rune` 的原生 GPU UI 框架**，不是 crates.io 上同名的 `rune` 脚本语言。锁定最新 `dev` 提交 `080b6271e3f0d3e15b2d7c0a718265217a6a8084`（提交时间 2026-12-22 22:57 UTC；调研时 GitHub 无 release、无 tag、crates.io 无 `rune-ui*`）。 |
| 是否提升 UI 开发/验证效率？ | **对“写视图 → 看渲染 → 驱动交互 → 断言状态”的闭环提升非常明显。** 7 个设置页无窗口渲染每个进程退出码 0，冷进程约 0.7–2.0 秒；40 帧含点击、切页、写回配置的脚本墙钟约 0.94 秒。不再需要抢前台或等待异步 AI 输出后猜截图时机。 |
| 是否意味着 egui 已无优势、可立刻删掉 production 分支？ | **还不能。** egui 版本的功能成熟度和控件覆盖仍更高；本次 Rune 设置页是功能可用的移植，但有几项旧控件没有一比一搬完（见 §5）。此外 Rune 的 `AppHandle::focus()` 在本机对隐藏/最小化普通窗口不够可靠，AI 面板需要我们自己补 Win32 恢复/置前逻辑。Rune 适合保留为实验分支继续验证，不宜仅凭这次体验直接替换稳定发布栈。 |

![Rune 无窗口渲染的 AI 指挥面板](assets/rune-ai-panel.png)

上图是 Rune 在无显示窗口的 headless 模式下，以真实布局/文字/绘制管线导出的 1580×1240 PNG；不包含系统标题栏。实际桌面版的普通标题栏、最小化/最大化/尺寸样式由另一组 Win32 探针实测，见 §4。

## 2. 版本与“别弄错 crate”

```toml
# Cargo.toml（workspace）
rune = { git = "https://github.com/anomalyco/rune", rev = "080b6271e3f0d3e15b2d7c0a718265217a6a8084" }

# crates/imee-gui/Cargo.toml 和 crates/imee-ai-host/Cargo.toml
rune.workspace = true
```

- **正确 crate**：仓库 `https://github.com/anomalyco/rune`，包名 `rune`，Rust 导入名也是 `rune`。调研时最新提交即上述 rev；实验期间上游 `dev` HEAD 未变化。
- **错误但容易误装的 crate**：crates.io 的 `rune 0.14.2` 是 `rune-rs/rune` 嵌入式脚本语言，和本报告无关；`rune-gui`、`rune-cli` 等名称也有同名歧义。
- 上游无正式 release，所以只能钉 git rev。`Cargo.lock` 现在记录了官方 git URL 和 57 条同一 rev 的 Rune workspace 包来源，`cargo build --offline` 可复现实验环境。
- 本机获取上游 git pack 的 HTTPS 通道很慢；验证时用现有 SSH 凭据通过临时 `url.ssh://git@github.com/.insteadOf=https://github.com/` 完成 `cargo fetch`，**仓库里的依赖 URL 仍是官方 HTTPS 写法**，未提交本机路径或凭据。

## 3. 改了什么

### 3.1 先完成并推送的 main：AI 窗口“正规化”（`0c20ec8`）

- 放弃另一会话遗留的 5 个已跟踪文件改动，`main` 从干净基线开始。
- `imee-ai-host` 由无边框、固定尺寸、不在任务栏、始终置顶、每次居中定位的工具窗，改成带原生标题栏的普通可调整大小窗口：有最小化/最大化/关闭，任务栏有图标，不置顶，由 Windows 首次层叠摆放，记住用户拖动/缩放后的位置。
- 关闭按钮（或 Esc）隐藏到托盘而不是杀进程；全局热键再次呼出同一个窗口。最小化时热键恢复而不是隐藏。
- eframe 0.38 在隐藏/最小化时只跑 `logic` 不跑 `ui`。心跳、热键、流式结果轮询移到 `logic`，避免“最小化后被 supervisor 误判卡死并重启”。
- 桌面隔离 QA 实测：普通态 `visible=True topmost=False toolwindow=False caption/thickframe/minbox/maxbox=True`；最小化 6.5 秒内 UI 心跳序号持续增长、进程存活；WM_CLOSE 后进程存活且窗口隐藏；再次热键恢复同一 HWND 和原几何位置。17 项 AI host 单元测试通过，已推送到 `origin/main`。

### 3.2 新分支：Rune 替换

- **AI host**：保留 provider、UIA 选区捕获、剪贴板图片读取/编码、稳定提交协议；把整个视图、状态模型、输入/快捷键与窗口生命周期移植到 Rune `El` / `TextEdit` / `AppSpec::poll`。
  - Rune headless 测试与 Win32 实际窗口测试互补：前者快速看界面/状态，后者专门验证 `IsIconic`、前台、隐藏、心跳等 OS 行为。
  - 原生语音文字写入从 egui 字符索引改为 Rune `TextEdit` 的 UTF-8 字节选区；新增/改写反向选区、Unicode 插入、无选区拒绝替换等测试。
  - Ctrl+V 文本、Ctrl+Shift+V 强制图片、Ctrl+Enter 执行/中止、Enter 确认结果、Esc 隐藏等走 Rune `on_key_capture`；实际剪贴板图片粘贴未在本次中做真人级端到端验收。
- **设置 GUI**：保留并复用 `main.rs` 中配置/部署/引擎/语音/更新/认证等业务代码，新增 `crates/imee-gui/src/rune_ui.rs` 作为纯 Rune 视图层。大文件被拆为“逻辑 + 视图”，比原来近 4000 行的 egui 单文件更容易按功能定位。
  - 仅使用 `rune` facade 的 core 组件；没有引入 `rune-kit`，因此复选框、分段选择、步进按钮、卡片等由本应用自己组合，不把另一套未经验证的组件库风险叠加进来。
  - `rfd` 仍用于系统文件夹选择对话框；它是原生文件对话框库，不是 egui 的一部分。

## 4. 验证证据

### 4.1 编译与测试

```powershell
cargo build --offline -p imee-ai-host -p imee-gui
cargo test --offline -p imee-ai-host
```

- 两个 Rune 二进制从官方 git 锁定的源码构建成功；最终增量构建重链约 9.2 秒。
- `imee-ai-host` **17/17** 单元测试通过，包括文本/视觉多模态请求序列化、本地模拟 HTTP 流、剪贴板 DIB、PNG、原生写入等。
- `cargo fmt --all` 通过；`git diff --check` 无空白错误。
- 本次没有做 release/LTO 构建、完整设置 GUI 业务集成测试、真实 Rune IME 长句测试或全新空 Cargo 缓存冷构建的严格计时；下面的时间都应读作本机 debug 实验观测。

### 4.2 Rune 的“零窗口”UI 验证闭环

设置页逐个无窗口渲染：

```powershell
$env:IMEE_HOME = "$PWD\target\tmp\rune-gui-finalqa"   # 隔离配置，不写正式用户设置
.\target\debug\imee.exe --snap target\tmp\general.png --size 1100x720 --scale 1 --page general
```

| 页面 | 结果 | 观测墙钟（debug） |
| --- | --- | --- |
| 通用设置 | 退出 0，PNG/中文/布局正常 | 新进程首次约 2.04 s |
| 万象词库 / 方案与菜单 / 外观与交互 / 语音输入 / AI 输入 / 运行诊断 | 全部退出 0，七页均成功产出 PNG | 每进程约 0.62–0.70 s |

再用纯数据脚本测试真实交互，而不是只看静态图：

```powershell
# 从通用设置启动，点击导航键 nav-06，渲染 40 帧并同时导出元素树
.\target\debug\imee.exe --size 1100x720 --scale 1 --page general `
  --script target\tmp\rune-script-nav.json --frames 40 `
  --snap target\tmp\scripted.png --tree target\tmp\scripted-tree.json
```

- 最终截图确实从“通用设置”切到了“AI 输入”，树文件可机器检查。
- 另一个脚本依次点击 `ai-temp-up` 两次和 `ai-provider-remote`，运行后隔离目录的 `settings.json` 真正变为 `provider=openai, temperature=0.45`，截图显示远程 API 表单与“OpenAI 兼容官方 API”选中态。
- 该 40 帧脚本（含点击、切页、重绘、PNG、JSON 树）整进程墙钟 **0.94 s**；Rune 自报 GPU 初始化 132.8 ms、首帧 166.5 ms、其余帧 CPU p50 3.9 ms、p95 34.96 ms（debug）。这是框架诊断值，不是 release 性能基准。
- AI host 的干净初始界面 headless PNG 一次成功，冷进程约 2.2 s；输出是 1580×1240 的真实 Rune 像素，而不是拼接的旧截图。

这正击中了之前的痛点：egui 时代需要“启动/恢复窗口 → 操作真实焦点/鼠标 → 等渲染 → 截图 → 肉眼看图/猜 AI 是否已完成”；Rune 把绝大多数 UI 回归变成**一个退出码 + 一张可 diff 的 PNG + 一棵可查询的树 + 脚本后的持久状态**，且完全可以在隔离 home 中跑，不抢用户桌面。虚拟时钟还能明确等待 40 帧或某个 mark，不存在“结果还没出来就截了上一帧”的竞态。

### 4.3 实际桌面窗口没有被 headless 结论替代

对最终 Rune AI host 的 Win32 实测：

- 窗口类 `RuneWindow`；普通态 `visible=True, topmost=False, toolwindow=False, appwindow=True`，样式含 `caption/thickframe/minbox/maxbox/sysmenu`，前景正常。
- 无 `--show` 预热时窗口不可见但心跳持续推进；热键后显示并取得前台；隐藏再呼出约 100 ms 内可见且在前台。
- 最小化后 `iconic=True`，6.5 秒内健康序号从 42 增到 64，心跳年龄约 143 ms；热键从最小化恢复为 `iconic=False` 且取得前台。
- 标题栏关闭走 WM_CLOSE 后窗口隐藏、进程仍存活；重开仍是同一窗口和几何位置。
- **发现的真实问题**：Rune 自带的 focus 路径主要依赖 `AllowSetForegroundWindow+SetForegroundWindow`，而且对最小化窗口直接跳过。开始 Rune 版时热键只能把窗口变可见/恢复，不能可靠置前。我们在 AI host 内补了 `EnumWindows` 找自身 HWND、`ShowWindow(SW_RESTORE)`、`AttachThreadInput` 后置前/聚焦的 Windows 专属桥；这也说明“Rune 能画普通窗口”和“托盘常驻应用的热键激活体验与 egui 一样可靠”不是同一件事，必须实机测。

## 5. 诚实的功能边界

### AI host

- 视图、布局、按钮、文本编辑、动作画面、流式预览轮询已转到 Rune；业务/provider 逻辑复用。
- **没有在 Rune 版上重新用真实 LM Studio 模型完成端到端流式写作、真实语音口述写入、真实图片剪贴板粘贴/上屏。** 对应纯逻辑/协议单测通过，但替代 UI 框架后的完整人工验收仍需做。
- 控件观感延续原来深色琥珀主题，字号/留白用 Rune 排版重建，不是逐像素相同。

### 设置 GUI

这是一个可用、可继续迭代的 Rune 移植，不是与旧 egui 3979 行逐控件完全等价：

| 页面 | Rune 版已可用 | 相对旧版未搬完/不同之处 |
| --- | --- | --- |
| 通用设置 | CapsLock 开关、保存/广播/重新部署、快捷键总览、唤醒服务、启动 AI、状态提示 | 核心已对齐 |
| 万象词库 | 路径编辑/系统文件夹选择、来源检查摘要、部署、引擎启停、TSF 注册、最近部署报告、官方版本列表/检查/下载安装入口、GitHub PAT 保存/校验/删除 | 官方“基础方案”目前只显示推导值，没有旧版完整方案选择器/专门应用方案按钮；来源错误/警告详情做了摘要化 |
| 方案与菜单 | 实时模型方案选择、各开关具体状态点击并写回、方案启用切换、保存并部署、快捷键说明 | 无旧版离线样式预览动画/逐项菜单外观动画细节 |
| 外观与交互 | 三套配色卡片、应用外观、候选大小 5% 步进调节、注释开关、字体过滤与选择、默认恢复、实时配色/字号预览 | 没有旧版第三方字体文件导入复制流程；预览用 Rune 界面字体示意，未真正把所选自定义字体加载进 Rune 预览；系统字体列表只展示前 14 个匹配项 |
| 语音输入 | 启用开关、引擎选择、模型状态/目录、下载、唤醒服务、麦克风测试、语言提示、ITN、推理线程步进 | 没有旧版快捷键录制器（只显示当前配置值），没有全套数值滑块（软/硬停顿、最长音频、RMS、设备选择等由配置文件保持，Rune 页未逐项提供） |
| AI 输入 | 启用/回退捕获开关、供应商切换、本地/远程 URL/模型可编辑、API Key 加密保存/删除、温度与最大 Token 步进、启动面板 | 没有旧版快捷键录制 UI、模型列表自动发现等高级交互；供应商设置需点“保存”落盘，部分 UI 配置在隔离环境验证 |
| 运行诊断 | TSF/引擎状态、启动/停止/刷新、路径/运行库/最近部署摘要、复制诊断文本 | 信息做了精简，不包含旧版所有底层诊断字段的完整可视化 |

因此“彻底替代 egui”在当前分支的准确含义是：**两个 UI 二进制的运行时和源码依赖已彻底换成 Rune，并在 Rune 上重建了可用界面与主要交互；旧版全部细节的 100% 功能对齐尚未完成。**

## 6. 开发效率：体感与可解释的原因

### 6.1 Rune 明显更快的地方

1. **反馈周期数量级缩短。** 过去一次 UI 小改需要编译链接桌面程序、启动窗口、等真实 GPU/字体/配置、截图；Rune headless 单页 0.7 秒量级，一次脚本点击+状态写回+40 帧+PNG+树不到 1 秒。开发小功能时省下的是“每次确认”的固定成本。
2. **测试不再依赖前台桌面状态。** headless 没窗口，不会出现截图截到旧画面、AI 流式输出未完成、另一个置顶窗口遮住或焦点被抢。测试隔离 home 也不会动正式 `%LOCALAPPDATA%\Imee`。
3. **保留式视图强迫状态边界清晰。** `fn view(&S, &mut Cx) -> El` 是纯视图，mutations 在 handlers/poll；每个可交互节点有稳定 key，树可查询，适合自动化。继续维护时比继续往单个 egui 大函数里塞闭包更可控。
4. **原生排版/字体开箱即用。** 本机中文在 Rune 默认的微软雅黑回退、加权、基线、卡片/圆角/抗锯齿上都清晰；没有为截图额外安装字体或拼 bitmap。Rune 自带的调试输出（节点数、glyph、实例、帧 CPU）也直接可见。
5. **代码组织更愿意拆模块。** 设置逻辑与 Rune 视图分开；AI 的窗口桥、输入路由与 provider/捕获逻辑职责更清楚。调试时按 key/场景定位比按像素猜控件位置更稳定。

### 6.2 Rune 仍然更慢、更费力的地方

1. **迁移不是“换个渲染器”。** egui 是立即模式，业务状态/线程/UI 全夹在绘制代码中；Rune 是状态 + 声明式树 + 排队闭包。旧设置页 3979 行里大量 UI 需要重写，复用业务逻辑还要处理 `String` 与 Rune `TextEdit` 的桥接。真正耗时的是控件、键盘、表单、文件对话框、后台任务完成后的同步，而不是把 `ui.label` 换成 `text()`。
2. **生态年轻、文档漂移。** 上游没有 release，README/旧调研对文本栈、窗口后端的部分描述落后于源码；API 名、字段、时机必须以钉住 rev 的源码为准。泛型 `.key`、`.on_change`、`App::on_close_request` 返回 `Defer`、`AppSpec::poll` 这类细节第一次写几乎必然要编译几轮。
3. **core 不是 egui-kit。** Rune 的 `El` 核心很强，但旧 egui 现成的 `Slider`、`ComboBox`、富文本 `RichText` 组合没有同名直接替代；`rune-kit` 有更全控件，本次未采用，于是设置页里的滑块先做成了加减步进、字体下拉做成过滤按钮。要做成精致的高频拖拽 Slider/虚拟化下拉，需要更多组件层工作。
4. **上游调试构建更重。** 本机 AI host debug 可执行文件从 egui 版约 39.9 MB 增到 Rune 版约 115.1 MB；首次 Rune 测试链接约 3 分 14 秒、设置程序首次链接约 2 分 17 秒（均有增量/缓存条件影响），而后续重链可降至数秒到三十秒量级。debug 体积不能代表 release（Rune 开启 devtools/headless/embedded fonts 等，release 应裁剪特性），但 CI 冷构建、链接内存和分发体积必须另行测。
5. **OS 集成仍需少量平台专属工作。** 这次热键置前/最小化恢复就是具体例子。Rune 的自绘窗口和核心输入/渲染能力并不自动覆盖托盘常驻、无激活激活、后台心跳语义；这些部分最后仍是 Win32 探针抓出并修复。

## 7. 建议

1. **保留 `main` 的 egui 稳定线，保留 `feat/rune-ui` 为限时实验分支。** 不要因为 headless 截图快就在未补齐功能前直接发布替换。
2. **把 Rune 的 headless 测试方式沉淀下来，哪怕最终不换 UI 框架。** 新业务视图先写可脚本驱动的状态、关键节点 key、隔离 home、稳定树/截图检查点；这比多截几张桌面图更有价值。
3. 如果继续 Rune 分支，优先顺序：
   - 补齐设置页的快捷键录制、候选字体真实加载/导入、完整语音数值项和方案选择；补相应 headless 交互测试进 CI。
   - 在 Rune 版 AI 面板真实跑通 LM Studio 流式写作、语音上屏、图片粘贴；验证微软拼音/搜狗在 Rune `TextEdit` 中的组合、候选定位、Ctrl+Enter 不误触。
   - 测 release 构建时间、二进增量、空闲/运行内存、DX12/WARP/RDP、多显示器 DPI、高对比度与 Narrator；建立升级 rev 的回归门槛。
   - 把这次热键/窗口激活补丁做成有单元/集成测试的窄适配层，不散落在业务代码。
4. **现在如何回答“开发效率有没有变快”：** 对于可 headless 的 UI 开发、修样式和验证状态，**明显更快、更可重复**；对于从零补齐一整套成熟桌面控件与生产特性，Rune 仍需要更多自研/组件层投入。它值得继续试用，但本次证据支持“更先进的 agent 开发闭环”，还不足以支持“立刻无条件废弃成熟的 egui 发布线”。

## 8. 复现实验的关键入口

- Rune 设置视图：`crates/imee-gui/src/rune_ui.rs`
- 复用并保留的设置业务：`crates/imee-gui/src/main.rs`
- Rune AI 面板：`crates/imee-ai-host/src/main.rs`
- 全局热键 wake：`crates/imee-ai-host/src/hotkeys.rs`
- 版本锁定：根 `Cargo.toml` 与 `Cargo.lock`
- 图像证据：`assets/rune-settings-general.png`、`assets/rune-ai-panel.png`

所有运行截图/脚本都使用本机隔离 `IMEE_HOME` 或 Rune 的 offscreen 模式；未改动用户正式设置、词库或已安装输入法。

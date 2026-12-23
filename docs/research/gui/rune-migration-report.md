# Rune 对齐 egui：Imee 设置与 AI 面板交付报告

> 日期：2026-12-23（Asia/Shanghai）
>
> 分支：`feat/rune-ui`（已推送；`main` 保留成熟的 egui 发布线）
> 基线：`main` / `0c20ec8`；对齐参照是 `main` 的 egui 设置 GUI 与 egui AI host（`0c20ec8`），最终实现以该基线的交互/持久化语义为准。

## 1. 结论

设置应用的 **7 个页面**和独立 **AI host** 已在 Rune 上恢复 egui 的交互功能：不只是初版 PoC 的静态外观。原先报告的缺口——三段快捷键录制、真实字体加载/导入、完整字体列表、数值滑块、语音全套调音、AI 自动保存与掩码凭据、方案离线预览与待应用列表、官方源版本/基础方案选择、GitHub PAT 状态、部署/检查详情、诊断与目录操作——都已实现并由可重复的 headless 测试覆盖。

同时，Rune 的验证方式已沉淀为仓库里的普通 `cargo test`：不需要启动桌面、抢焦点、等 GPU 截图或用肉眼判断 UI 是否工作。测试直接运行生产视图和事件处理器，合成真实指针/键盘事件，再断言内存状态、磁盘设置、安全模型及无障碍树。

这不是“两个实现逐像素相同”的声明。功能对齐范围、验证证据与仍需真人/发布环境验收的边界在 §6、§7 单独列明。

![Rune 实际绘制的语音设置：快捷键录制入口、引擎、模型目录、完整调音滑块](assets/rune-voice-controls.png)

![Rune 实际绘制的 AI 设置：两条快捷键、供应商/模型自动保存、凭据与滑块](assets/rune-ai-controls.png)

以上是最终 debug 二进制在隔离 `IMEE_HOME` 下用 Rune `--script` 点击导航、渲染后导出的真实 PNG（1100×900），不是对照 egui 拼接截图。

## 2. 版本与构建

```toml
# workspace Cargo.toml — anomalyco/rune，不是 crates.io 的 rune 脚本语言
rune = { git = "https://github.com/anomalyco/rune", rev = "080b6271e3f0d3e15b2d7c0a718265217a6a8084" }
```

- `imee-gui`、`imee-ai-host` 及锁定文件已无 eframe/egui/egui-winit/egui_glow/winit 依赖；Rune 代码直接使用 pinned `rune` facade 的 core 组件，没有引入 `rune-kit` 或额外 UI 依赖。
- `rfd` 继续只负责原生文件/文件夹选择。候选窗、托盘、语音胶囊保持原生 Win32/GDI，不在本次 UI 框架替换范围。
- 最终本地验证：`cargo fmt --all`、`cargo build --offline -p imee-ai-host -p imee-gui` 成功；两个测试目标共 **32 项通过**（设置 11、AI host 21）。随后已构建可安装的 `0.14.3-rune.1` release 预览并做原生窗口冒烟，产物大小、校验值和体验说明见 [Rune Preview](../../RUNE-PREVIEW.md)；性能数字仍只作本机观测，不是跨机基准。

## 3. 已推送的小步提交

| 提交 | 内容 |
| --- | --- |
| `39e08fa` | 初始 Rune 替换：两套 UI 运行在 Rune，保留业务/provider 代码；附早期体验报告。 |
| `d45b308` | 引入 `App::new_for(AppPaths)` 注入隔离 home 的 headless 测试；真实系统/私有字体加载、完整过滤选择器、第三方字体导入、配色/缩放/注释/真实字体预览。 |
| `4923bd3` | AI host 修复：poll 对原生编辑/设置刷新正确返回 dirty；隐藏/最小化/遮挡时撤回 sink 焦点；收紧外部唤醒采纳；Enter 自动重复防重入；Ctrl+V / Ctrl+Shift+V 边沿触发且不重复附图；保留 Alt+Enter 确认。 |
| `a65844d` | 语音、AI、外观可拖动且键盘/AT 可操作的 Rune 滑块；完整语音参数、模型目录/默认目录/浏览、麦克风；AI 字段即时保存、口令掩码、保存/删除语义；三条快捷键录制器；7 项新增交互测试。 |
| `bcfda06` | 词库/官方源/PAT 完整控制与详情卡；YAML 驱动离线菜单预览、组件方案、排序/移除/待应用状态；详细诊断与 Explorer/TSF 操作；三态引擎页眉、按 egui 语义显示 toast；4 项新增测试。 |

最终报告与小幅外观清理随后单独提交，不把文档混入功能提交。

## 4. 功能对齐清单

### 4.1 全局与通用设置

- 三态页眉：在线绿、未就绪琥珀、未启动灰；引擎侧栏状态保持。
- 保留 egui 行为边界：撤回 Rune 初版额外的 Ctrl+1..7 切页、无对应主题控件；toast 仅在原版显示它的页面出现。
- CapsLock 开关写设置、广播、重新部署；快捷键总览、唤醒语音、显示 AI、AI 状态与任务标签。

### 4.2 万象词库与官方源

- 路径实时编辑/重新检测/文件夹选择（保持 egui 的父目录起点与 toast 清理）；手动/自动来源提示。
- 有效来源详情：已识别徽标、kind/edition、方案数、词典/Lua/语法模型 KPI、方案 chips、原生 Rime/递归 include/Lua/语法模型兼容性、逐条警告、词库保护说明。
- 错误、空目录首次安装、没有记录等专用状态卡；部署按钮只在来源有效且不忙时可用，文案随忙碌切换。
- 成功部署卡：耗时、librime 版本、真实试打候选 chip、Lua 状态、镜像复用/硬链接/复制统计、实时菜单入口提示。
- 官方更新：12 个发行版详情、基础方案全部选项、小鹤 `flypy` 显示映射；`scheme_touched` 保护手动方案，切换发行版不误清错误。默认托管目录、检查版本、下载/安装、仅应用基础方案（含已安装/未安装标签）全部可达；保留 SHA/语法模型/已安装行、方案不匹配提示、更新可用原因或已是最新、官方源错误、任务状态。
- GitHub PAT：掩码输入、Enter 提交、未保存/验证中/失败/已启用状态、仅保存后出现重新验证/删除、非空且空闲才可保存、内联成功红绿状态、配额/DPAPI/权限说明与令牌管理链接。业务仍复用原 `github_auth`。

### 4.3 方案与菜单

- 无目录时显示原版错误卡；有目录时未连引擎先按 `preview_menu` 的同一规则生成样式预览：启用列表首方案、开关标签/默认 reset/快捷键、方案行、开关 id/快捷键、页脚与离线提示。
- 离线开关只展示，不发送动作；实时模型仍然点击非当前状态才发送 `SetSwitch`。
- 列表包含所有组件方案；显示主/组件角色、名称/ID、开关数、编译来源；本地启用/上移/移除，等待应用标记，部署按钮需非空且空闲。只有应用部署时才写回，不在每次点击时偷偷持久化。

### 4.4 外观与交互

- 三套配色卡保留；候选大小是真正可拖动/键盘步进/可取消的 Rune slider，范围 80%–140%、步进 5%。
- 预览跟随所选配色、缩放、注释开关；初始四候选、高亮首候选、实际字体族。系统字体通过 `Family::try_intern` 使用；导入私有字体通过 `Tx::add_font` 真实加载，错误/缺失文件有琥珀回退说明。
- 字体选择器默认收起、可展开并过滤全部已安装字体（不再截断前 14 个）；恢复默认项、当前私有字体标记；导入按钮复制到安装目录并即时选中、广播。另保留菜单快捷键提示。

### 4.5 语音输入

- 启用、全局快捷键录制器（按钮显示实时配置；录制提示、Esc 取消、归一化保存/广播）。
- 引擎自动/流式/SenseVoice、实际引擎说明、唤醒服务（忙禁用）、模型目录实时写入当前实际引擎字段、默认值恢复、原生目录选择。
- 模型下载按引擎显示原版约 128/155 MiB 文案；麦克风测试仅启用且模型就绪且空闲时可用；模型状态卡显示真实 `status.message`、模型大小、词表、双引擎链路说明、任务与测试结果。
- 识别语言、ITN；CPU 线程 1–16；等待开口 4–60 秒；软停顿 200–3000 ms；硬停顿 500–5000 ms（软停顿变化时保持至少 +250 ms）；单段上限 20–300 秒；RMS 0.002–0.08 **对数滑块**，步进 0.001；麦克风设备名去空白、空值存 `None`。全部变更即时保存/广播。

### 4.6 AI 输入设置

- 两条独立快捷键录制器；启用、兼容捕获、说明与安全文案、启动面板/唤醒语音。
- 供应商/路由及本地与远程分支完整字段；URL/模型/API Key 标签、示例、指引、即时自动保存。
- API Key 使用 Rune `TextEdit::secure()`：输入掩码、a11y 不暴露明文、不写设置；DPAPI 保存成功后清空但保留安全模式，删除按钮仅已保存时出现。错误/成功内联状态与 egui 一致。
- 温度 0.0–1.2、步进 0.01；最大 Token 256–8192、步进 256；两者可拖动/键盘调整。恢复“统一入口与明确动作”动态说明卡与原状态条。

### 4.7 运行诊断

- 引擎启动/停止/刷新按 egui 条件禁用；任务就地显示；在线 pid/ready 与离线说明。
- 配置/来源/运行库/共享数据；运行库失败为红色错误。最近部署显示耗时、方案、真实试打、选项组数、Lua、逐条警告/错误、日志文件提示；无记录专用文案。
- TSF 独立卡片、HKCU 状态和安装脚本说明、按用户注册；打开配置/日志/万象源目录三个 Explorer 操作。撤回 Rune 初版额外的“复制诊断摘要”。

### 4.8 AI host

- 原有全部控件与业务动作保留：隐藏、重读选区、图片粘贴/缩略附件/移除、上下文/指令编辑、9 个明确动作 + 自定义、停止、复制/替换/插入/插入到光标后/重新生成、返回修改、复制部分结果。
- 按键路由恢复边沿语义，避免按住 Ctrl+V 重复附图；普通 Ctrl+V 有文本时让 Rune 编辑器处理；强制 Ctrl+Shift+V 才在图文并存时优先图片。Enter 确认只在 Done；Alt+Enter 仍确认；长按 Enter/Ctrl+Enter 不重复确认或重启；Ctrl+Enter 运行中只取消一次，确保“停止生成”仍然是停止。这是对 egui 原实现自动重复边界的有意加固。
- 原生 sink 的 Applied 与设置热刷新返回 dirty，保证隐藏/后台变更真正重绘；`Tx::window_visible()` 控制是否接受原生写入；隐藏请求后的短暂自身前台状态不会把逻辑 visibility 翻回。
- 原生 Win32 恢复/置前桥保留，用于 Rune `focus` 不稳定及最小化情形。

## 5. Agent 测试闭环：已提交、可直接复用

### 5.1 进程内 headless Runtime（推荐）

```powershell
cargo test --offline -p imee-gui -p imee-ai-host
cargo test --offline -p imee-gui rune_headless_tests -- --nocapture
```

- 设置测试通过 `App::new_for(AppPaths::new(tempdir))` 使用独立 home、设置、DPAPI 文件与命名管道；`App::new(spec).init(move || state).headless_runtime(...)` 运行生产 `view`、`rune_poll`、`on_key_capture`、`on_key_up_capture`。不读取/写入正式 `%LOCALAPPDATA%\Imee`，不启动真实部署或网络下载。
- 普通 `rt.find("key")` 可测布局是否存在；`presented()` 得几何；`pointer_move/down/up`、`rt.key`、`rt.key_up`、`rt.paste`、`rt.click` 产生真实 Rune 输入；`rt.state` 与临时 home 的 `settings.json` 用于断言结果；`rt.accessibility_json()` 用于 UI 文案/掩码检查。
- 测试视口高 2600 pt，专门让整套长页面控件无需滚动就逐个输入；这是测试操作便利，不声称生产窗口无需滚动。
- 当前覆盖：七页与导航、真实系统字体加载/过滤/私有文件注册与回退；滑块指针跳转/拖动/Esc 取消/方向键步进/边界；真实 `TextEdit` 输入同步/持久化；AI 安全凭据保存删除；全部语音滑块与耦合约束；三条热键录制防重复；菜单离线 YAML 预览/组件/排序/待应用不落盘；官方源选择与手动方案保护；词库完整成功卡/诊断失败卡与 TSF 控件；AI 文本/视觉请求、DIB/PNG、原生编辑、按键边沿和刷新重绘。
- AI host 的纯路由测试使用合成轮廓图像/DIB，不需要碰系统剪贴板；控制台无桌面依赖。

### 5.2 Rune CLI 脚本与截图/树（黑盒）

```powershell
$env:IMEE_HOME = "$PWD\target\tmp\my-isolated-qa"
.\target\debug\imee.exe --script .\my-script.json --frames 40 --size 1100x900 --scale 1 `
  --snap .\voice.png --tree .\voice.json
```

脚本格式来自 pinned Rune tooling，可通过导航节点点击后观察真实页面/持久化：

```json
{"events":[{"t":0.10,"type":"tap","key":"nav-05","hold":0.03}]}
```

Rune tooling 还支持 `click`、`move/down/up`、`drag {"key":"scale-slider","dx":...}`、`type {"text":"..."}`、`key {"name":"Enter","cmd":true}` 与 `focus_key`；`type` 写到当前焦点，须先 tap 输入框或 `focus_key`。本轮用它导出了本报告的语音、AI、诊断真实 PNG；所有脚本均退出 0。旧的 `ai-temp-up` 临时脚本已被真实滑块上的新键取代，不应继续引用。

### 5.3 原生 Windows 冒烟（不能由 headless 替代）

最终重编的 `imee-ai-host.exe` 用隔离 home、`--show` 启动后由 Win32 探针观察：

- 类 `RuneWindow`，标题 `Imee AI`；`visible=True foreground=True`，普通非置顶窗口（`topmost=False toolwindow=False appwindow=True`，caption/thickframe/minbox/maxbox/sysmenu 均存在），外框 `(38,38)-(1245,1024)`。
- 发 `WM_CLOSE` 后同一进程存活，同一 HWND `visible=False foreground=False`。
- 再向隐藏热键线程发送打开消息后，同一 HWND `visible=True foreground=True`；进程存活并持续写健康文件；测试结束只终止本轮创建的自有 PID。
- 这证明新 dirty/visibility/边沿改动没有破坏 Rune 原生窗口隐藏、热键重现和心跳。

## 6. 对齐边界（诚实声明）

1. **功能行为对齐，不是像素级复刻。** Rune 的字体回退、圆角、间距、自绘控件和滚动容器与 egui 不同；长下拉用可折叠/过滤的 Rune 列表、枚举用分段按钮，保留选项/行为但不追求逐控件相同绘制。截图是 Rune 真实渲染，不是 egui 对照图。
2. **真实服务未在 Rune UI 上全链路人工验收。** 自动化真实执行了：本地构建/无窗口渲染/状态持久化/DPAPI/字体/按键/原生窗口生命周期；没有替用户实际下载 100+ MiB 模型、调用真实远程或 LM Studio 模型生成、用麦克风说话上屏、在真实 TSF 文档里插入 AI 结果或实战粘贴系统剪贴板图片。这些底层协议/逻辑已有原仓库单测，但替换 UI 后的最终端到端仍需在有人、有模型、有目标应用的环境做一次验收。
3. **Rune 上游仍年轻且钉住 git rev。** 本次按源码实现并回归锁定 rev；未来更新 Rune 可能改变 API/字体/焦点/无障碍行为。已完成 thin-LTO 的 release 预览构建（设置 43.93 MiB、AI host 44.76 MiB、包 56.7 MiB）和原生窗口冒烟，但未做冷缓存 CI 时间、RDP/WARP、多显示器混合 DPI、高对比度/Narrator 的完整发布验证。
4. **保留 `main` 的 egui 稳定线。** `feat/rune-ui` 已具备完整功能对齐的替换候选；是否合并/发布应另行决定，不能把测试通过等同于可以删除回滚路径。

## 7. 关键入口

- 设置视图、控件、headless 测试：`crates/imee-gui/src/rune_ui.rs`
- 设置业务/配置/平台调用与可注入构造：`crates/imee-gui/src/main.rs`
- Rune AI host、路由与测试：`crates/imee-ai-host/src/main.rs`、`src/hotkeys.rs`
- 版本锁：根 `Cargo.toml`、`Cargo.lock`
- 最新截图：`assets/rune-voice-controls.png`、`assets/rune-ai-controls.png`、`assets/rune-library-parity.png`、`assets/rune-diagnostics-parity.png`；`rune-settings-general.png` 与 `rune-ai-panel.png` 是早期 PoC 证据，保留作历史对照。

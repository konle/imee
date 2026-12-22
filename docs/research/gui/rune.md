# Rune（anomalyco/rune）GUI 选型调研

- 调研对象：**`anomalyco/rune`** —— 2026 年新出现的原生 GPU 渲染 Rust UI 框架（https://github.com/anomalyco/rune）。
- 调研日期：**2026-12-22（Asia/Shanghai）**。以下所有 URL 的访问日期均为 2026-12-22，除非另有说明；GitHub 元数据抓取时间约 22:30–22:35 CST。
- 委托任务：`task-2`（Rune 深度调研）。本文只做调研，**未修改应用代码、未 cargo build、未污染 `target`**。
- 证据标记：**【已核实】**= 本轮直接抓取的一手源码/清单/API/页面中看到；**【官方声明】**= 项目 README/文档/自测口径，未经独立验证；**【推断】**= 基于已核实事实的工程判断；**【未核实】**= 本轮没查完或配额/条件受限。

> 取证方式：`raw.githubusercontent.com` 的 `dev`/`main` 分支原文（两者当前同一内容）、codeload 下载 `dev` 源码 tarball（约 122.6 MB，解压到系统临时目录只读检索：`crates/`、`examples/`、`ARCHITECTURE.md`、`CHANGELOG.md`、`Cargo.lock`、`THIRD_PARTY_NOTICES.md` 等）、crates.io API、GitHub REST core API（抓完仓库元数据与 #5049/#5050 后**全队共享配额耗尽，返回 403**）、GitHub Search API（独立配额，用于 issue 标题/状态）、HN Algolia API、github.com HTML。
>
> 因此：**#9281、#8144、#11623、#8958 等只核实到标题/状态/日期，未读到正文与修复 commit**；仓库 tags/releases 未逐页枚举（CHANGELOG 自述“no releases yet”）。

---

## 0. 结论摘要（先看这里）

| 问题 | 结论 |
|---|---|
| 替换 Imee 的 egui 表面？ | **仅观察，当前不推荐替换**。设置页理论组件覆盖度高，但项目仅 2 个月大、无任何 release、只能钉 git rev、API/文档两天一改；AI 面板需要的自定义 `WM_COPYDATA`/图片粘贴等集成未见官方支持；候选窗/语音浮窗**明确不推荐**。若团队想验证，只批准 **1–2 周、单人、只读子页**的限时 PoC。 |
| 对 Imee 三表面分别 | 设置页：**可做限时 PoC，不建议直接替换**；AI 面板：**不推荐**（多行编辑/IME 纸面强，但图片粘贴、原生消息、后台 HTTP/HTTP 集成未核实，重写成本高）；候选窗/菜单/托盘/语音浮窗：**不推荐**，继续原生 Win32+GDI。 |
| 最大优势 | 组件库 `rune-kit` 覆盖表单/文本/弹层/表格/Markdown/Diff 等约 50–60 个控件（README 清点），`TextEdit` 原生多行/富文本/IME/HTML 剪贴板，Windows 有 IMM32 输入法桥与 UIA 无障碍桥，且**自带 headless 渲染/元素树/脚本输入**，非常适合让 agent 做回归验证。 |
| 最大风险 | ① **成熟度**：2026-10-22 创建，CHANGELOG 8,040 行/2,530 条变更无一个版本；crates.io 上 `rune-ui` 全系仍是 404；② **维护模式**：README 明确“不接受 PR”，agent 维护、issue 驱动，第三方只能提 issue 或 fork；③ **Windows 输入/无障碍仍在每天修 bug**：#5049/#5050（Windows 中文/日文/韩文 IME，12-09 当天修）、#11623（UIA 分词，12-22 仍 open）、#9281（Windows 1x 下 msyh.ttc 中文竖笔不匀，12-17 关）；④ **依赖面巨大**：`crates/` 有 10,892 个 `.rs`、约 483.6 万行（含测试/生成代码），无 release 可审计；⑤ 文档明显漂移（README/ARCHITECTURE 仍写 Parley、wgpu、winit，代码已换成自研 `rune-font`、直连 DX12/Metal/Vulkan、第一方 `rune-window`）。 |
| 热度怎么来的 | 13.9k stars 主要与 **anomalyco 的 OpenCode（同组织，235,274 stars）生态导流**、2026-11-06 HN 首页帖（179 points / 132 comments）及“agent 自维护框架”话题度相关；**未见独立第三方生产采用证据**。这是【推断】，不能把 star 数当生产成熟度。 |
| 重新评估触发条件 | ① crates.io 正式出现 `rune-ui` 系列且不再是 `0.0.0-dev.N`，或有 tagged release + 稳定策略；② 连续 1–2 个季度 Windows IME（微软拼音/搜狗/微信输入法）+ Narrator/NVDA 无新开高优 bug；③ 出现 OpenCode 之外的可核实第三方生产应用；④ Imee 确有 egui 无法满足的硬需求且 Rune 给出官方迁移/支持通道。 |

---

## 1. 同名澄清与 crates.io 状态（先避免选错 crate）

**【已核实】**

- 本文的 Rune 指 **anomalyco/rune**：README 第一句为 *“A native GPU-rendered Rust UI framework for macOS, Windows, Linux, iOS, Android and the web, with its own renderer, text, layout and springs.”*（https://github.com/anomalyco/rune/blob/dev/README.md）。
- **不是** `rune-rs/rune`（Rust 嵌入式脚本语言，crates.io 上的 `rune` / `rune-cli`），也**不是**旧的 `dwuggh/rune-gui`、`runebender` 等任何同名项目。
- crates.io（API `https://crates.io/api/v1/crates/<name>`，2026-12-22）：
  - `rune` = **0.14.2**，描述 “The Rune Language, an embeddable dynamic programming language for Rust.”，仓库 `rune-rs/rune`，最后更新 2026-05-22，下载 211,130。**与本项目无关**；若写 `rune = "0.14"` 会拉错成脚本语言。
  - `rune-cli` = **0.14.2**（rune-rs/rune 的解释器，非本项目的 `rune new/dev/bundle` 工具）。
  - **全部 404**：`rune-ui`、`rune-ui-kit`、`rune-ui-headless`、`rune-ui-register`、`rune-kit`、`rune_kit`、`rune-headless`、`rune_headless`、`rune-register`、`rune_register`、`rune-highlights`、`rune-mermaid`。crates.io 搜索 `rune-ui` 仅 1 条无关结果 `create-rune-app`；搜 `anomalyco` 只有 `opentui*`。

**【已核实】README 的说法与现状的差距**

- README「Development builds on crates.io」称维护者用 `scripts/publish-crates.sh` 以 `rune-ui` 名义发布 30 个 crate 的 `0.0.0-dev.N` 快照（`[lib] name = "rune"`、18 个 `rune-ui-*` 内部 crate、5 个 vendored fork、6 个公开 companion：`rune_register`/`rune_highlights`/`rune_headless`/`rune_mermaid`/`rune_kit_core`/`rune_kit`）。
- **截至 2026-12-22 22:40 CST，crates.io 上没有任何 `rune-ui*` 或 `rune_kit*` 包**；`rune-kit/README.md` 的 “Pre-1.0 posture” 也写的是同一套**计划/命名**，不是已可安装的事实。
- 因此目前唯一受支持的接入方式是 README 的 git rev 依赖：
  ```toml
  [dependencies]
  rune = { git = "https://github.com/anomalyco/rune", rev = "<dev rev>" }
  ```
  README 称 `dev` 永不 force-push（“`dev` is never rewritten”），要求所有 Rune 依赖/`[patch.crates-io]` 使用同一 URL 与同一 rev，并可用 `scripts/check_rune_pins.py`/`rune check` 校验。

> 结论：**“crates.io 发布”目前只是文档中的发布流程/计划**，判断成熟度时不能计入；供应链安全审查、离线构建、可复现构建都要按“git 依赖 + 巨大 workspace”对待。

---

## 2. 项目真实成熟度

### 2.1 仓库元数据【已核实】

来源：`GET https://api.github.com/repos/anomalyco/rune`（22:30 CST 左右）+ github.com HTML。

| 字段 | 值 |
|---|---|
| full_name | `anomalyco/rune`，描述 “Rune: Native UI framework” |
| created_at | **2026-10-22T05:51:40Z**（至调研日 **约 2 个月**） |
| pushed_at | **2026-12-22T14:30:54Z**（当天仍在高强度推送） |
| default_branch | **`dev`**（`main` 当前与其内容相同；README 要求钉 `dev` 的 rev） |
| stars / forks / open issues | **13,902**（HTML 稍后为 13,906）/ **618** / **240**（API `open_issues_count` 含 PR 与否未细分；Search `is:issue` 口径另计） |
| watchers / subscribers | 35（subscribers_count）— 相对 1.39 万 star 极低，更像“收藏/围观”而非深度跟踪 |
| license | MIT（API SPDX `MIT`） |
| language / size | Rust；`size` 344,291 KB（约 336 MB 仓库历史） |
| archived / disabled / discussions | 均否/无 |

### 2.2 版本与发布节奏【已核实】

- **没有任何 release / 版本 tag 可引用**：`CHANGELOG.md` 开头原文：*“Rune has no releases yet; consumers pin `dev` revs.”*；全文件只有一个 `## dev` 段（无 `## 0.x`、无日期版本）。
- `CHANGELOG.md` 体量：**1,275,307 字节、8,040 行、2,530 条顶层 `- ` 条目**（本次实测）。条目以“会改变应用输出而不改代码”的行为变更为主，附 rev/issue 号；issue/PR 编号已到 **#11623（2026-12-22 当天 issue）**、changelog 中出现 **#9648** 等——**2 个月产生 1.1 万+ 编号的 issue/PR**，开发速度极高。
- crate 自身版本号仍是 `0.0.1`/`0.1.0` 占位；`rust-toolchain.toml` 钉 **Rust 1.99.1**（edition 2024）。
- **breaking 频率**：CHANGELOG 中大小写敏感统计 “breaking” 20 条、“removed/retired/dropped” 161 条；实际破坏性变更常不以 breaking 字样出现，例如：新增 `OverlayCapabilities::outside` 字段导致结构体字面量需补 `..Default::default()`；`Ime::Preedit` 增加第三个字段（分句/选区）；`rune-psychoscript`、`rune-embed`、`rune-update` 等仍在增删；功能开关/默认后端在 2 个月内从 wgpu/winit 整体迁到自研。**【推断】按周升级 `rev` 大概率要处理编译/行为变化，不能按“稳定依赖”预算维护成本。**
- 【未核实】GitHub Releases/Tags API 因共享配额耗尽未枚举；但 README + CHANGELOG + crates.io 三处一致表明“无正式版本”。crates.io 上的是 `rune-rs` 的 0.14.2，不是它。

### 2.3 维护模式与第三方采用风险【已核实 + 推断】

- README「Contributing」原文：*“We don't take pull requests. Have your agent open an issue describing the bug or idea, and our agents usually turn it around fast.”* 安全漏洞走私密渠道（`SECURITY.md`）。
- 【已核实】`AGENTS.md`、`CLAUDE.md`、`PLAN.md`、`ARCHITECTURE.md`、`REACT.md`、`ELECTRON.md`、`docs/api-index.md`（482 KB）、`docs/kit-api-index.md`（1.2 MB）等大量面向 agent 的文档；`rune-cli` 的 `rune dev` 在 Windows 上默认降级为原生 watch-and-restart（因上游 Dioxus `dx 0.7.10` 在 Windows 有已知 patch bug），macOS/Linux 才启用热补丁。
- 对第三方采用的含义【推断】：
  1. **不能上游贡献修复**：遇到 bug 只能等维护者 agent 修，或自己维护 fork（README 已提醒 `dev` 不重写，但 fork 化后每次升级要 rebase）。
  2. **无 SLA、无 LTS/backport、无版本兼容承诺**；Anomaly 公司（OpenCode 背后的公司）战略转向会直接决定项目命运，风险类似单公司开源项目。
  3. **好处**：响应确实快——#5049/#5050 都是 2026-12-09 20:24Z 提，当天 22:36Z/23:01Z 关闭（约 2–2.5 小时）；从 issue 标题看最近 48 小时仍在密集修 NVDA/UIA。对愿意钉 rev 的小团队是“可催更”，对需要稳定契约的商业桌面产品是治理风险。
  4. 项目自带 `rune-cli`（`new`/`dev`/`bundle`/`check`/`doctor`/`pins sync`）、`scripts/check_rune_pins.py`、签名/打包（Windows `.zip`/`.msix`、macOS dmg、Linux tar.gz/AppImage/deb），工程化意识强，但 `rune bundle` Windows 只有 portable dir/zip/msix，**没有 MSI**，MSIX 安装后的更新路径也仍 open（#9862，2026-12-18）——Imee 若已有自己的安装器/签名流程，需要保留原有打包。

### 2.4 热度来源与采用证据【已核实 + 推断】

- **同门生态**：`anomalyco/opencode`（“The open source coding agent”）GitHub HTML 内嵌 `stargazerCount = 235,274`；Rune 的 README 第一张演示图就是 OpenCode coding agent 会话（`demo/opencode/session-top.png`），`rune-kit` README 明确“matching the names, variants, sizes, and states of `@opencode/ui`”“themes/opencode 从 OpenCode Storybook 重新生成”。**OpenCode 的巨量用户/关注者与贡献者是 Rune 冷启动即 1.3 万 star 的最合理解释**（推断，无官方归因数据）。
- **社交热度**：HN Algolia API `query=anomalyco/rune&tags=story` → 标题 “Rune: A native GPU-rendered Rust UI framework for macOS, Windows, Linux and web”，**179 points、132 comments、2026-11-06**；另有 “OpenCode (Rune) desktop client” 2 points。179 分本身不足以解释 13.9k star，需叠加 OpenCode 生态与 X/社交传播（后者未抓取，【未核实】）。
- **实际采用**：公开可见的示例几乎全是 **first-party examples**：`examples/settings`（设置窗口演示）、`examples/kit-gallery`（组件画廊）、`examples/launcher`、`examples/electron-port`、`examples/react-port`、`examples/background`、`examples/overlay-lab` 等约 40 个示例（`examples/README.md`）；`crates/rune/README.md` 把 `settings`、`hello`、`kit-gallery` 列作 runnable apps。**未找到** 第三方生产应用清单、`awesome-rune`、或 OpenCode 之外有名有姓的采用案例；`rune-kit/README.md` 的「Third-party component libraries」一节只是邀请和 API 约定（`KitExt`、`rune-<name>` 外部子命令），没有列出任何已发布第三方库。OpenCode 桌面端是否已把 UI 迁到 Rune，本次未核实（README 只展示 demo，不构成采用声明）。

### 2.5 文档漂移（重要风险信号）【已核实】

同一 `dev` 快照内存在多处自相矛盾，说明项目在高速重构中、文档落后于代码：

| 文档说法 | 代码/清单实际 |
|---|---|
| README、`ARCHITECTURE.md`：“Parley shapes and wraps text” | `Cargo.lock` **没有 parley/swash/skrifa/rustybuzz/harfbuzz**；`crates/rune-text/Cargo.toml` 依赖自研 `rune-font`、`rune-justify`、`rune-unicode`、`rune-text-fonts/raster`。元数据仍称 “Parley” 的注释是历史残留。 |
| `ARCHITECTURE.md` §Renderer：“wgpu：D3D12 on Windows…winit event loop”；`rune-gpu/src/lib.rs` 注释仍提 “alongside wgpu's” | `rune-gpu/Cargo.toml`：**wgpu/wgpu-hal/naga 已退役**，`GpuBackend::Wgpu` 仅为兼容枚举，无 wgpu 回退；`gles/webgl/direct-vulkan/direct-dx12/wgpu-metal-fallback` 是 **deprecated no-op 别名**。`Cargo.lock` 无 wgpu/winit。 |
| `crates/rune/Cargo.toml` 注释仍写 “vendored winit”存在 | `crates/rune/src/lib.rs`：`extern crate rune_window as winit;` —— 上游 winit 已被第一方 `rune-window` 取代（`rune-host`/`rune-window/src` 中 `winit::` 是对该别名的称呼）。 |
| `ARCHITECTURE.md`：“rune-text (Parley)”“rune-register built on linkme” | 前者不成立；后者 `linkme` 未出现在 `Cargo.lock` 包列表中（未进一步核实其注册实现）。 |
| issue #5049/#5050 正文引用 `vendor/winit`、`crates/rune/src/platform/ime/windows.rs`（12-09） | 12-22 的源码树中 Windows IME 兼容层在 `crates/rune-window/src/win32/ime/`、`crates/rune-host/src/platform/ime/`，`crates/rune/src/platform/ime/` 下只剩测试文件——**12 天内目录结构已挪动**。 |

> 这些不是“致命 bug”，但意味着：**读文档不能作为选型依据，必须读 pin 住的 rev 的源码**；也意味着第三方教程/回答/示例很快过期。本次报告因此尽量引用源码路径与 Cargo 清单。

---

## 3. 架构与依赖

### 3.1 Workspace 规模与层次【已核实】

- 根 `Cargo.toml`：约 96 个 `crates/*` 成员（另含 `themes/opencode` 与 ~40 个 `examples/*`）；`crates/` 实测 **10,892 个 `.rs` 文件、约 4,835,790 行**（含大量内联测试、生成的高亮/Unicode/着色器数据；不等于核心逻辑行数，但反映依赖与编译面极大）。
- `Cargo.lock`：解析到 **318 个 package**（含全部 workspace 成员与 dev/可选依赖）；纯 `rune` 核心依赖树（`rune` 的直接 deps）有 40+ 个 `rune-*` crate + `bytemuck`、`raw-window-handle`、`libc`、`wasm-bindgen/js-sys/web-sys` 等。
- 层次（`ARCHITECTURE.md` + 各 Cargo.toml）：`rune`（facade，重导出）→ `rune-el`/`rune-runtime`/`rune-runtime-paint`/`rune-runtime-a11y`/`rune-host`/`rune-shell`/`rune-render-core`/`rune-render-fx`/`rune-paint`/`rune-layout`（零依赖迭代 SoA，Flexbox+CSS Grid+Block）/`rune-motion`（解析 spring）/`rune-gpu`/`rune-text`/`rune-edit`/`rune-image`/`rune-svg`/`rune-a11y`/`rune-window`/`rune-win32`/`rune-wayland`/`rune-x11`/`rune-dbus`/`rune-media-*`/`rune-cpu-boot`/`rune-devtools`/`rune-spell` 等。
- 上层：`rune-kit-core`（697 个 `.rs`、约 13.9 MB 源码）、`rune-kit`（facade）、`rune-headless`（196 个 `.rs`、约 3.77 MB）、`rune-highlights`、`rune-mermaid`、`rune-register`、`rune-knobs`、`rune-preview`、`rune-cli`、`rune-theme-opencode`；周边 `rune-fx`、`rune-light`、`rune-embed`、`rune-i18n`、`rune-ref`、`rune-perf*`、`rune-psychoscript`、`rune-update`、`rune-notify`、`rune-update` 等。
- **编程模型**：纯 Rust DSL，`fn view(s: &S, cx: &mut Cx<S>) -> El`，`row()`/`col()`/`el()`/`text()`/`text_input()`；`.key(..)` 保持节点身份；`.on_press(|s: &mut S| …)`、`.on_press(|s, tx| …)` 把变更排队到帧间；`Live<T>`、`Latest<T>`、`rune::task::spawn/serve` 处理高频值与后台任务；`rune::machine` 显式状态机；`memo`/`Selector`/`region` 做缓存。**没有 React/JS 运行时依赖**——`REACT.md`/`examples/react-port`/`web-react-island` 是迁移指南与可选 Web 嵌入；`rune-psychoscript` 是可选纯 Rust JS 脚本沙箱（非默认依赖）。

### 3.2 渲染后端：自研直连 DX12/Metal/Vulkan/WebGPU，无 OpenGL 回退【已核实】

- `crates/rune-gpu/Cargo.toml` 描述：*“Direct GPU backends (Metal, DX12, Vulkan, WebGPU, Noop)”*；`src/` 下为 `dx12/`、`metal/`、`vulkan/`、`webgpu/`、`noop/`，**没有 GL/GLES 后端**。
- 平台分派（`rune-gpu/src/lib.rs` 的 `cfg` 与各 crate 清单）：
  - **Windows → DX12**：`dx12/` + 第一方 `rune-win-com`（DXGI/D3D12/D3D11/DirectComposition COM vtables）+ `rune-win32`。`dx12/mod.rs` 头注释：*“Direct static Windows DX12 backend … System32-only DLL loading (`d3d12.dll`, `dxgi.dll`, lazy `dcomp.dll`, lazy `d3dcompiler_47.dll`)”*；`rune-gpu/src/dx12/device/loader.rs` 用 `LoadLibraryExW` + `GetProcAddress` 只从 System32 取这些 DLL。呈现默认走 **DirectComposition**；`WGPU_DX12_PRESENTATION_SYSTEM=hwnd` 可显式改普通 HWND swapchain（供 RenderDoc/Wine/Proton）；`fallback.rs` 注释称已移除自动 DComp→HWND 降级。
  - **macOS/iOS → Metal**（`metal-backend`，默认开；预编译 `.metallib`）。
  - **Linux/Android → Vulkan**（`rune-vk-ffi`：对 `libvulkan` 的 `dlopen/dlsym` 最小 FFI；无链接期 Vulkan 依赖）。
  - **Web → WebGPU**；WebGL2 渲染器已退役（`webgl` 为 no-op 别名）。
  - **兼容别名**：`gles`、`webgl`、`direct-dx12`、`direct-vulkan`、`direct-webgpu`、`wgpu-metal-fallback` 均为 deprecated no-op；**opt-in wgpu 回退不存在**。
- **软件渲染回退**：`rune-cpu-boot` / `CpuPainter`（默认 `cpu-boot` feature）。Windows 上：不透明窗口首帧可先由 CPU 立即绘制，后台初始化 GPU 后无感切换（“CPU-first startup”）；只存在软件适配器（WARP/lavapipe）时可一直留在 `CpuPainter`；`CpuFirst::Off`/`RUNE_CPU_FIRST` 可关。`cpu-boot` 关闭时头注释称直接 GPU，且可省约 0.35 MiB release 代码。**默认关闭 `default-features` 会同时关掉 CPU-first/回退，且 `rune` 的默认特性还包含 `devtools`/`headless`/`accessibility`/媒体解码/拼写检查等**——精简构建要逐项确认，历史 issue #8926（已关）就是 `default-features=false` 时 `CpuFirst` 静默失效、GPU 失败无回退。
- **WARP**：DX12 后端有 `request_warp_adapter`（软件光栅化适配器）与 `fallback.rs` 的“硬件优先、软件适配器兜底、5 分钟内重复 DeviceLost 3 次降级到软件”策略；但 #10715（已关，12-20）显示 **WARP 透明窗口图层合成仍有问题、Resource Binding Tier 1 适配器可能在 `CreateRootSignature` 失败**；#8144（已关）“Windows 11 debug 模式找不到 GPU 适配器”。→ **真实 Windows 硬件/驱动兼容性仍在补齐，必须实机矩阵验证**（集显、独显、RDP/VM/WARP）。
- **着色器**：Windows 预编译 DXBC（uber-quad、effects 等）；`rune-wgsl` 是纯 Rust WGSL 解析/校验/到 MSL/HLSL/SPIR-V 的编译器；`rune-gpu` 还含 DX12 运行时编译 hook。`effects-shaders`/`uber-shaders` 默认开。
- **Windows 二进制依赖**：仅 System32 系统 DLL：`d3d12.dll`、`dxgi.dll`、`dcomp.dll`、`d3dcompiler_47.dll`、`imm32.dll`、`uiautomationcore.dll`（UIA 桥）、`dwrite.dll`（字体发现/回退）、可能 `d3d11.dll`（resize 同步互操作，opt-in `RUNE_RESIZE_SYNC=1`）、`ole32/user32/gdi32/shell32/dwmapi` 等常规系统库。**没有依赖 fontconfig/FreeType/HarfBuzz 的 DLL**；IME 是 IMM32 而非 TSF 自实现。**不需要 OpenGL 驱动**；也不需要用户安装 WebView2（与 Electron/Tauri 不同）。

### 3.3 依赖、工具链与 Windows 构建要求

**工具链【已核实】**

- `rust-toolchain.toml`：`channel = "1.99.1"`，`components = ["clippy", "rustfmt"]`，`targets = ["wasm32-unknown-unknown"]`。Rust 2024 edition。
- README「Add it」：
  - **MSVC（`x86_64-pc-windows-msvc`，rustup 默认）**：*“needs only the Visual Studio C++ build tools rustup asks for”*。即仍需要 MSVC linker + Windows SDK（rustup 安装时提示的 VS C++ Build Tools）；**不要求**额外的 CMake/LLVM/Node/Python。
  - **GNU（`x86_64-pc-windows-gnu`）**：还需 MinGW-w64 的 binutils 在 `PATH`（`windows-link` 用 `raw-dylib`，GNU 目标需要 `dlltool`；rustup 自带 `rust-mingw` 里的 `dlltool` 缺 `as`，见 rust-lang/rust#140704）。README 建议装 MSYS2 → `pacman -S mingw-w64-ucrt-x86_64-binutils`，把 `C:\msys64\ucrt64\bin` 加 PATH，或 `RUSTFLAGS=-Cdlltool=...`。
  - `rune-cli` 另有 `rune doctor` 检查 Windows GNU 的 `dlltool`、Linux 的 `libxkbcommon.so.0`/`libwayland-client.so.0`（dlopen 运行时加载）。
- **第一方 Win32 绑定**：`crates/rune-win32` 是 **零常规依赖**的 `raw-dylib` FFI（`src/link.rs` 的 `macro_rules! import`，派生自 `windows-link 0.2.1`；`windows-sys 0.61.2` 仅为 dev-dependency 做 ABI 对照测试）。`rune-win-com` 仅依赖 `rune-core`+`rune-win32`。
- **C/C++ 编译依赖【推断，基于 Cargo.lock 反查】**：`cc`、`find-msvc-tools`、`pkg-config`、`jobserver` 在 lock 中**只经由 `zstd-sys` ← `zstd-safe` ← `zstd` ← `rune-update`** 引入；`rune-update` 不在 `rune` 的依赖列表里（可选更新器，未在默认特性中）。其余依赖（`jxl-oxide`、`wasmi`、`oxc_parser`、`subsecond`、`serde` 等）均为纯 Rust。→ **默认 `rune` app 预计不编译 C/C++**；启用 `rune-update`（zstd）或某些可选特性时才会用 `cc` 编 zstd。未实际 `cargo build` 验证，标注推断。
- 外部 git 依赖：workspace 仅见 `psychoscript`（`git = https://github.com/anomalyco/psychoscript`, rev `8e22e3f3…`，`rune-psychoscript` 可选）；Rune 本体全部在 workspace 内，**没有 `[patch.crates-io]`、没有 vendor 目录**（与 README 一致）。但 README 的发布计划提到“5 个 vendored fork”将被包进 `rune-ui-*` 快照（未发布，无需现在处理）。
- 【未核实】无操作系统级构建脚本/代码签名/安装器依赖的完整审计；未统计 `build.rs` 数量。

### 3.4 文本栈、CJK 与字体【已核实（源码/清单）】

- **自研 shaping/layout**：`rune-text` 依赖 `rune-font`（描述：*“Zero-external-dependency, pure-Rust SFNT/TTC/TrueType/CFF/CFF2 reader, OpenType GDEF/GSUB/GPOS shaper, COLR/CPAL reader, and ASCII/Latin flat kerning fast path”*）+ `rune-justify`（Knuth–Plass 总拟合断行）+ `rune-unicode`（Unicode 17.0.0 属性、规范化、UAX #29/#14 分词）+ `rune-text-fonts` + `rune-text-raster`。
- `rune-font/src/ot/complex/` 含 `arabic.rs`、`hebrew.rs`、`hangul.rs`、`indic.rs`、`khmer.rs`、`myanmar.rs`、`thai_lao.rs`、`tibetan.rs`、`use_shaper/`；`color/`、`bitmap/{sbix,cbdt}.rs`、`glyf/cff/cff2` 支持可变字体、COLR/CPAL、sbix/CBDT 彩色位图；`aat/` 支持 `morx/kerx/trak/feat/kerx`（`aat` 默认开）。→ **不是只做拉丁**，但复杂脚本是自研重写，独立成熟度未知。
- **中文（CJK）**：
  - Windows 字体发现走 **DirectWrite**：`rune-text-fonts/src/fonts/system_fonts/direct_write.rs` 头注释：通过系统字体集合按家族名取文件，缺字交给 Windows 自带 `IDWriteFontFallback::MapCharacters`（“what Edge and Notepad fall back with”），不枚举 `Fonts` 目录。
  - **简体中文快路径**：`system_fonts/windows_fast_path.rs`：先按路径直接加载 `%WINDIR%\Fonts\msyh.ttc`（微软雅黑 Regular/Bold/Light；`msyh.ttc`/`msyhbd.ttc`/`msyhl.ttc`）与 `segoeui.ttf`（Segoe UI），覆盖常见简体汉字与 UI 符号；未覆盖字符（生僻字、ja/ko/zh-TW/zh-HK 等 locale）再走 DirectWrite `MapCharacters`。英文/拉丁默认内嵌 **Inter**（Regular/Medium/SemiBold，DEFLATE 压缩约 0.57 MiB；`OFL-1.1`）。
  - macOS 另有 `system_fonts/chinese.rs`（PingFang 回退处理、中文 cascade 缓存）；这些不影响 Windows。
  - **实测类证据**：问题单 #3486（Windows CJK 快路径，12-04 关）、#3399（同步 CJK 回退未使旧布局失效，12-03 关）、#3085（CJK 偶发豆腐块，12-01 关）、#9281（**Windows 1x CJK `msyh.ttc`：WindfoilChromium 灰度 + SmoothLcd hinting 导致竖笔明显不匀**，12-17 关，带 `needs-design` 标签）、#493（中文/日文分割模型日志刷屏，11-10 关）。→ **Windows 中文显示被真实使用和修过，但 12-17 仍有 1x DPI 微软雅黑渲染质量 bug**；HiDPI 下的效果、字体粗细/行高/对齐需实机验收。
- **Emoji**：`rune-font` 有 COLR/CPAL 与 sbix/CBDT bitmap 读取，`rune-text-raster` 可解码 PNG 位图 strike；macOS 用 CoreGraphics 着色 emoji。Windows 下彩色 emoji 走哪条路径（COLRv1/Segoe UI Emoji 支持程度）**未核实**，应在 PoC 中测 😀/👨‍👩‍👧‍👦/国旗等 ZWJ 序列与输入法自带 emoji 面板。
- **字体注册**：`AppSpec::fonts` 注册应用字体；`rune::text::installed_families`、`Tx::set_font_families`/`App::emoji_family`；示例 `settings --scene fonts` 有系统字体选择器。Imee 若要“中文字体预览”，可直接把用户选择的字体文件/家族传给 `rune-text` 的 `FontFamily`/`add_font`（API 名以 pin 住的 rev 为准）；**从文件动态加载 TTF/OTF/TTC 是核心能力**（`rune-text` 有 `add_font` 集成测试与 `rune-text-fonts` 文件加载器），但具体 Rust API 签名本文未逐一核对。

### 3.5 体积、内存、启动与编译时间【已核实/官方声明】

- **二进制体积**：未找到 release 二进制的绝对大小数据 → **【未核实】**。可确认的相对量：`tooling` 关闭时 `examples/hello` 少链接 **3,480,576 B**（`crates/rune/Cargo.toml` 注释）；`cpu-boot` 软件光栅器约 **0.35 MiB** release 代码；内嵌 Inter 压缩后约 **0.57 MiB**；默认特性还含 `devtools`/`headless`/媒体/SVG/拼写/无障碍等，发布时通常应 `default-features = false` + 按需开启，但需自行验证回退与无障碍仍可用。
- **内存（Windows 11，2026-11-25，官方自测 `examples/hello-floor/README.md`）**：480×320pt 窗口、启动 10 秒后 private working set：
  - Rune 空窗 + 一行文字：**Intel Iris Xe 22.2 MB / RTX 3080 Ti 69.6 MB**；比裸 D3D12 空窗多 **16.8 MB / 9.4 MB**（裸 D3D12 首帧 5.4 / 60.2 MB；裸 D3D11 19.2 / 26.3 MB）；
  - 纯 CPU 渲染行：**9.5 / 9.7 MB**；首次启动（着色器/管线缓存冷）Intel 27.7 MB；
  - 同一机器上 GPUI hello（D3D11）为 37.5 / 31.9 MB。以上为项目方单机自测，**未经独立验证**，且是“hello 一行字”，不是设置页/长列表。
- **启动**：官方有 `examples/launch-floor`、`rune::marks`（`loop.built`、`window.create`、`frame.first.*` 等埋点），但本次未读到具体毫秒表 → **冷启动数字【未核实】**。设计上 Windows 用 CPU-first 首帧掩盖 GPU 初始化；`prewarm_gpu()` 建议只在 macOS 调；`App::on_ready` 延后非视觉工作。Rune 窗口/GPU 初始化成本显然高于 GDI；候选窗场景见 §6.3。
- **编译时间**：无官方/第三方数据 → **【未核实】**。workspace 有 `profile.dev`（`debug = "line-tables-only"`、`split-debuginfo = "unpacked"`、`codegen-units=32`）、`test`（opt-level 2）、`release`（`opt-level = "s"`、`lto = "thin"`）、`release-lean` 等精细 profile，注释提到“完整 debug info 曾让一次 rune 测试构建用 18–23 GB 内存”——侧面说明**构建很重**。对 Imee 只依赖 `rune` 一个 git 包，但仍会编译数十个内部 crate + 3 万行级第三方；粗估冷编译 **10–30 分钟量级**（推断，需实测）。

---

## 4. 输入、IME 与无障碍

### 4.1 TextEdit 能力【官方声明 + 源码结构已核实】

- `crates/rune-edit`（77 个 `.rs`、约 1.48 MB）：单行、多行、富文本编辑；`TextEdit::new`、`.return_inserts_newline(true)`（多行默认不插换行，聊天框风格；文档/代码编辑器需显式开）、`.indent_with_tab(false)`；富文本 `Mark`（粗斜体/删除线/代码等）、`Mark::Pill` 内联胶囊（可带图标/图片 `El::pill_image`）、段落块（标题 `Block::Heading(1..=6)`、`Block::Rule`、列表/引用/代码块）、bounded undo、多光标（multi-caret）、HTML 剪贴板导入导出、`TextEdit::history_json`/`restore_history_json` 历史序列化。
- `README` 另述：`text_input(&state.body, style)` 默认多行；`Window` 内 `TextEdit` 支持 `on_change`/`on_submit`/`on_blur`/`on_input_selection`/`on_input_copy`/`on_select`（示例 `rich-clipboard` 展示选区浮条、caret 读数、mention pills、`OptionAsAlt`、spellcheck）；`on_input_change` 可区分 typed/deleted/paste/IME commit/undo（#7026，已关）。
- **快捷键**：`App::on_key_capture`（全局捕获，IME 组合时不触发）、`on_key_preview`、`El::on_key`/`on_key_any`、`El::key_layer`、`El::on_escape`、`default_button()`、`App::shortcuts`（全局）、原生菜单快捷键、`Chord`/`Mods::cmd|ctrl|shift|alt|logo`。Windows 上主修饰键是 Ctrl（`cmd` 映射到 Ctrl；`ctrl` 仅物理 Control）。
- **剪贴板**：`rune-transfer` 提供纯文本/HTML/RTF 读写、`ClipboardContent` 私有 pill payload、文件拖放与 `drag_out`；`examples/rich-clipboard` 有 `--scene` 演示。
- **粘贴图片**：`rune-text`/`rune-edit`/`rune-transfer` 中**未核实**有“剪贴板位图直接插入编辑器”的成品路径；`El::pill_image` 是内联胶囊图片（如 mention logo），不等同于把截图粘进正文。Rune 有 `rune::image`/`ImageCache`/`Pixels` 与拖放文件能力，理论上可由应用在 `on_paste`/`on_drop_files` 里读剪贴板位图再渲染为自定义块/附件，但**属于应用侧开发，不是开箱即用**。AI 面板若依赖“Ctrl+V 粘贴截图 → 预览/发送”，这是 PoC 必测项而非可假定项。
- **多行大文本**：`CHANGELOG` 有大量 10 MiB 级编辑器性能修复/退化记录（#9212、#9237、#9279、#9349、#9433、#9482、#9558、#9177 等，均已关）——说明项目把长文本编辑当作重点压测场景；这是正面信号，但也说明早期版本曾多次出现 30–50 ms 卡顿。

### 4.2 Windows IME 桥【已核实（源码 + issue）】

- **实现层次**：`rune-win32/src/win32/ui/input/ime.rs` 定义 `imm32.dll` 的 `ImmGetContext/ImmReleaseContext/ImmGetCompositionStringW/ImmNotifyIME/ImmAssociateContextEx/ImmSetCompositionWindow/ImmSetCandidateWindow/ImmIsIME` 等；`rune-window/src/win32/ime/{mod.rs,candidate.rs}` 处理 `WM_IME_STARTCOMPOSITION/WM_IME_COMPOSITION/WM_IME_ENDCOMPOSITION/WM_IME_NOTIFY/WM_IME_REQUEST`、候选窗状态机；`rune-host/src/platform/ime/windows.rs` 补 clause（分句）、reconversion、document feed；`crates/rune/src/platform/ime/` 有 `windows_composition_tests.rs`、`windows_candidate_tests.rs`、`windows_suppress_tests.rs`（约 21 KB/9.7 KB/3.1 KB，单测）。
- **覆盖的 Windows IME 行为（源码/注释）**：
  - 预编辑：`GCS_COMPSTR`、`GCS_COMPATTR`（target/non-target clause 属性）、`GCS_COMPCLAUSE`（分句边界）、`GCS_CURSORPOS`（UTF-16 cursor → UTF-8 byte 映射）；`GCS_RESULTSTR` 提交；`WM_IME_ENDCOMPOSITION` 时处理 Hangul 末音节提交。
  - 候选窗：通过 `ImmSetCompositionWindow`/`ImmSetCandidateWindow` 设置 `CANDIDATEFORM`（`CFS_EXCLUDE`、`rcArea`、`ptCurrentPos`），跟踪 `IMN_OPENCANDIDATE/CHANGECANDIDATE/CLOSECANDIDATE`、`dwIndex` 0..3 与底部边界翻转（从 #5049/#5050 修复演进而来）。
  - reconversion：`IMR_RECONVERTSTRING`、`IMR_CONFIRMRECONVERTSTRING`、`IMR_DOCUMENTFEED`、`IMR_QUERYCHARPOSITION` 的响应；`Ime::Preedit` 带 clauses。
  - IME 生命周期：无编辑焦点时挂起/恢复 IME（`ImeAllowed::Parked`、`ImmAssociateContextEx(IACE_CHILDREN/DEFAULT)`）、`WM_INPUTLANGCHANGE` 同步、失焦/点击同字段终止组合、取消组合（`ImmNotifyIME(NI_COMPOSITIONSTR, CPS_CANCEL)`）等；`rune-host/src/platform/ime/windows.rs` 注释专门说明不拦截 `WM_IME_SETCONTEXT`，以免破坏系统候选 UI。
- **是 IMM32 路径，不是自建 TSF Text Service**：源码只调用 imm32；#5050 正文同时称 *“IMM32 and TSF-backed CJK IMEs (Microsoft Pinyin, Japanese MS-IME, Korean IME)”*——即 Windows 上微软拼音等 TSF 输入法通过其 IMM32 兼容层工作。**【推断】** 纯 TSF-only 输入法/需要 TSF 高级接口（如 UWP 输入法完整功能、部分云输入/表情面板）可能不完整；没有看到自建 `ITfTextInputProcessor`/`ITfThreadMgr` 代码。
- **真实 bug 证据（强信号）**：
  - **#5049**（2026-12-09 20:24Z 开，22:36Z 关）：*“Windows IME: WM_IME_COMPOSITION drops GCS_CURSORPOS/GCS_COMPATTR-only updates and miscounts UTF-16 caret offsets”*。正文：*“During Windows IMM32/TSF IME composition, two cursor/clause bugs corrupt preedit state”*——预编辑中移动光标或切换转换子句时，只带 `GCS_CURSORPOS/GCS_COMPATTR/GCS_COMPCLAUSE` 不带 `GCS_COMPSTR` 的消息被丢弃，光标/下划线冻结；`ImmGetCompositionStringW(GCS_CURSORPOS)` 是 UTF-16 码元偏移，代码却按 `chars()` 计，遇到 emoji 或 CJK 扩展 B 区（代理对）后 UTF-8 偏移每字符多 +1。https://github.com/anomalyco/rune/issues/5049
  - **#5050**（同日 20:24Z 开，23:01Z 关）：*“Windows IME: candidate popup placement omits IMN_OPENCANDIDATE, dwIndex > 0, bottom-edge ptCurrentPos, and IMR_QUERYCHARPOSITION”*。正文：*“On Windows 10/11, IMM32 and TSF-backed CJK IMEs (Microsoft Pinyin, Japanese MS-IME, Korean IME) misplace candidate popups (floating at the top-left of the screen or overlapping the active line)”*，列出候选窗只在 `dwIndex:0`、未处理 `IMN_*`、未答 `IMR_QUERYCHARPOSITION` 等。https://github.com/anomalyco/rune/issues/5050
  - 现源码（12-22）已出现 `candidate.rs` 的 `CandidateWindowState`/`candidate_indices`、`WM_IME_REQUEST`/`IMR_QUERYCHARPOSITION` 处理，说明上述路径已被重写修复；但**两个 bug 都发生在项目约 7 周龄时**，意味着“Windows 中文输入法可用”是最近两周才被真正打磨的，不能把官网“native IME bridges”当作成熟保证。
- **其他平台的 IME 问题（供风险对照）**：#11131（open，12-21，要求暴露 OS 输入源/转换模式）、#10487（open，12-20，psychoscript surface memo 冻结 IME 预编辑文本/光标）、#11509（open，12-22，Linux/Wayland 验证 IME 预编辑渲染/候选窗）、#11200（macOS 按键自动重复被 IME 抑制，12-21 关）、#10331（Web 预编辑 caret，12-19 关）、#8120（macOS 听写 CR/LF 卡预编辑，12-16 关）、#1239/#2763（macOS 全角标点/Telex，11 月已关）、#67（macOS 日文回退）。→ **跨平台 IME 都在高频修补，Windows 不是孤例；目前未检索到“Windows 中文 IME”在 12-09 之后新开的 open issue，但搜索为标题匹配、未逐条读 240 个 open issue，不能据此断言无遗留问题。**

### 4.3 无障碍、键盘、对比度与缩放

- **无障碍**：`rune-a11y` 是自建拥有所有权的 a11y 树（非 AccessKit 依赖；`Cargo.lock` 无 `accesskit`；CHANGELOG 中 “AccessKit” 是历史名称残留）。Windows 桥 `crates/rune-a11y/src/windows/` 有 ~23 个文件（`adapter.rs` 33 KB、`context.rs` 48 KB、`node.rs` 33 KB、`patterns.rs` 35 KB、`text.rs` 33 KB、`document.rs` 30 KB、`table_scroll.rs` 46 KB 等），实现 UIA provider（`IRawElementProviderSimple`/`TextPattern`/`TextPattern2` 等），`accessibility` 默认特性开启；`TextEdit`/`positioned_text` 暴露 value/caret/line ranges；`El::role/.label/.checked/.expanded/.help`、`--tree`/`accessibility_json` 可查；`tests/a11y` 有 golden。
- **Windows UIA 仍在快速修补（关键风险）**：
  - **#11623（OPEN，2026-12-22）**：`a11y(windows): UIA word navigation stops on comma and other punctuation-only UAX #29 segments`（UIA 按词导航在逗号等纯标点分词处停住）。
  - #11206（12-21 关）：UIA TextPattern 按词导航把空格当独立词，NVDA 按 Ctrl+←/→ 会念 “space”。
  - #11138（12-21 关）：文档级 Chrome FrameworkId 桥让主窗口控件落在 NVDA 浏览模式之外。
  - #11121（12-21 关）：未命名的可聚焦滚动 Pane 导致 NVDA “pane”、静默或 Shift+Tab 焦点陷阱。
  - #9343（12-17 关）：为 `Role::Document` 转录补全 UIA TextPattern/TextPattern2；#9766（12-18 关）：外部托管文本提供者的委派选择/编辑动作。
  - → 一方面说明项目**认真做** Windows 屏幕阅读器兼容（不是空头支票），另一方面**最近 48 小时仍在关高影响 NVDA bug、12-22 仍有 open**。对 Imee 设置页/对话框的 Narrator/NVDA 验收不能省。
- **键盘导航/焦点**：README「Key routing」给出 13 步路由（活动 IME 预编辑优先保留 Enter/Esc → `on_key_capture` → key layer → preview → bubble → 默认按钮 → 字段 `on_input_key`/popover → … → 内置焦点导航 Tab/Shift+Tab/方向键/Home/End/Page、Space 激活、Enter 激活 `press_on_return`；`focus_group`；模态 `El::modal_scope`；`inert`）。`rune-headless` 提供 roving focus、floating placement、disclosure 状态机。**焦点/键盘子系统设计完整，且 headless 可脚本驱动验证**。
- **高对比度/减弱动效/缩放**：`rune-core::system_prefs` + `rune-host::preferences` + `rune-kit-core` 的 `Kit::is_increased_contrast()`/`forced` 颜色；`rune-window/src/win32/dark_mode.rs` 调 `SPI_GETHIGHCONTRAST`，高对比度时 `should_apps_use_dark_mode` 返回否（不套暗色）；CHANGELOG 提及 forced-colors/increased contrast 在 `wheel_picker` 等组件中增强（≥7.0 对比度）；`Cx::reduced_motion` 与 `REDUCED_FADE` 降低动效；缩放有 `Cx::zoom`/`App::ui_zoom`（#8606 已关）、`--scale`、per-monitor DPI、`Tx` 的 ui zoom。**【未核实】** 全部 `rune-kit` 组件在 Windows 高对比度主题下的视觉回归；仅见局部组件实现与 issue。

### 4.4 其他 Windows 相关已知问题（来自 Search API 标题/状态，未读正文）

| Issue | 日期/状态 | 标题要点 | 对 Imee 的含义 |
|---|---|---|---|
| #10715 | 12-20 关 | Windows DX12 on WARP：透明窗口图层合成错误；Resource Binding Tier 1 适配器在 CreateRootSignature 失败 | VM/RDP/旧集显兼容风险；必须测 WARP 与 RDP |
| #8144 | 12-16 关 | Windows 11 debug 模式找不到 GPU 适配器 | 开发机/驱动兼容曾出问题 |
| #8165 | 12-16 关 | Windows 最大化崩溃 0xC000041D（带 GPU 渲染，dev rev） | 桌面稳定性仍在补 |
| #8926 | 12-16 关 | Windows `default-features=false` 时 `CpuFirst`/`RUNE_CPU_FIRST` 静默无效、GPU 失败无 CPU 回退 | 精简构建要实测回退 |
| #8958 | OPEN（needs-design, escalated） | Windows size experiment：为纯 CPU 渲染窗口隔离 GPU fallback | CPU 回退路径仍在设计 |
| #9181 | 12-17 关 | Windows BitBlt 截图在 resize 时 stale/花屏 | 截图/录屏类集成（如自带截屏）需注意 |
| #10420 / #11156 | 12-20/12-21 关 | 滚动渐隐文本/Overlay 左键忽略 zoom | 自定义视觉/缩放验收 |
| #11623 | 12-22 OPEN | UIA 标点分词（见上） | 屏幕阅读器 |
| #9862 / #9866 / #9641 | OPEN | 更新器/打包：MSIX 无更新路径、无 MSI；Windows HLS 未确认；rune-update 后端不可用 | 不要依赖 Rune 自带更新/打包 |
| #8688 / #10121 / #8155 | 已关 | MSVC headless_stepper 栈溢出；windows-gnu 钩子启动；关默认特性时 jump list 编译失败 | 开发/CI 边缘问题，已修 |

---

## 5. 生态与组件（rune-kit / companion crates / 采用）

### 5.1 `rune-kit` 组件覆盖（来源：`crates/rune-kit/README.md`，访问 2026-12-22；源码目录交叉核对）

> 官方 README 未给“60+ 组件”数字；以下按其「Components」清单 + `crates/rune-kit-core/src/` 目录清点，**约 50–60 个控件/复合组件**（估算）。`rune-kit` 是 `rune-kit-core` 的 100% 重导出 facade，默认启用 `syntax` + `studio`；主题 token 来自 `Kit`，自带 `Kit::neutral`，不绑定 OpenCode。

| 类别 | 实际组件（README/源码） | 对 Imee 设置页 |
|---|---|---|
| 表单/输入 | `Button`（10 变体 × 5 尺寸，`.rolling`、`.shortcut`）、`IconButton`、`Link`、`Switch`、`Checkbox`、`RadioGroup`/`RadioItem`、`Slider`、`RangeSlider`、`SegmentedControl`、`TextInput`、`TextArea`、`Field`（label/help/error）、`TimeField`、`DateTimeField`、`ColorPicker`、`NumberField`/`NumberPad`、`DateField`/`DatePicker`（CHANGELOG 新增，`controls/date_picker` 存在）、`ShortcutRecorder`、`FindBar`、`CopyButton` | **覆盖齐全**：Checkbox/Slider/TextEdit/ComboBox 类（Select/Combobox）/Field/错误提示/数值/快捷键录制都有对应；无原生 egui `DragValue` 的完全同名件，用 `NumberField`/Slider+输入替代 |
| 下拉/选择/弹出 | `Select`、`Combobox`/`PopupList`（虚拟化模糊过滤 listbox）、`Menu`/`context_menu`（checkbox/radio item、子菜单、`Menu::from_popup_menu`）、`Popover`、`HoverCard`（12 种 placement）、`Tooltip` | 覆盖；但交互/键盘/无障碍细节是新实现，需回归 |
| 对话框/反馈 | `Dialog`（modal/非 modal、固定 footer、可拖标题、角 resize）、`Toast`/`ToastRegion`、`Callout`（Info/Warning/Danger/Success/Neutral）、`Badge`、`Accordion`、`Collapsible`、`Spinner`、`Loader`、`Progress`、`ProgressCircle`、`Skeleton`、`Keybind`、`Divider`、`Card` | 覆盖；**系统级确认框**另有 `MessageDialog`（NSAlert / Windows `TaskDialogIndirect`+`MessageBoxW` 回退 / Linux zenity）在核心 `rune`，不在 kit |
| 滚动/列表/表格 | `ScrollBarStyle`（`windows` 预设、`row_pitch` 零提交滚动）、`ScrollOverflow`、`ScrollArea` 类容器、`Tree`/`FileTree`（虚拟化、懒加载、5 万节点）、`Table`/`TableState`（粘性表头、排序、冻结列、10 万+ 行虚拟列） | 强于 egui 自带（egui 的表格/虚拟列表需手写/egui_extras）；但 3977 行设置页大多是表单，不是大表格，收益有限 |
| 编辑器/Markdown/Diff | `TextInput`/`TextArea` 富文本（Marks、Pill chips、line fills、`plain()`、`read_only`）、`code_editor` 模块（可选 `code-editor` feature）、`Markdown`（CommonMark+GFM 表格、流式、跨块可选、`markdown::find` 高亮范围、`MissingImage` 回退、diff fence、80 语言 `rune_highlights`、17 种 Mermaid 图，`mermaid` feature）、`DiffView`（unified/split、词级高亮、语法着色、折叠、行选区、review 注释） | 设置页基本不需要；AI 面板若展示 Markdown/代码 diff 是**现成优势**；但 Mermaid/数学公式引入 wasm/字体体积，需按需开 |
| 图表/媒体/其他 | `LineChart`、`BarChart`、`ColorPicker`、`AnsiLog`、`ImageZoom`、`MediaViewer`、`NodeGraph`、`Sortable`、`Timeline`、`WheelPicker`、`ZoomPan`、`Math`（KaTeX 字体 + RaTeX wasm，经 wasmi 沙箱，`math` feature） | 设置页用得少；可不用 |
| 应用外壳 | `SplitView`、`Sidebar`/`SidebarSection`/`SidebarRow`（内联重命名、spring 拖拽重排、`virtual_rows`、`SidebarPeek`、`SidebarToggle`）、`Toolbar`、`Page`（全窗页面、交通灯 inset/拖拽带） | 设置页若做侧边栏导航可用；但 Imee 设置窗形态未必匹配 macOS 风格的 traffic-light inset |
| 文件选择/菜单栏/托盘/多窗口/无激活浮层 | **不在 rune-kit**，在核心 `rune`：`native-file-dialog`（`Tx::open_files`/`save_file`/`open_path`/`reveal_path`，示例 `electron-port`、`drop-files`）、`App::menu`/`MenuItem`/`Tx::popup_menu`、`App::tray`（Windows 通知区图标）、`App::window`/`rune::run_windows`/`App::shared_window`、`App::overlay`/`OverlaySpec`（`KeyPolicy::None` 默认不取键、`OverlayInput` 可全穿透/仅 hit 区域、`WS_EX_NOACTIVATE` 非激活 tool window、`exclude_from_capture`、`prewarm` 预热隐藏宿主）、`App::shortcuts`、`single_instance`、`open_url`/`open_files`、`rune-notify` 通知、`login_item`、`credentials`、`Spotlight`（macOS） | 文件选择用系统对话框（可继续用 `rfd` 或改用 Rune 原生，二选一）；托盘/多窗口/浮层能力存在，但**均为第一方新实现**；候选窗只对应 `App::overlay` 的“非激活浮层”，并非 IME 专用 API |

### 5.2 Companion crates 与周边

- `rune-headless`：设计系统无关的 WAI-ARIA 行为原语（roving focus、floating placement、disclosure 状态机、dismissal）；`rune-kit-core` 依赖它；自身依赖 `rune`（text-edit/text-full/virtual-list）。非 crates.io 独立包（计划名 `rune-ui-headless` / lib `rune_headless`）。
- `rune-register`：自注册宏（故事/场景注册，服务 `App::playground` 与 `--list-stories`），4 个文件、约 27 KB；计划名 `rune-ui-register` / `rune_register`。**未核实**其底层机制（`ARCHITECTURE.md` 称基于 `linkme`，但 lock 未见 `linkme`）。
- `rune-headless`、`rune-register` 之外：`rune_highlights`（80 语言高亮，MIT AND Apache-2.0，内含 Pierre `highlights.wasm`）、`rune_mermaid`（17 图）、`rune_kit_core`、`rune_kit`（其余 2 个公开 companion）；`rune-theme-opencode` 单独包。
- `rune-cli`：`rune new`（脚手架 + `rune.toml` + 热补丁 `src/view.rs` + headless 测试）、`rune dev`（hot patch 或 watch-restart）、`rune check`/`rune pins sync`（`[patch.crates-io]`/rev 对齐）、`rune doctor`、`rune bundle`（Windows portable/zip/msix，需 `makeappx`/`signtool`）、`rune --list` 外部 `rune-<name>` 子命令；Android 打包等（与 Imee 无关）。
- 其他：`rune-embed`（把 Rune 元素树嵌到外部运行时）、`rune-knobs`、`rune-perf-monitor`、`rune-preview`（`rune preview` 静态故事预览）、`rune-fx`/`rune-light`（自定义 GPU 效果）、`rune-psychoscript`（纯 Rust JS 沙箱 UI 脚本，非核心）、`rune-update`（自动更新，windows 后端仍不完整）。

### 5.3 采用与示例证据

- 约 40 个 first-party 示例（`examples/README.md`）：`settings`（全设置窗：主题切换、accent picker、sliders、toggles、字体选择器、菜单）、`hello`/`hello-400k`（极简/Lean 体积实验）、`todo`、`kit-gallery`、`launcher`（多窗口+启动器面板）、`electron-port`（多窗口+托盘+通知+深链+关闭确认+文件对话框）、`background`（托盘/HUD/overlay）、`overlay-lab`、`drop-files`、`rich-clipboard`、`video-player`、`video-tiles`、`gpu-compute`、`web-*` 等——**是第一方能力展示，不是第三方采用**。
- 未见 `awesome-rune`、第三方生产应用、外部组件库清单（README 的 Third-party 节是邀请）；`rune-ui` 未上 crates.io → 生态实际处于“框架 + 第一方 kit”的极早期。**不复述“60+ 组件/被广泛采用”之类未证实口径。**

---

## 6. 对 Imee 三个表面的适配性分析

> Imee 现状（本轮只读核对）：`crates/imee-gui/src/main.rs` 3,977 行，`eframe 0.31`（`default-features=false`，`glow`+`default_fonts`）+ `rfd 0.15`；文件内 `TextEdit` 10 处、`ComboBox` 6、`Slider` 9、`Checkbox` 1、`ScrollArea` 1、`RichText` 201、`FontId/font_data/FontDefinitions` 13、`thread::spawn/spawn(` 15、`rfd/pick_file` 4；`crates/imee-ai-host/src` 约 3,285 行 `.rs`（含多文件）。候选窗/菜单/托盘/语音浮窗为原生 Win32+GDI。

### 6.1 设置页（~3,977 行单文件 egui）—— **可做限时 PoC；当前不建议直接替换**

| 维度 | 判断 |
|---|---|
| 能力匹配 | **好**：表单、Checkbox、Slider、TextEdit、下拉（Select/Combobox）、错误/帮助文本、分组折叠、滚动、Dialog、Toast、Tooltip、TabStrip/Sidebar 都有 rune-kit 对应物；`Settings` 官方示例证明这类窗口能搭出来。 |
| 中文/字体预览 | **中**：自研 `rune-font`+DirectWrite 回退+msyh 快路径可显示中文；但 12-17 还有 Windows 1x 雅黑竖笔不匀 bug（#9281），自定义字体文件加载/预览需按 pin 的 rev 写代码验证；内嵌 Inter 不含中文，必须依赖系统字体或自带字体。 |
| 自定义绘制 | **中/差**：egui 里 `RichText` 201 处多为样式，好迁移；但若设置页有 `allocate_painter` 式自绘（本轮 grep 未命中 `allocate_painter/Painter`，自定义绘制量可能不大），Rune 用 `Shape`/`canvas`/`El::fill` 等保留式 API 重写，思维模型不同。 |
| 文件选择/后台任务 | **好**：原生文件对话框（`Tx::open_files/save_file`）或继续用 `rfd`；后台任务用 `rune::task::spawn/serve`、`Latest<T>`、`App::poll`，比 egui 的 `thread::spawn + request_repaint` 更结构化。 |
| 重写成本 | 3977 行不是简单 1:1 翻译：egui 立即模式里混在绘制中的状态/线程/channel 需拆成 `S` + handlers + `Tx`/`Latest`。**【推断】保守 3–6 人周达到功能对齐 + 2–4 人周 IME/中文/无障碍/高 DPI 回归**，且每周可能跟 rev 修 breaking；明显高于继续 egui 维护成本。 |
| 结论 | 除非团队明确要“换掉 egui 的观感/能力上限”，否则**不值得**为设置页承担 2 个月龄框架的治理与输入风险；最多用 1–2 周 PoC 验证关键假设。 |

### 6.2 AI 面板（~3,285 行，多行编辑/选区/光标/图片粘贴/快捷键/后台 HTTP/WM_COPYDATA）—— **不推荐替换**

- **纸面优势**：`TextArea` 多行编辑、选区、光标、Undo、IME、富文本/Pill、`on_submit`/`on_key`/`on_input_selection`、`rich-clipboard` 示例、Markdown/Diff 渲染都是强项；后台网络可用线程 + `Latest`/`Tx` 回到 UI，不必引入 tokio（Rune 不绑定异步运行时；`rune-http` 是独立可选 crate，是否适用未核实）。
- **关键缺口/未核实**：
  1. **图片粘贴**：未发现“剪贴板位图 → 编辑器附件/预览”开箱路径；若现有 AI 面板支持截图粘贴，需在 Rune 侧自行做剪贴板位图读取 + 缩略图/附件块渲染，属新增工作量。HTML/RTF/纯文本剪贴板有支持。
  2. **`WM_COPYDATA` 与自定义 Win32 消息**：Rune 接管窗口过程（`rune-window` 第一方 wndproc + 多个 subclass hooks），公开 API 是否允许应用挂接任意 `WM_*`/`WM_COPYDATA`、自定义消息到自身 HWND **未核实**（`WindowHandle::with_raw_handle` 只证明能拿原生句柄，不证明能安全插入消息处理）。若 Imee 的 AI 面板依赖外部进程 `WM_COPYDATA` 通信，这是硬阻塞级未知项，必须最先验证。
  3. **后台 HTTP**：可继续用现有 HTTP 客户端 crate（纯标准库/自带 runtime 均可），但需把结果搬回 UI 线程/`Tx`，不能沿用 egui 的 `request_repaint` 语义。
  4. **多窗口/tray/快捷键**：`rune::run_windows`、`App::tray`、`App::shortcuts` 有；但与 Imee 现有 Win32 宿主/托盘进程如何共进程或分进程需架构设计。
- **成本**：重写 3,285 行 + 图片粘贴等缺口 + Win32 消息集成，**【推断】≥ 4–8 人周**且高不确定性；收益仅是观感/Markdown 渲染（egui 也能做）。**不推荐**。

### 6.3 候选窗 / 语音浮窗（Win32 GDI 无激活，毫秒级）—— **明确不推荐**

- Rune 有 `App::overlay`：非激活顶层 tool window（`WS_EX_NOACTIVATE`）、默认 `KeyPolicy::None`、点击可穿透（`OverlayInput::None/Regions`）、可 `prewarm` 预热隐藏宿主并跨隐藏保留 glyph/icon 缓存、可 `exclude_from_capture`、可 `WS_EX_LAYERED`/透明。**这是为“悬浮 HUD/字幕/提示条”设计的，不是 IME 候选窗专用 API。**
- 为什么不适用于 IME 候选窗/语音浮窗：
  1. **GPU 与驱动风险进入输入热路径**：候选窗要求每次按键后 1 帧内定位/刷新，不能出现驱动重置、WARP 透明窗口合成错误（#10715）、GPU 适配器找不到（#8144）等导致候选窗消失/迟到/花屏；即使有 `CpuPainter`，整个 runtime/窗口/合成栈仍比 GDI 的 `CreateWindowEx + BitBlt/TextOut` 重得多。
  2. **启动与内存预算**：Rune 文本窗口基线 22–70 MB 私有工作集（官方自测）、冷启动涉及着色器/管线缓存；候选用 Imee 常驻进程嵌入会把 +20 MB 级内存和 GPU 设备带进输入法宿主。语音浮窗相对宽松，但同样不必要。
  3. **进程/线程与焦点隔离**：Imee 候选窗是 IMM32 候选列表坐标（`CANDIDATEFORM`）与无激活窗口；Rune overlay 是独立 Rune runtime，需要与 Imee 原生消息循环共用/协调，`WM_IME_*` 与 `WS_EX_NOACTIVATE` 的窗口子类/焦点语义叠加会放大 bug 面。**没有证据表明有人用 Rune 写 IME 候选窗。**
  4. **投入产出**：候选窗/语音浮窗的 UI 复杂度低（文字列表/图标/动效），重写为 Rune 不会带来设置页那种组件收益。
- 结论：**保持原生 Win32+GDI**。若未来要做语音浮窗的新视觉，可单独评估 Rune `App::overlay` 作为独立进程/独立窗口的**非 IME** HUD（预渲染/静态图/轻量文本），但不要动候选窗，也不要把它并入输入法核心路径。

### 6.4 替换成本与风险汇总【推断】

| 项 | 评估 |
|---|---|
| 重写成本 | 设置页 3,977 行 + AI 面板 3,285 行；egui→Rune 模式差异大（保留树/显式 key/队列化 handler/样式 DSL）。粗估 **8–14 人周**达到当前功能与稳定性（不含候选窗；不确定性高，需 PoC 校准）。 |
| 持续升级成本 | 2 个月 2,530 条变更、无 release、只能钉 git rev；每次 bump 需读 CHANGELOG、处理字段/行为变化、重跑 IME/中文/无障碍回归。**【推断】至少每 2–4 周 0.5–1 人日**，遇到 wgpu→DX12 这类重构则翻倍。 |
| 供应链/合规 | MIT 为主，但 `rune-text-fonts` 为 **MIT AND OFL-1.1**（Inter/IBM Plex Mono），`rune-highlights` **MIT AND Apache-2.0**，`rune-svg` **MIT AND BSD-3-Clause**，`THIRD_PARTY_NOTICES.md` 另列 KaTeX 字体（OFL-1.1）、Chromium 光标位图（BSD-3-Clause）、windows-rs 派生绑定（MIT）；Bundled fonts/高亮 grammars 各自带 license 文件。**MIT 不覆盖这些第三方资产**，分发需保留声明/OFL 义务（不是 copyleft 级风险，但需法务清单）。未做法律意见。 |
| 技术风险 | Windows IME（IMM32 非 TSF；12-09 才修两处严重 bug）；UIA/NVDA 12-22 仍有 open；WARP/旧 GPU 兼容；1x 中文雅黑渲染质量；`default-features=false` 回退陷阱；`WM_COPYDATA`/raw wndproc 未核实；文档漂移导致误用；大依赖树（10,892 `.rs`）的构建/审计负担。 |
| 组织风险 | 无 PR 通道、agent 维护、单公司主导、无 release/弃用策略；若 Anomaly 调整 OpenCode/Rune 投入，Imee 只能自行维护 fork。 |

---

## 7. 结论与建议

1. **总体结论：仅观察，当前不推荐用 Rune 替换 Imee 的 egui 表面。** 这是一个非常活跃、工程野心大、headless 测试理念先进、组件覆盖度令人印象深刻的项目，但截至 2026-12-22 它只存在了 **2 个月**、**没有任何 release**、crates.io **无 `rune-ui*`**、Windows 的 IME/UIA/GPU 兼容仍在每日修 bug、且不接受外部 PR。把 Imee 的设置/AI 面板迁过去是**用成熟度换观感与组件能力**，当前收益不足以覆盖输入法产品的稳定性风险。
2. **设置页**：可以批准 **限时 PoC**（见 §8），但不要立项为“替换”；PoC 若不能明显胜出（体验/开发效率/可维护性），继续 egui。
3. **AI 面板**：不推荐。若设置页 PoC 结果极好，可再做单独评估，但先把 `WM_COPYDATA`/图片粘贴/后台 HTTP 三件事验证掉。
4. **候选窗/菜单/托盘/语音浮窗**：**不推荐**，保持原生 Win32+GDI；尤其不要把候选窗接入 Rune/GPU 路径。
5. **何时重估**：crates.io 正式发布非 `dev` 版本并给出稳定策略；连续 1–2 个季度 Windows 中文 IME + NVDA/Narrator 无新开高优问题；OpenCode 之外出现可核实生产采用；Imee 自身出现 egui 无法绕过的需求（如富文本 Markdown/代码 Diff 内嵌、复杂虚拟表格）时，再评估“只在新窗口试用 Rune”。

---

## 8. 若做 PoC：最小范围、验收指标与止损条件

### 8.1 最小范围（建议 1–2 周，1 名工程师，独立分支/独立 crate，不动主分支）

- **只做一个只读+少量写回的设置子页**（例如“外观/字体与输入”页）：包含 1 个 `Select`、2 个 `Switch/Checkbox`、1 个 `Slider`、1 个单行 `TextInput`、1 个多行 `TextArea`、1 个 `Field` 错误态、1 个 `Dialog`、1 个原生文件选择（选字体或配置文件）、1 个后台任务进度（`rune::task::spawn` + 进度/取消）、1 个中文字体预览块（加载 `C:\Windows\Fonts\msyh.ttc` 或用户所选 TTF/TTC 并渲染一段中英混排）。
- 固定一个 **`dev` rev** 写入 `Cargo.lock`/文档；记录编译耗时、二进制增量（release，开/关 `tooling` 两种）、冷启动、内存。
- 明确**不做**：AI 面板、候选窗、托盘/多窗口、全设置页迁移、升级跟随。
- 同步做一个“对比基线”：当前 egui 设置页的可执行文件大小、冷启动到首帧/可交互、空闲与打开字体页后的私有工作集、中文渲染截图。

### 8.2 验收指标（量化，不达标即止损）

| 项 | 验收线（建议） | 测量方式 |
|---|---|---|
| 构建 | `x86_64-pc-windows-msvc` 上从干净 `CARGO_HOME`/目标目录可一次构建；记录冷编译墙钟时间，≤ **30 分钟**（超出需有解释） | 秒表/`cargo build --release --timings` |
| 二进增量 | 相对当前 `imee-gui` 可执行文件增量 ≤ **+15 MB**（理想 ≤ +8 MB；先测基线再定） | 文件大小对比，记录 `tooling` 关/开与 `default-features` 取舍 |
| 启动 | 冷启动（清系统文件缓存不算）到窗口可交互 ≤ **500 ms**；首帧可见 ≤ **200 ms** | ETW/`Instant` 埋点 + 录像逐帧 |
| 内存 | 设置子页稳定后私有工作集 ≤ **100 MB**（egui 基线 + 不超过 2×） | 任务管理器/`Get-Process` 多次采样 |
| GPU 兼容 | 实机通过：① Intel 集显 ② NVIDIA 独显 ③ RDP 或 Windows VM（WARP/软件）④ 纯 CPU（`RUNE_CPU_FIRST` / 关 GPU 回退）均能显示并可操作、无崩溃/花屏；连续 30 分钟操作无 DeviceLost | 实机/VM 手工 + 日志 |
| 中文渲染 | 微软雅黑（系统回退）与至少 1 个用户自带字体：100%/125%/150%/200% DPI 下无豆腐块、无截断；1x 下竖笔均匀性可接受（对照 #9281）；中英混排、标点挤压/换行符合预期 | 截图人工评 + 字体测试串（简/繁/生僻字/标点/emoji） |
| 中文 IME | **微软拼音**（首要）、至少 1 个第三方主流输入法：单行与多行 `TextInput/TextArea` 中输入拼音，预编辑串正确显示、候选窗跟随光标且不跑到屏幕左上角、上下翻页/数字选词、空格/回车提交、Esc 取消、退格、全角标点、中英切换、长句、带 emoji 的提交、失焦/点击中断、reconversion（可行时）全部正常；**不能出现丢字、重复提交、光标错位、卡预编辑** | 手工用例表（≥15 条）+ 全程录屏；尽量用 Windows 自带输入法 + 搜狗/微信输入法各测一轮 |
| 键盘/焦点 | Tab/Shift+Tab 顺序、Enter 提交、Esc 关闭 Dialog、Slider 方向键、快捷键（Ctrl+S 等）与 IME 组合不冲突 | 手工 + headless 脚本 |
| 无障碍 | Narrator（+ 可装 NVDA）能读出每个表单的 role/名称/值/错误；TextArea 的 caret/选区可读；高对比度主题下可辨；Tab 焦点可见 | 手工 30 分钟剧本；已知 #11623/#11206 风险需记录 |
| 剪贴板 | 纯文本/HTML 粘贴正常；若 PoC 不含 AI 面板可不测图片粘贴，但需在报告中确认“未验证” | 手工 |
| Agent 回归可行性 | `--snap`/`--tree`/`--script` 能在无窗口/无 GPU 环境（或 Linux CI）产出稳定 PNG/树，diff 可接受 | CI 试跑 1 个 headless 测试 |

### 8.3 止损条件（满足任一条即停止投入、保留 egui）

1. 固定 rev 在目标 Windows 11 + MSVC 环境干净构建失败，或 > 30 分钟仍无法解决（如 GNU/MSVC 链接、raw-dylib、缺 Windows SDK 组件）。
2. 微软拼音在 `TextArea` 中出现**丢提交/预编辑错位/候选窗定位严重错误/崩溃**，且 3 个工作日内无法定位或上游无响应；或出现阻塞级问题（如输入法在 Rune 窗口内完全无法启用）。
3. RDP/VM/WARP 或某一目标 GPU 上花屏/无法启动/DeviceLost，无法靠 `CpuFirst`/回退规避。
4. Narrator/NVDA 对核心表单不可读或焦点陷阱，短期无解。
5. 冷启动 > 1 s、二进增量 > 25 MB 或内存 > 150 MB（明显超过 egui 基线 2× 且无优化路径）。
6. 在 PoC 期间跟随一次 `dev` 升级就造成 > 0.5 人日修复或需要改公开 API 用法 ≥ 3 处（说明升级成本不可控）。
7. 发现 `WM_COPYDATA`/自定义 Win32 消息在当前 rev 无法安全集成（对 AI 面板是硬阻断；对设置页则记录为未来风险）。
8. 到 2 周仍无法拿出“比 egui 明显更好”的证据（观感/开发效率/组件能力至少一项有可展示优势）。

---

## 9. 未核实 / 待查清单（诚实边界）

- 【未核实】**干净构建时间、最终二进制绝对体积、冷启动毫秒数**：官方/源码仅有相对量（tooling 3.48 MB 差值、内存表）与 `launch-floor` 埋点，本次未 `cargo build`。
- 【未核实】**#9281、#8144、#10715、#11623、#8958、#8926 等 issue 正文与修复 commit**：core API 共享配额耗尽，仅有 Search API 标题/状态/日期；#5049/#5050 读到正文（配额最后两次）。
- 【未核实】**真实微软拼音/搜狗/微信输入法的端到端人工测试**：源码里 IMM32 桥与单测是真实存在的，但是否在真实输入法上完全正常只能靠 PoC 实机验证；#5049/#5050 是 12-09 的真实缺陷，当前 12-22 代码已重构，修复效果未独立验证。
- 【未核实】**Windows 彩色 emoji（COLRv1/ZWJ）实际渲染质量**；DirectWrite 回退与 `msyh.ttc` 快路径之外生僻字/繁体/日文/韩文覆盖。
- 【未核实】**AI 面板所需的图片粘贴、`WM_COPYDATA`/自定义 wndproc 扩展、HTTP 客户端集成**是否有官方支持路径；`rune-http` 未读。
- 【未核实】**repo tags/releases 页面逐项枚举**；无 `rune-ui` crates.io 记录为 API 404 直接核实。
- 【未核实】**第三方生产采用**：搜索范围有限（未做全 GitHub 代码搜索）；`awesome-rune` 未找到；OpenCode 桌面端是否已迁移到 Rune 未核实。
- 【未核实】**`rune-register` 实现细节**（是否 linkme）；**`rune-justify` 与 HarfBuzz/Parley 在复杂脚本上的质量差距**；**Bidi 文本**支持程度（源码有 `El::dir`/`dir_by_paragraph`，完整 UAX #9 实现未核实）。
- 【未核实】**高对比度主题下所有 rune-kit 组件的视觉回归**；`default-features = false` 的**最小可用特性组合**与真实二进制大小。
- 【未核实】**许可证完整审计**：`THIRD_PARTY_NOTICES.md` 仅列 4 类，字体/高亮 grammars 的 license 随资产分发；未逐文件核对。

---

## 10. 主要来源（均访问于 2026-12-22）

- GitHub 仓库与 API：https://github.com/anomalyco/rune ；https://api.github.com/repos/anomalyco/rune （元数据：created/pushed/stars/forks/open_issues/license/default_branch）
- README：https://github.com/anomalyco/rune/blob/dev/README.md （`raw.githubusercontent.com/anomalyco/rune/dev/README.md`；`main` 与 `dev` 当前字节一致）
- 核心 crate 文档：https://github.com/anomalyco/rune/blob/dev/crates/rune/README.md ；https://github.com/anomalyco/rune/blob/dev/crates/rune/Cargo.toml
- 架构/变更/示例/CLI/许可：https://github.com/anomalyco/rune/blob/dev/ARCHITECTURE.md ；`/CHANGELOG.md` ；`/examples/README.md` ；`/crates/rune-cli/README.md` ；`/THIRD_PARTY_NOTICES.md` ；`/LICENSE` ；`/SECURITY.md` ；`/rust-toolchain.toml` ；`/Cargo.toml` ；`/Cargo.lock`
- 组件与 headless：https://github.com/anomalyco/rune/blob/dev/crates/rune-kit/README.md ；`/crates/rune-headless/Cargo.toml` ；`/crates/rune-kit-core/src/` ；`/crates/rune-register/`
- GPU：`/crates/rune-gpu/Cargo.toml`、`/crates/rune-gpu/src/lib.rs`、`/crates/rune-gpu/src/dx12/mod.rs`、`/crates/rune-gpu/src/dx12/device/loader.rs`、`/crates/rune-gpu/src/fallback.rs`、`/crates/rune-win-com/Cargo.toml`、`/crates/rune-vk-ffi/Cargo.toml`
- 文本/字体：`/crates/rune-text/Cargo.toml`、`/crates/rune-font/Cargo.toml`、`/crates/rune-text-fonts/Cargo.toml`、`/crates/rune-text-fonts/src/fonts/system_fonts/{direct_write.rs,windows_fast_path.rs,chinese.rs}`、`/crates/rune-justify/Cargo.toml`、`/crates/rune-unicode/Cargo.toml`
- 输入/IME/无障碍：`/crates/rune-win32/src/win32/ui/input/ime.rs`、`/crates/rune-win32/src/link.rs`、`/crates/rune-window/src/win32/ime/{mod.rs,candidate.rs}`、`/crates/rune-host/src/platform/ime/windows.rs`、`/crates/rune-a11y/Cargo.toml`、`/crates/rune-a11y/src/windows/`、`/crates/rune-core/src/system_prefs.rs`、`/crates/rune-window/src/win32/dark_mode.rs`、`/crates/rune-window/src/win32/state.rs`、`/crates/rune-host/src/overlay/options.rs`
- 体积/内存：`/examples/hello-floor/README.md`、`/examples/hello-400k/`、`/examples/launch-floor/`、`/docs/memory.md`
- 采用/热度：https://hn.algolia.com/api/v1/search?query=anomalyco%2Frune&tags=story ；https://github.com/anomalyco/opencode
- crates.io：https://crates.io/api/v1/crates/rune ；https://crates.io/api/v1/crates/rune-cli ；https://crates.io/api/v1/crates/rune-ui （404）；`rune-kit`、`rune_kit`、`rune-headless`、`rune_headless`、`rune-register`、`rune_register`、`rune-highlights`、`rune-mermaid`（均 404）；https://crates.io/api/v1/crates?q=rune-ui
- Issues（标题/状态来自 GitHub Search API `repo:anomalyco/rune is:issue …`；#5049/#5050 读到正文）：https://github.com/anomalyco/rune/issues/5049 、/5050 、/9281 、/8144 、/11623 、/8958 、/10715 、/8165 、/8926 、/9181 、/11206 、/11138 、/11121 、/9343 、/9766 、/11131 、/11509 、/10487 、/9862 、/9866 、/9641 、/3486 、/3399 、/3085 、/493 、/10117 、/10319 、/9719 、/11200 、/8120 、/1239 、/2763 、/67 、/8606 、/9227 、/8688 、/10121 、/8155

# Imee · 万象输入法

一款为 **万象词库（Wanxiang）** 而生的 Windows 原生输入法：底层就是真正的 **librime**，前端是独立实现的 **Text Services Framework（TSF）** 文本服务，候选窗和菜单由 Imee 自己绘制，不依赖小狼毫的界面，也不修改官方小狼毫或你的词库源目录。

![Imee 候选窗：真实由万象 Pro / librime 产生的 xi an 候选](docs/assets/tsf-candidates.png)

<p align="center"><sub>上图是 Imee TSF 候选窗在 RichEdit 中试打 <code>xian</code> 的早期实拍；候选、预编辑文本和注释全部来自运行中的 librime + 万象 Pro。0.15.0 的主题化候选窗、背景与壁纸实拍见下文与 <a href="docs/CANDIDATE-THEMES.md">CANDIDATE-THEMES.md</a>。</sub></p>

## v0.15.0（当前版本）：Rune 主界面与候选窗主题/背景系统

- **Rune 成为正式界面**：设置中心 `imee.exe`（7 个页面）与 AI 写作助手 `imee-ai-host.exe` 已由 eframe/egui 迁到 **Rune**（`anomalyco/rune`，不是 crates.io 上的同名脚本语言）。当前 `Cargo.toml` / `Cargo.lock` 把它固定为 git 依赖 rev `080b6271e3f0d3e15b2d7c0a718265217a6a8084`；Rune 尚无正式 tagged release，首次从源码构建需能拉取该 git 依赖（或已有 Cargo 缓存/离线镜像）。当前依赖树已无 eframe/egui；最后一代 egui 实现（0.14.2）归档在 Git 标签 **`v0.14.2-egui-final`**。候选窗、菜单、托盘与语音胶囊仍是原生 Win32/GDI 与 Rust，不经过 Rune。
- **候选窗主题与背景**：原生 GDI 候选窗升级为四层共享 Token 的主题系统（配色/字体/形状/行为布局），内置 15 套主题与自定义主题；支持横排/双行/竖排、舒适/紧凑、五种选中态、注释词下/同行、序号、分页、品牌胶囊与底部提示。新增本地背景图片、跟随 Windows 桌面壁纸、安全柔光玻璃回退、Cover/Contain/Tile、预渲染模糊/主题蒙层、逐像素最差对比度自动可读性保护与 `.imeetheme.json` 主题包。Rune 设置页与原生宿主消费同一份 `ResolvedTheme`；详见 [docs/CANDIDATE-THEMES.md](docs/CANDIDATE-THEMES.md)，Rune 预览迭代与验收记录见 [docs/RUNE-PREVIEW.md](docs/RUNE-PREVIEW.md)。
- **事务式安装器**：检测到旧版先弹窗确认；新版本完整解压到安装目录同级的隔离 staging 目录并校验，再停止旧代进程、把旧目录改名备份、原子切换新目录并激活；任一步失败会自动回滚旧目录、重新注册旧 TSF 并启动旧托盘，`%LOCALAPPDATA%\Imee` 中的设置、词库、学习与模型数据不随程序目录切换。正式包写入版本标记 `BUILD-INFO.txt`（版本/渠道/提交），安装器同时兼容历史预览包的 `RUNE-PREVIEW.txt`。人工升级/回滚验收状态见 [docs/TESTING.md](docs/TESTING.md) 第 33 节。
- **验证边界**：规范四目标命令 `cargo test --offline -p imee-core -p imee-ui-host -p imee-gui -p imee-ai-host` 共 **143** 项通过（core 72 单元 + 10 集成、ui-host 24、gui 15、ai-host 22）；`cargo test --workspace --offline` 全量 **146** 项通过（另含 `imee-tray` 2、`imee-tsf` 1）。Rune 无窗口快照与真实 GDI 候选窗冒烟截图记录在 [docs/CANDIDATE-THEMES.md](docs/CANDIDATE-THEMES.md)。这些自动化/冒烟证据不等同于完整人工验收：真实模型流式写作、真实麦克风采音上屏、系统剪贴板图片、真实 TSF 文档写入，以及 0.15.0 正式包的就地升级与失败回滚，仍以 [docs/TESTING.md](docs/TESTING.md) 记录的“已验收/待验收”为准。
- **构建**：正式发布构建是 `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1`（根目录 `build.cmd` 为其包装）；`scripts/build-rune-preview.ps1` 仅用于历史 Rune 预览通道（0.14.3–0.14.5-rune.1），不是 0.15.0 的构建入口。详见[从源码构建](#从源码构建)。
- **0.15.0 产物与校验**：`dist/Imee-Setup-0.15.0-win-x64.exe` 与 `dist/Imee-0.15.0-win-x64.zip`，正式载荷 114 个文件；`BUILD-INFO.txt` 记录版本、`Channel: official main (Rune)`、提交与 `Built-UTC`。**最终字节数与 SHA-256 以随包 `.sha256` 侧车、Git 标签 `v0.15.0` 的发布说明为准**（文档本身会随提交进入载荷，因此不内嵌会随文档修订而循环变化的固定哈希）。egui 回滚包保存在 `dist/archive-v0.14.2-egui/`（构建产物，不入 Git），对应基线标签 `v0.14.2-egui-final`。完整记录见 [docs/TESTING.md](docs/TESTING.md) 第 33 节。

> 历史说明：下文 0.1.x–0.14.x 各节保留当时版本的功能与验证记录，其中 eframe/egui、TSF 进程内 GDI 回退、旧版本号（如 0.5.0 安装包）与预览通道措辞仅代表当时状态，不代表 0.15.0 现状。

## 为什么 YAML 现在真的变成了菜单

万象方案把输入开关写在 `*.schema.yaml` 的 `switches:` 里，例如 `ascii_mode`、`charset_filter`、`s2s/s2t/s2hk/s2tw` 等。官方 Windows 前端只接管其中一部分，菜单是否出现、出现哪些项取决于前端自己的实现；如果只把 YAML 文件放进目录，并不保证每个配置都被呈现在菜单里。

Imee 的做法不同：

1. 只读镜像你手动指定的万象目录，让 **librime 自己完成** `__include` / `__patch`、`.custom.yaml`、词典编译、Lua 加载与语法模型挂载。
2. 从编译后的有效方案读取 `schema.switches`（原始声明与 librime 合并后的结果都支持），并结合 `schema_list` 生成方案菜单。
3. 运行时通过 librime 的 `get_option` 查询每个开关的真实激活状态，通过 `set_option` / `select_schema` 执行菜单操作，再把新状态返回给菜单重绘。

本机实测的万象 Pro 菜单包含 **1 个方案入口 + 15 组开关**，其中包括三组多选一状态（原编码/有声调/无声调、注释关/辅助开/读音开、简体/通繁/港繁/臺繁）。菜单标题直接取自方案 `switcher.caption`（`「万象状态面板」`）。同一个 YAML 目录里的另外 5 个组件方案也被自动发现，可在设置里勾选启用并调整菜单顺序。

![Imee 实时状态菜单，全部开关由万象 YAML 生成](docs/assets/tsf-menu.png)

| Rune 设置 · 主题中心与实时预览 | Rune 设置 · 背景与质感 |
| --- | --- |
| ![Rune 设置：主题中心](docs/assets/candidate-themes/settings-theme-center.png) | ![Rune 设置：背景与质感](docs/assets/candidate-themes/settings-background-preview.png) |
| ![Rune 设置：万象词库](docs/research/gui/assets/rune-library-parity.png) | ![Rune 设置：运行诊断](docs/research/gui/assets/rune-diagnostics-parity.png) |

> 上图为 Rune 真实渲染的设置界面，来自 0.14.x 预览迭代的无窗口确定性快照/实拍；0.15.0 沿用同一 Rune 界面实现（截图中的版本号与引擎状态为当时测试环境）。主题/背景与原生候选窗实拍见 [CANDIDATE-THEMES.md](docs/CANDIDATE-THEMES.md)，AI 面板与迁移对齐范围见 [Rune 迁移报告](docs/research/gui/rune-migration-report.md)。0.1.x–0.14.2 egui 时代的 `docs/assets/settings-*.png` 仅作历史对照，不再代表当前界面。

## 已实现的功能

- **真实 Rime 引擎**：动态加载 `rime.dll` 的稳定 C API（`rime_get_api`、`RimeProcessKey`、`RimeGetContext` 等），不是重新实现拼音或解析词库。
- **手动指定万象路径**：设置界面「浏览文件夹…」、`settings.json` 或 CLI `--wanxiang` 均可；默认自动发现 `%APPDATA%\Rime`，也支持任意位置（含中文路径）。
- **兼容万象词库**：Pro/Base 方案、递归 YAML 补丁、Lua 模块（`lua_processor@`、`lua_translator@` 等）、OpenCC、`.gram` 语法模型、词典与用户词库全部由 librime 原生加载。本机实测加载了 16 个词库文件、28 个 Lua 脚本和 380 MiB 语法模型，`/wx` 万象版本指令产生 Lua 候选。
- **不破坏源词库**：Imee 只读取源目录；所有编译产物与用户学习数据写入 `%LOCALAPPDATA%\Imee\rime`。同卷的大文件（`.gram`、词典、Lua 数据、OpenCC）使用 NTFS 硬链接复用，不重复占空间；也可跨盘复制。
- **由 YAML 生成的动态菜单**：``Ctrl + ` `` 或右键候选窗呼出；方向键/Enter/Esc 与鼠标点选均可用，选择动作实时作用于 Rime 会话。
- **自绘候选项与主题中心**：原生 GDI 候选窗支持四层共享 Token、15 套内置主题与自定义主题、横排/双行/竖排、舒适/紧凑、五种选中态、注释词下/同行、序号、分页、品牌胶囊与底部提示；候选缩放 80%–140%，支持候选序号、预编辑、点击上屏与自动避开屏幕边缘。外观页可导入/导出 `.imeetheme.json`，并设置本地背景图片、跟随桌面壁纸或柔光玻璃安全回退，以逐像素最差对比度保护文字可读性。详见 [docs/CANDIDATE-THEMES.md](docs/CANDIDATE-THEMES.md)。
- **Rune 设置与 AI 面板**：`imee.exe` 设置中心（通用、万象词库、方案与菜单、外观与交互、语音输入、AI 输入、运行诊断）与 `imee-ai-host.exe` AI 写作助手由 Rune 绘制；AI 面板保留全局热键、流式预览、图片粘贴、语音输入与原生文本提交，由托盘监督生命周期。
- **解耦的进程架构**：TSF DLL 很薄，只做系统集成、输入捕获、光标与提交端口；候选窗由独立原生宿主 `imee-ui-host.exe` 绘制，重型 Lua/词典/语法模型运行在独立的 `imee-engine.exe` 中，避免把 Rime 状态带进宿主应用。
- **部署后可验证**：部署流程最后会启动真实会话试打并检查候选、开关数量和 Lua；失败时保留 Rime 原生日志供诊断。

## 安装与启动

### 方式 A：双击图形安装程序（推荐）

发布产物 **[Imee-Setup-0.15.0-win-x64.exe](dist/Imee-Setup-0.15.0-win-x64.exe)** 是单个约 58 MiB 的安装程序，已内嵌全部程序（含 Rune 版设置中心与 AI 面板）、librime 运行库与共享数据，不需要先解压压缩包，也不需要联网下载组件。精确字节数和 SHA-256 见同目录 `.sha256` 侧车及标签 `v0.15.0` 说明。

![Imee 图形安装程序：选择安装目录和万象词库目录](docs/assets/setup-paths.png)

1. **双击 `Imee-Setup-0.15.0-win-x64.exe`**。程序清单声明了 `requireAdministrator`，Windows 会先显示 UAC 管理员确认；选择「是」继续。写入系统输入法列表必须经过这一步，安装器不会绕过 UAC。
2. **指定目录**。第一张页面同时提供两个可编辑路径和「浏览…」文件夹选择：
   - **安装目录**：默认 `C:\Program Files\Imee`，可改成任意独立目录（不能是磁盘根目录、Windows 系统目录，也不能与万象源目录重叠）。
   - **万象词库目录**：已有有效 Imee 配置或 `%APPDATA%\Rime` 万象词库时自动填入（绿色提示）；全新安装没有现有词库时推荐可写的托管位置 `%LOCALAPPDATA%\Imee\wanxiang`，也可改成其他不存在或空的目录，程序安装完成后再在 Imee 设置 →「万象词库」下载官方词库。已有个人目录只读使用；非空且非万象的目录会被拒绝。橙色/红色提示会即时校验路径；错误目录不会被写入。
   - 可选「登录 Windows 后自动启动 Rime 引擎」和「创建桌面快捷方式」，默认勾选。
3. **点击「开始安装」**。进度页会逐步显示：把新版本解压并校验到隔离目录 → （升级时）确认旧版、停止旧进程并原子切换目录 → 注册系统 TSF → 写入登录启动项/快捷方式 → 由 librime 部署真实词库 → 在普通用户完整性下启动后台引擎、托盘、语音服务与 AI 助手。首次部署通常约 30–60 秒，请保持窗口打开。
4. **完成页直接给出切换快捷键**。看到成功标记和绿色状态后，按 `Win + Space` 选择 **Imee 万象输入法** 即可打字；点击「启动 Imee 设置」可打开图形设置，之后可从桌面快捷方式再次打开。

安装器内部实际执行的关键动作：

| 阶段 | 实际动作 |
| --- | --- |
| 隔离解压与校验 | 将内嵌载荷解压到安装目录同级的隐藏 `.Imee.imee-staging-<guid>`，不触碰正在运行的旧版本；校验主程序、引擎、托盘、UI 宿主、语音、AI、CLI、TSF、`rime.dll`/`data`、唯一 x86 TSF、版本标记 `BUILD-INFO.txt`（兼容历史预览包的 `RUNE-PREVIEW.txt`）与载荷总大小 |
| 升级确认与停止旧代 | 若所选目录或注册表/COM 指向已有 Imee，先弹出 Yes/No 确认框显示旧版本号与目录，选 No 不做任何改动；确认后先停旧托盘监督进程，再请求旧引擎优雅退出，随后停止 AI/语音/UI 宿主/设置窗/引擎，等待该目录全部受管进程退出，并调用旧 CLI 注销旧 TSF；按可执行文件路径精确匹配，不改其他目录程序 |
| 原子切换 | 旧目录改名为同级 `.imee-backup-<时间>`；若改名因文件被占用失败，只检查并受控重启确实加载了旧目录组件的 Explorer（任务栏短暂闪动后自动恢复），不杀 QQ/微信等第三方；随后把已校验的新目录 `Directory.Move` 到安装位置 |
| 注册输入法 | `imee-cli register-tsf` 写 HKLM x64 COM InprocServer32；调用官方 `ITfInputProcessorProfileMgr::RegisterProfile` 登记「Imee 万象输入法」（zh-CN，启用）；调用 `ITfCategoryMgr` 注册 TIP/键盘分类；调用 Windows `input.dll!InstallLayoutOrTip` 加入当前用户输入法列表 |
| 自动启动 | 勾选自动启动时，`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 写入 `ImeeEngine`、`ImeeTray`、`ImeeVoice`、`ImeeAi` 与 `ImeeUiHost`（UI broker）；不替换其他输入法 |
| 部署词库 | `imee-cli deploy --wanxiang "<所选目录>" --no-start`：只读镜像、生成本地工作区、librime 编译、试打验证并写入用户设置；没有有效词库的首次安装只保存推荐位置，由设置页引导下载官方词库 |
| 启动运行 | 通过 Windows Explorer 以当前交互用户的普通完整性启动引擎、托盘、语音服务与 AI 助手，避免长期运行管理员权限的输入法后台；随后即可输入 |
| 失败回滚 | 激活阶段任一步失败：停止该目录的新进程、把不完整新目录移至 `.failed-<时间>`、将备份改回原安装目录、调用旧 CLI 重新注册旧 TSF 并启动旧托盘；个人数据与源词库不受影响。成功激活后才清理备份；若旧组件仍被第三方进程加载，备份可暂时保留，重启后手动清理 |

安装完成后可用 `%LOCALAPPDATA%\Imee\logs\engine.log` 与安装目录的 `imee-cli.exe status` 检查运行状态。若某阶段失败，安装器停留在可读的红色错误页并显示日志与回滚结果，可「返回修改」或「重新尝试」，不会把失败伪装成成功。事务式升级/回滚的构建与人工验收边界见 [docs/TESTING.md](docs/TESTING.md) 第 33 节及 [docs/RUNE-PREVIEW.md](docs/RUNE-PREVIEW.md) 的历史记录。

![安装进度页面](docs/assets/setup-progress.png)

![安装完成页面与快捷键提示](docs/assets/setup-done.png)

> 上方三张安装器截图为早期 0.5.0 时代 **界面预览构建（`DEV_PREVIEW`）** 的实拍，仅用于示意向导页面流转；0.15.0 正式安装器不包含预览分支，会真实执行上表的事务式解压校验、目录切换、系统注册与部署，页面阶段与日志文案以当前版本为准。完整边界见 [TESTING.md](docs/TESTING.md)。

### 从旧版原位升级

直接双击新的 `Imee-Setup-0.15.0-win-x64.exe` 即可，不需要先卸载旧版，也不需要重新选择目录：

- **检测与确认**：安装器同时检查所选目录与注册表/COM 指向的已有安装；发现旧版时弹窗显示旧版本号与目录，说明将继续升级并保留个人数据。默认按钮为「否」，选「否」不会对系统做任何改动。
- **先隔离准备，再切换**：确认后先把新版本完整解压到同级隐藏 staging 目录并校验，此时旧版本仍在运行；校验通过才停止旧代进程、注销旧 TSF、把旧程序目录改名备份并把新目录原子切换到安装位置。旧版自删除卸载脚本不再执行，由新安装器统一负责清理与回滚。`%LOCALAPPDATA%\Imee` 中部署好的词库、学习数据、`state\options.json`、设置与模型全部保留；已选万象目录沿用原有设置。
- **桌面持锁处理**：Windows 会锁住已被应用加载的 TSF DLL（例如已经激活过 Imee 的 Explorer、QQ 或终端宿主）。若旧目录改名被占用，安装器只受控重启确实加载旧目录组件的 Explorer（任务栏短暂闪动后恢复），不关闭 QQ/微信等第三方；若仍被锁住则明确失败，旧目录保持原样。TSF 部署到 `System32`/`SysWOW64` 的文件名同时带包版本与内容摘要（例如 `imee_tsf_0_15_0_<sha256前16位>.dll` 和 `..._x86.dll`），因此即使重新构建同一版本，也不会尝试覆盖仍被 Explorer/QQ/SearchHost 映射的旧 DLL；旧 DLL 留给原进程，新启动或重启后的宿主解析到新的内容寻址 DLL，不需要注销 Windows。部署时先写入同目录临时文件再原子改名，避免部分写入。
- **失败回滚**：注册、部署或启动新版本任一步失败时，安装器停止新进程、保留失败目录、把备份改回原安装目录并恢复旧 TSF 注册与旧托盘；错误页会报告回滚结果。相关构建/预览证据见 [docs/TESTING.md](docs/TESTING.md) 第 33 节与 [docs/RUNE-PREVIEW.md](docs/RUNE-PREVIEW.md)。
- 安装结束页会重新启动新引擎、托盘、语音服务与 AI 助手；随后可以用 `imee-cli saved-options` 查看旧状态是否已保留。

### 用快捷键切换输入法

### 0.1.3：右键快捷菜单、托盘与热重启引擎

- **候选窗右键**不再直接铺开长面板，而是打开 Windows 原生快捷菜单：顶部「万象拼音 PRO · 中文/英文」子菜单按编译后的 YAML 动态生成全部开关；二态项显示复选标记，三态/四态组（原编码/声调、注释模式、简繁）自动成为单选二级菜单。无候选时仍用 ``Ctrl + ` ``（也列在菜单第一项）打开完整状态面板。
- 菜单操作包括「打开状态面板…」「打开 Imee 设置…」「重启引擎」「重载界面与配置」。重启会先取消当前未上屏的 preedit、优雅停止并拉起新引擎，下一次按键自动重连；已经上屏的文字、用户词库和持久化开关不受影响。重载会重新读取配色、字号、注释配置并重建会话。
- 新托盘宿主 `imee-tray.exe` 与候选窗共享同一份原生动态菜单。托盘右键打开菜单，左键打开设置；安装器将其加入当前用户登录启动项 `ImeeTray`，升级时会关闭旧托盘进程。Windows 默认可能把新图标收在任务栏 `^` 隐藏区，可在任务栏设置中固定显示。
- 引擎成为开关状态的发布中心：托盘、设置预览或右键菜单修改后，立即同步到同一方案所有仍存活的 TSF 会话，包括正在组词的会话，不需要切走再切回。原生快捷键仍由真实 librime 处理，变化后同样广播。
- `imee-cli restart` 可在不注销的情况下完成引擎热重启。升级 0.1.3 时已在 Explorer/QQ 等进程内加载的 **0.1.2 TSF DLL 不能在原进程内热替换**，正常退出该应用后新进程就会加载版本化的 `imee_tsf_0_1_3.dll`；不需要注销 Windows。为何仍有一轮宿主更新、以及后续把可热更新 UI 完全移出 TSF 的方案，详见 [架构说明](docs/ARCHITECTURE.md)。

### 0.1.4：独立候选窗宿主，可热替换界面进程

- 新增 `imee-ui-host.exe`：候选窗、预编辑、拆字注释、完整 ``Ctrl + ` `` 状态面板全部由这个可随时结束的独立进程用 Win32/GDI 绘制；TSF DLL 只负责按键、Rime 会话与文字提交。
- TSF 与宿主通过标准输入/输出的 JSON 行通信。候选索引、面板点击的语义命中结果从宿主回传，TSF 再调用引擎并提交到应用；宿主不直接访问 TSF 文本上下文。
- 真实 TSF 回归：独立宿主绘制 `ni` 后点击第二候选，应用文本为「泥」；宿主绘制完整状态面板后点击「拆分开」，引擎日志记录 `chaifen_switch = 1` 并持久化。
- 热替换实测：同一次 TSF 宿主进程保持 PID 4016、DLL 不重新加载；结束旧 UI 宿主 PID 10116 并替换磁盘上的 `imee-ui-host.exe` 后，下一次输入自动拉起新宿主 PID 12056 并正确显示「哈 / 蛤 / 钶 / 虾 / ha / 黑暗」及拆字注释。无需注销、锁屏或重启 TSF 宿主。
- 打包版本为 **0.1.4**，包含固定校验的 vendored Rime 运行库、稳定桥接与独立宿主；安装器会停止同目录旧宿主后换新。

### 0.1.5：Windows 本地离线语音输入（实验功能）

- 候选窗右键菜单新增「离线语音输入（本地识别）…」。选择后取消未上屏的预拼写，启动本地语音线程；识别出一段话后通过原 TSF 文本提交路径写入当前应用，不经过剪贴板。
- Windows 版使用系统已安装的 `System.Speech` 中文听写引擎 `zh-CN`（本机为 `MS-2052-80-DESK`），音频直接进入系统离线识别器；Rust 代码不创建网络连接、不上传音频或识别文本，也不下载模型。识别器所在系统可能按语言包存在差异。
- `imee-cli voice-check` 只验证识别器、中文模型与听写语法能否加载，不打开麦克风。实际语音识别走默认录音设备，最长等待约12秒；未检测到麦克风或没有可识别语音时只写 `tsf.log`，不会插入错误字符。为保护隐私，自动化未在无人授权下录 ambient 音频；端到端真实说话准确率与麦克风权限仍需用户试用确认。
- 这是 Windows 系统离线识别方案，不是云端或本地大模型；Android 的离线 ASR 与跨平台 `imee-voice` 后端仍未实现。托盘菜单有意不提供语音项，因为它无法直接把结果提交进当前 TSF 上下文；请在候选窗右键使用。
- 0.1.6 新增 `imee-cli voice-transcribe --wav <文件>`：对本地 PCM WAV 完全离线识别，不访问麦克风或网络。验收用本机 Microsoft Huihui Desktop 合成「今天天气很好」WAV，经 Imee 的 `System.Speech` 后端识别，实际输出逐字为「今天天气很好」（6字，exit0）。合成语音证明音频解码→离线识别→文本输出链路真实工作，不等同于真实麦克风与所有口音噪声场景的准确率验收。

### 0.1.7：已打开窗口即时换肤与候选字体

- 修复设置已保存但已激活窗口不跟随：TSF 每次路由按键前重新读取 `settings.json`，候选窗下次候选/菜单重绘即使用新配色、字号、注释开关、字体，无需重开 QQ/DSH 或重新切换输入法。窗口空闲时不主动重绘，按下一次键即刷新。
- 修复安装完成后托盘未立即启动：0.1.6 安装器用 `explorer.exe "<tray>" --home ...` 启动时附加参数被 Shell 当成路径，进程根本没创建；0.1.7 通过 Explorer 仅传递带引号的 exe 路径，托盘自行使用默认 `%LOCALAPPDATA%\\Imee`，与登录启动项一致。托盘右键菜单仍是原生动态菜单；无需照搬微信输入法的独立悬浮工具条，避免重复占用屏幕。
- 新增候选字体设置：外观页列出系统 GDI 字体族，可搜索选择，也可通过「从字体文件导入…」选 `.ttf/.otf/.ttc/.otc`。导入只把字体复制到 Imee 安装目录的 `fonts\\` 并私有加载，不写入系统字体目录、不修改源字体；字体族名从 OpenType `name` 表读取。候选正文、预编辑、注释、菜单标题使用选择字体，符号和数字标签保留专用回退字体。
- 字体选择与导入路径持久化在 `settings.json` 的 `candidate_font` / `candidate_font_path`。导入失败（非字体、过大、目录只读）给出明确提示，不改变当前设置。

### 0.1.8：高分屏/Electron 宿主的跟随与清晰度修复

- 根因：`imee-ui-host.exe` 未声明 DPI 感知，进程为 `DPI_AWARENESS_UNAWARE (0)`、窗口 96 DPI；DeepSeek Harness 是 Chromium Per-Monitor-V2 `(2)`、144 DPI。TSF 给出的光标矩形是物理像素，但 unaware 宿主把坐标当逻辑像素，再由 DWM 按 150% 位图放大。结果 DSH 中候选框被移到物理 `(1494,1706)`，落在 DSH 窗口底部之外；字体和边框被位图拉伸而发虚、变大。旧版 DSH 进程加载的内嵌 TSF 在 DSH 自身 aware 进程中绘制，所以它以前没有这个外部宿主问题。
- 0.1.8 在创建任何窗口前调用 `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`，直接用物理像素绘制；按 `GetDpiForWindow(hwnd)/96` 计算有效缩放，应用到字体、内边距、行高、圆角、最小宽度、工作区夹取和菜单命中测试。150% 时以真实 33px 字体和186px候选高度直接绘制，不再先按96 DPI画再放大1.5倍。100%/125%/150%以及不同候选字体都有独立几何，不改变各用户原有配色和字体配置。
- 保留 `imee-ui-host.exe` 可热替换：已安装 0.1.7 的进程加载的是稳定桥，安装 0.1.8 后可仅替换宿主并重启它；新启动或新激活的宿主才使用新版 DPI 代码。

### 0.1.9：指向万象官方仓库、下载到指定目录与检查更新

- 万象词库页新增「官方万象词库 · 下载与更新」。上游固定为 `github.com/amzxyz/rime-wanxiang` 的稳定 GitHub Releases；可选官方 Pro（自然码/小鹤/万象/首右/首右+/虎码/墨奇/五笔/汉心辅助码包）、Base、Lite、Pure 共 12 种发行版，默认推荐 Pro 自然码辅助 `zrm-fuzhu`。包名选择的是**辅助码词库**，基础双拼映射须独立配置；0.2.0 修正了0.1.9把包名误当作完整双拼方案的问题。
- 「使用默认托管目录」指向 `%LOCALAPPDATA%\\Imee\\wanxiang`；也可用「浏览文件夹…」或输入另一个空目录。「从官方下载并安装」下载所选完整配置包及 `amzxyz/RIME-LMDG` 的必装简体 LTS 语法模型 `wanxiang-lts-zh-hans.gram`（当前约 366 MiB），校验官方 SHA-256 与大小后解包，再自动保存路径、交给 Rime 部署并重启引擎。
- 「检查官方最新版本」只查询 GitHub API，列出最新稳定版和语法模型信息，不更改本地文件。托管目录内的 `.imee-wanxiang.json` 记录发行版本、release tag、资产与逐文件 SHA-256；新版通过 tag、资产摘要或语法模型摘要判定。
- **保护已有词库**：已有个人目录（包括自动检测的 `%APPDATA%\\Rime`）不是托管目录时拒绝覆盖，仍可只读使用。托管目录内更新时只覆盖官方文件；用户修改过的官方文件（当前 SHA-256 不同于安装时记录）被保留并在结果中报告，不会悄悄丢失；摘要相同的语法模型不重复下载。
- 下载只允许固定官方 HTTPS 仓库资产 URL，不执行压缩包内脚本。压缩包只通过系统 `tar.exe` 解包到临时目录，验证结构后才写入目标；`.imee-*` 元数据不会被镜像到 Rime 工作区。更新过程中断不会把未校验归档当作新版本。
- 命令行：`imee-cli wanxiang-check [--json]`、`imee-cli wanxiang-install --dir <目录> --edition <id> [--json]`。下载与校验可后台运行，GUI 保持响应。

### 0.2.0：分开选择辅助码发行包与基础双拼方案，修复小鹤双拼仍按自然码切分

- 2026-12-20 实际检查用户托管目录 `<rime-user-dir>`：清单为 `edition=flypy-fuzhu`、官方 tag `v18.4.1`，但根目录没有任何 `*.custom.yaml`，官方 `wanxiang_pro.schema.yaml` 的 `speller/algebra` 是 `/pro/自然码`。因此输入 `gw` 得到「挂」（自然码：挂=gw、给=gz），而小鹤双拼应为 给/gei=`gw`、挂/gua=`gx`。这是 Imee 0.1.9 下载集成没有执行官方初始化造成的，用户没有配错按键。
- 官方 Pro ZIP 文件名里的 `zrm/flypy/wx/...-fuzhu` 表示辅助码词库类型；所有完整包内置模板默认 `/pro/自然码`，所以 `flypy-fuzhu` 不等于已启用小鹤双拼，也不代表只能用某一种双拼。上游通过输入 `/flypy` 由 Lua 修改五份根目录 custom 文件中的 base algebra，同时保留 `/pro/直接辅助` 等辅助规则。
- 0.2.0 在下载更新界面把「官方辅助码包」与「基础方案」分为两个下拉框。基础方案支持官方 `set_input_types.lua` 的全部16种名称：小鹤双拼、自然码、全拼、微软双拼、搜狗双拼、智能ABC、紫光双拼、拼音加加、国标双拼、乱序17、蓝天双拼、首道双拼、大牛双拼、万象双拼、自然龙、汉心龙。选择 `flypy-fuzhu` 时默认预选小鹤双拼，用户手动改选后不会被覆盖。
- 新安装会从官方 `custom/` 模板生成根目录的五份配置（`wanxiang_pro`（或相应主方案）、`wanxiang_mixedcode`、`wanxiang_reverse`、`wanxiang_abbrev`、`wanxiang_phrase` `.custom.yaml`），只替换已知的基本拼音/双拼映射值；辅助规则、模糊音、其他用户设置不动。托管清单新增持久化 `scheme` 字段，0.1.9旧清单缺少此字段时安全视为未初始化；已有个人目录仍绝不会被改写。
- 已有0.1.9托管目录无需重新下载：选择基础方案后点击「仅应用基础方案到本地」，或运行 `imee-cli wanxiang-scheme --dir <托管目录> --scheme 小鹤双拼 --json`。它只修改/生成这五份配置、记录清单，随后 Imee 自动重新部署。`wanxiang-install` 也新增 `--scheme`；`flypy-fuzhu` 的默认基础方案改为小鹤双拼，其他包默认自然码。
- 已实际为用户的 `<rime-user-dir>` 写入小鹤配置并备份旧清单到临时目录。真实隔离部署的 librime 验证：`gw` →「给」、`gx` →「挂」、`gz` →「够/购/构/狗」（证明不再把 gz 当给）；附小鹤辅助码 `gwsk` →「给」，Lua `/wx` 扩展仍正常。

### 0.2.1：所有独立宿主统一物理像素尺寸，候选框不再按窗口 DPI 隐性放大

- 现象/实测：0.2.0 时 DSH 的独立宿主 PID46044 为 PMv2、144 DPI，`candidate_scale=1.0` 下候选窗物理 `1062×186`；QQ PID28824 仍映射旧版 `imee_tsf_0_1_2.dll` 在进程内绘制，虽同为144 DPI，旧渲染器不乘 DPI，物理窗 `739×108`。新宿主0.1.8起用 `candidate_scale × dpi/96 = 1.5`，正文22→33物理像素，所有内边距/行高一起放大；旧内嵌进程不跟随，造成同一全局设置下窗口观感不一致。
- 经用户选择方案 A：保留 PMv2 只为物理坐标正确和不经 DWM 位图拉伸，移除独立的 `dpi_scale` 乘数。实际缩放就是用户全局 `candidate_scale`：100% 正文22物理像素、注释12.5px，80%–140% 对所有新宿主按相同比例缩放字体、间距、圆角、阴影/换行边界和命中测试。Windows 150%/200% DPI 不再让同一设置在某个应用中额外变大；同一窗口下一次按键即跟随全局滑杆，无需按应用设不同倍率。
- 保留框宽由候选文字决定、显示注释时增加注释行高度；全局注释开关、字体、缩放相同的前提下各窗口几何一致。旧内嵌渲染器无法替换代码，正常重启一次后才跟随全部新设置；稳定桥已加载的 DSH 可在安装器替换/重启旧宿主后由下一次输入拉起0.2.1紧凑宿主。
- 隔离144 DPI真实主机验证（新宿主 awareness仍2）：微软雅黑默认、显示注释、`candidate_scale=1.0` 输入`ni`窗口物理`693×124`，字形、圆角、阴影清晰；同一活动进程/宿主不改任何DPI状态，将全局缩放保存为1.25后下一键同一候选几何为`847×155`（高度比例1.25、宽度按文本取整约1.222）。对比旧新213%的旧框物理高度186，统一基准明显收紧，并与旧QQ紧凑观感接近；要求严格一致仍需让旧QQ正常重启迁移。

### 0.3.0：稳定的 Thin-TSF 架构，外观/字体由可热换渲染器直接读取

- **真正的所有者分离**：`imee-core::appearance::RuntimeAppearance` 定义并归一化统一外观（配色、候选窗缩放、注释开关、系统字体族、私有字体路径）。GUI 与独立 `imee-ui-host.exe` 直接读写同一份 `%LOCALAPPDATA%\Imee\settings.json`；TSF 桥不再决定某项新外观如何渲染，也不负责把未来每个新设置字段塞进 IPC。`RenderState` 原有字段只作为滚动升级时兼容旧宿主的冻结回退。
- **未来新增外观只改两处**：GUI/core 设置模型和独立渲染器。只要外观仍来自同一个用户配置，新增颜色、字体特性、圆角或排版规则都无需更新 TSF，也无需重载 QQ、Firefox、DSH。`RenderState.appearance_owner=2` 是附加标记；旧桥不发也可，新宿主始终自行读盘。协议继续保持 version 1 的字段可选、忽略未知字段原则。
- **即时配置生效**：外观页每次原子保存成功后发送注册的 `Imee.SettingsChanged.v1` Windows 唤醒消息，不携带外观数据。每个新宿主的隐藏顶层消息窗收到后自行重新读取统一设置；若候选窗或菜单正显示，立即重新加载私有字体、计算布局、重新定位并重绘，不需要输入下一个键、重启应用或切换输入法。即使唤醒发送失败，下一次 `Render` 仍会读盘，不会停留在旧配置。
- **私有字体实机验证并修正**：实际用未安装到系统的开源字体 ZCOOL XiaoWei（6,313,808 字节）验证。过程中发现导入曾优先保存中文本地化 name ID 16，GDI `CreateFontW` 无法按该名匹配而静默回退；已改为优先保存 Windows 英文 legacy name ID 1，并验证系统楷体 simkai 解析为 `KaiTi`、私有字体解析为 `ZCOOL XiaoWei`。独立宿主用 `AddFontResourceExW(FR_PRIVATE)` 加载自身设置的字体文件，系统字体目录未新增该字体。当前可见候选窗经广播后实际改用该字体，和真实 fallback 截图比较有 23,826 个不同像素；没有安装系统字体、没有粘贴/伪造输出。
- **兼容与迁移边界**：当前 DSH 的 `imee_tsf_0_1_7.dll` 已是外部宿主桥，安装 0.3.0 后可继续通过该旧桥启动真正的 0.3.0 新宿主，由新宿主自读全部外观并响应通知；旧桥不知道未来字段也没关系。仍映射 `imee_tsf_0_1_1.dll` 的 Firefox 与 `imee_tsf_0_1_2.dll` 的 QQ 把旧绘制代码装在自己进程里，需要各正常退出重开一次完成一次性迁移；无需注销 Windows。迁移后的普通外观变化热生效；若将来修改的恰是必需的进程内 TSF 桥逻辑本身，相关应用仍须重启，这是不可消除的系统边界。

### 0.4.0：升级配置、真实预览字体与 Rust/sherpa-onnx 本地语音输入

- **安装器升级读取现有配置**：Setup 先读取当前用户的 `%LOCALAPPDATA%\Imee\settings.json` 中 `wanxiang_path`，验证目录有效后显示为「读取自现有 Imee 配置」；优先于旧 `%APPDATA%\Rime` 自动探测。已有配置指向不存在/损坏目录时保留路径并红色告警，不静默改回旧小狼毫目录；手动更换才改源。
- **输入体验预览使用真实字体**：GUI 将用户选择的字体文件单独装入 egui 的 `imee-preview-user` 家族，只用于预览的候选正文、注释和预编辑文字，导航/控件保持固定 UI 字体。系统字体通过 HKCU/HKLM 的 Windows Fonts 注册表映射到文件，私有字体直接读取持久化副本；不能加载时明确显示回退原因。真实 144 DPI 桌面下已验证当前「霞鹜文楷等宽」从用户字体目录解析并显示为楷体风格预览。
- **本地离线语音**：新增独立 Rust `imee-voice-worker.exe`，官方 `sherpa-onnx` 2.0.4 crate 静态链接原生推理库，首版支持 SenseVoice Small INT8 CPU。`cpal`/WASAPI 采集单声道、重采样16 kHz、能量阈值/尾静音自动分段，离线解码后以语义事件交回稳定 TSF 桥的最终文字提交；不驻留 TSF DLL、不经过 Rime 引擎，也完全不调用 Ollama 或网络。
- **语音配置页**：侧栏新增「04 语音输入」。可设置启用、模型目录（默认 `%LOCALAPPDATA%\Imee\models\sense-voice-int8`）、语言（auto/zh/en/ja/ko/yue）、ITN 标点数字规整、CPU线程、最长聆听、静音结束时间、人声能量阈值和可选输入设备名；全部保存在 `settings.json` 的 `voice` 中，旧配置自动默认。页面提供官方模型下载按钮与本机麦克风测试，状态显示模型路径、识别文字和加载/采集/推理/总耗时。
- **官方模型按需获取**：点击后从 `k2-fsa/sherpa-onnx` 官方 `asr-models` 下载 `sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2`，固定校验163002883字节与 SHA-256 `7d1efa…d347e`，临时目录解包验证后复制到用户模型目录，不打包权重进安装器。模型许可证为上游 FunAudioLLM/FunASR 条款，详见官方包 LICENSE 与第三方说明。
- **边界**：每次右键候选菜单的语音动作启动独立子 worker，当前是单次识别（模型每次加载约1秒，尚非常驻预热服务）。已实测官方中文/英文WAV真实离线输出、官方模型完整下载/校验/解压及真实默认麦克风打开并采集2秒；未在真实麦克风前说中文并验证上屏准确率，需用户在设置页点「测试麦克风识别」或实际右键输入完成硬件/口音验收。

### 0.5.0：常驻热态语音服务、全局快捷键、悬浮麦克风/实时草稿

- **常驻服务**：`imee-voice-worker.exe serve`（无参数也进入 serve）作为单实例常驻语音服务：隐藏顶层窗负责全局热键与悬浮窗，独立工作线程预热 SenseVoice Small INT8 并持有常驻 Engine。设置文件变化时重新读取热键/启用状态，并为空闲服务重建模型配置。安装器写入当前用户 Run 项 `ImeeVoice`，部署后以普通用户立刻启动；卸载脚本移除该启动项，升级安装只清理所选安装目录的旧 worker。语音页提供「唤醒/预热后台语音服务」按钮。
- **全局热键**：设置页「全局语音快捷键」可点击后直接按下组合键录制，支持 Ctrl/Alt/Shift + A–Z/0–9/部分功能键，或带修饰键的 F1–F12；持久化 `voice.hotkey`，默认 `Ctrl+Alt+V`，不强制组词、不要求候选窗可见。服务用 `RegisterHotKey(MOD_NOREPEAT)` 注册；聆听期间临时注册 Esc 取消，结束后立即释放，不长期抢占应用 Esc。第二下切换热键立即结束并生成最终文字；停顿达到静音阈值也会自动结束。注册失败只记录服务错误日志，当前未在 GUI 显示冲突详情。
- **原生悬浮胶囊**：活动显示器工作区底部中央出现非激活、置顶、工具窗、透明度242的圆角深色 GDI 胶囊，不抢当前输入焦点。显示独立绘制的麦克风圆形徽章、由实际采集 RMS 驱动的动态波形、聆听计时、当前设备状态或错误，以及实时草稿文字。Esc 或点击右侧 × 取消不会提交；显示最终文字约1.3秒后隐藏。
- **热态实时草稿**：常驻单模型，在录音过程中每约380ms把累计 PCM 重采样并离线解码一次，将最新局部文字更新到悬浮窗；最终结束时对完整缓冲再解码，提交最终文本。当前是单 SenseVoice 的累积重识别，不是独立流式 Zipformer 草稿 + 第二离线模型的严格两遍架构，也没有训练/热词自适应；准确率仍取决于 SenseVoice INT8、麦克风和环境。
- **跨进程最终提交**：服务对发现的所有 `ImeeRenderReceiver.v1` 窗口发送 `WM_COPYDATA`（仅固定魔数、UTF-16、最大1MiB）。每个 TSF 接收窗只在自身 `active` 时通过原编辑会话插入文字并返回已提交；非前台实例忽略。修复 `UiHost::drop` 以前不销毁 receiver 导致重复窗可能重复提交的问题。右键候选菜单旧单次入口保留兼容；新快捷键完全不依赖它。
- **实测边界**：隔离 QA 启动常驻 worker，预热后用真实系统 `keybd_event` 发送 Ctrl+Alt+V，在不组词、无候选窗的情况下底部胶囊立即出现并显示「正在聆听 1.4s」、真实麦克风波形和设备；Esc 后悬浮窗消失、服务继续存活。通过系统扬声器回放合成中文未在摄像头麦克风触发能量阈值，因此尚无用常驻服务和真实口述完成最终上屏的端到端验收；之前0.4.0的麦克风测试结果仍是独立的真实输入证据，不能冒充本版热键最终提交验收。

### 0.6.0：稳定提交契约、通用设置、LM Studio／远程 AI 与 Emoji 修复

- **稳定提交契约**：新增 [docs/COMMIT_PROTOCOL.md](docs/COMMIT_PROTOCOL.md)。语音、AI 和未来输入源统一调用 `commit_final_text`；原生路径仍是冻结的 v1 TSF 接收器。若旧窗口不确认，则明确标注为「兼容键入」用 Unicode `SendInput` 送入当前前台，不冒充原生 TSF；无目标时不提交。已加载的旧 TSF 不需为后续模型/动作升级，新能力只改服务与契约生产端。
- **通用设置**：新增独立「通用设置」页，首项 CapsLock 行为持久化到 `general.capslock_switches_ime`，默认开启即生成 `ascii_composer/good_old_caps_lock: false`，关闭为 `true`。由 Imee 生成托管 Rime 补丁并自动重新部署，不直接编辑生成目录；以后行为设置按稳定标识、默认值、归一化与生效方式扩展。
- **AI 写作助手**：新增独立 `imee-ai-host.exe`，全局 `Ctrl+Alt+Space` 打开统一面板，`Ctrl+Alt+I` 进入明确中英翻译（已检测到 Ctrl+Alt+A/T 在本机被其他程序占用，故采用探测可用的默认值，均可在设置页重录）。面板可直接打字、粘贴、用语音或选择动作；包含润色、精简、更正式、译英、译中、生成回复、解释/问答、整理结构、续写和自定义指令。结果流式预览，Enter 确认，改写替换选区，回复只插草稿绝不发送，解释默认信息卡复制。
- **供应商中立**：本地默认且只配置 **LM Studio** OpenAI 兼容本机服务（`http://127.0.0.1:11434/v1`，模型 ID 默认本机已加载的 `google/gemma-4-e4b`）；也可切换 OpenAI 兼容远程官方 API（DeepSeek 默认 `https://api.deepseek.com`、`deepseek-chat`）。API Key 经 Windows DPAPI 加密保存在 Imee home 的 secrets 目录，不进 settings.json/日志；远程失败不会偷偷换厂商。Ollama 不再是本地 AI 选项或依赖，也不参与语音识别。
- **Emoji 字体修复**：候选的 keycap 如 `3️⃣` 由数字＋FE0F＋U+20E3 组成，GDI 用霞鹜/隶书/微软雅黑甚至 Segoe UI Symbol 会画成 `3□`。ui-host 现在识别 Emoji/keycap 簇并使用独立的 Segoe UI Emoji GDI 轮廓字体；实测探针能正确绘制 `3️⃣ 4️⃣ 1️⃣ 😀 🍎 ❤️`，不再依赖用户所选字体是否含组合标记。
- **边界**：AI 面板目前通过 UI Automation 读取焦点选区；无法读取的控件仍可在面板粘贴。远程官方 API 路径只验证了配置/密钥/错误适配与编译，未用真实付费 Key 发请求；本地 LM Studio 已实测流式中文翻译与自定义回复。AI 动作的语音填面板入口、精确选区回滚及所有应用的替换需继续验收，不能把本地流式成功当作所有应用自动编辑成功。

### 0.6.1：Windows Search 与 32 位 WPS Office 的 TSF 加载修复

- **根因**：WPS Office 12.1 的 `wps.exe` 是 x86（PE machine 0x14c），此前只发布并注册 x64 TSF，32 位 WPS 无法加载它。Windows SearchHost 从 System32 加载原生输入服务，而旧注册指向 `D:\Program Files\Imee`，SearchHost 中没有加载 Imee TSF。不是按键阈值或 Rime 词库问题。
- **修复**：新增 `i686-pc-windows-msvc` 原生 x86 TSF 桥，构建并打包为版本化 `imee_tsf_0_6_1_x86.dll`；安装注册时把 x64 桥部署到 `%SystemRoot%\System32\imee_tsf_0_6_1.dll`，把 x86 桥部署到 `%SystemRoot%\SysWOW64\imee_tsf_0_6_1_x86.dll`，分别写入原生与 `WOW6432Node` COM 注册。同一 CLSID/profile 按位宽选择正确桥，引擎仍是同一个 x64 服务。版本化系统文件避免覆盖正在被旧进程加载的上一代 DLL；卸载通过新版 CLI 注销并删除对应文件。
- **验证范围**：x64 与 x86 DLL 均 release 构建成功；原生/32位注册路径由代码与产物核验。实际系统注册受 UAC 交互影响时须用户批准；部署后新启动的 WPS/Windows Search 才能加载修复，旧进程仍持有旧模块。未使用自动化向用户的 WPS 文档输入内容。

- **`Win + Space`**：Windows 10/11 自带的「切换输入法/键盘」快捷键。安装器把 Imee 加入当前用户的输入法列表后，按住 Windows 徽标键再按空格，在屏幕右侧/浮层列表中选择 **Imee 万象输入法**；再次按 `Win + Space` 可在 Imee、微软拼音或其他已安装输入法之间循环。这个系统快捷键由 Windows 管理，不需要输入法进程常驻监听。
- **`Ctrl + Shift` / `Left Alt + Shift`**：Windows 传统的键盘布局/输入语言切换键；是否可用取决于用户的 Windows 语言与键盘设置。安装器不修改这些系统设置，也不抢占已有快捷键。
- **Imee 内部的 ``Ctrl + ` ``**：打开由万象 YAML 生成的「万象状态面板」。用方向键选中 `ascii_mode` 后按 Enter 可在中文/英文间切换；其它开关（繁简、注释、模糊音等）同理。它不是切换微软拼音或系统输入语言的快捷键，而是 Imee 自己的状态菜单。
- 安装后当前默认输入法保持不变。如果 `Win + Space` 列表里暂时只有原有输入法：等待几秒后重试，或在「设置 → 时间和语言 → 语言和区域 → 中文(简体，中国) → 语言选项 → 添加键盘」中确认 **Imee 万象输入法**；个别系统需要注销/重新登录刷新语言栏。

### 0.6.2：GitHub PAT 鉴权，避免公司共享出口的匿名限流

- **背景**：公司内网的多个用户共用出口 IP，GitHub REST API 的匿名额度只有每小时 60 次/IP，且按小时滚动窗口计数；同事的其他 GitHub 请求也可能把它用完，于是「检查官方最新版本」会收到 HTTP 403/429。登录 GitHub 网页本身不会解决 API 的匿名配额。
- **页面入口**：在「02 万象词库 → 官方万象词库 · 下载与更新」卡片内新增 **GitHub 访问令牌（Personal Access Token）** 区域。可粘贴 `ghp_…` 经典 PAT 或 `github_pat_…` Fine-grained PAT，输入框只显示掩码；点击「加密保存并验证」会立即以 `GET https://api.github.com/rate_limit`（GitHub 文档说明不消耗配额）验证，并显示该令牌的核心配额、剩余次数和重置时间。可随时替换、重新验证或删除；保存后无需重启，「检查官方最新版本」和「从官方下载更新」会自动使用它，命令行 `imee-cli wanxiang-check` / `wanxiang-install` 也读取同一份已保存凭据。
- **权限建议**：只需要公开仓库只读权限。Fine-grained PAT 选择 Public repositories (read-only)，或只选中 `amzxyz/rime-wanxiang`、`amzxyz/RIME-LMDG` 并授予 Contents: Read-only；经典 PAT 无需勾选任何 scope。GitHub 对认证请求的核心配额通常为每小时 5,000 次（以实际 `/rate_limit` 响应为准）；Imee 不承诺无限额度，令牌自身额度用尽时仍会明确说明。
- **凭据安全**：令牌只以 Windows DPAPI 密文保存在 `%LOCALAPPDATA%\Imee\secrets\github_token.dpapi`（与 AI Key 分开的独立槽位，只有当前 Windows 用户可解密；升级、卸载默认保留用户数据时沿用）。不写入 `settings.json`、安装包、日志或任何命令/环境变量；输入校验只接受 ASCII 的 GitHub PAT 字符。请求通过 curl 的 `--config -` **标准输入**传入 `Authorization: Bearer …`，请求行里看不到令牌；错误信息和 curl 诊断若出现令牌会被替换为 `[令牌已隐藏]`。
- **发送边界**：PAT 只发送到固定的 `https://api.github.com`。由于 `amzxyz/RIME-LMDG` 的标签接口会返回仓库数字 ID 的 301 规范地址，客户端不启用 curl 自动跨站重定向，而是手动跟随最多 3 跳并逐跳校验目标必须仍是 `https://api.github.com`；其他主机、`//host`、HTTP 降级地址一律拒绝且不再携带令牌。公开 release 资产仍从固定的 github.com 官方 URL 下载，使用大小与官方 SHA-256 校验；资产 CDN 不占 REST API 配额，也不会收到令牌。
- **错误分层**：匿名额度受限会直接提示在万象词库页保存 PAT；已认证的配额耗尽、次级限流、令牌无效/过期（HTTP 401）和权限不足（HTTP 403）各有独立说明，**令牌失败时绝不静默降级为匿名请求**；若保存的 DPAPI 密文损坏或其他 Windows 用户无法解密，会要求重新保存或删除，而不是假装已启用鉴权。`/rate_limit` 仍返回 60 次/小时的响应不会被当作认证成功。

### 0.6.3：修复 Windows 内网下载资产的 Schannel 吊销检查失败（curl 35）

- **现象与根因**：0.6.2 已能通过 PAT 验证并检查官方版本，但点击「从官方下载并安装」时下载 `rime-wanxiang-flypy-fuzhu.zip` 报 `curl exit code: 35`。复现确认 GitHub API 返回 200/302 后，资产重定向到 `release-assets.githubusercontent.com`；Windows 自带 curl 的 Schannel 后端在访问该 CDN 时因无法联网完成证书吊销查询而失败：`InitializeSecurityContext failed: CRYPT_E_REVOCATION_OFFLINE (0x80092013)`。这与 PAT、方案包大小或 SHA-256 均无关，直连与走本地代理都会复现。
- **修复**：Windows 上所有调用 curl 的 GitHub API 与文件下载统一附加 `--ssl-revoke-best-effort`。证书链与主机名验证保持启用，吊销状态可联网时仍正常检查，只有吊销查询服务器离线时继续握手。失败测试确认为该参数使重定向后的资产端点从退出 35 变为 HTTP 206；API 仍正常返回（合成无效令牌实测 401）。下载保留 `--retry 2 --retry-delay 2 --retry-connrefused`，新增的 `--noproxy` 仅排除回环地址，不影响 GitHub 或用户代理环境变量。该修复也覆盖共用下载器的 SenseVoice 模型 GitHub Releases 下载。
- **错误提示**：下载改为捕获 curl 的退出码与诊断，按域名解析、连接、超时、传输中断、TLS/吊销、证书校验、重定向等类别给出中文原因和处理建议；失败时只清理临时 `.part` 文件，不把半成品当作归档。
- **空目录提示**：首次选择的全新空目录（例如 `D:\documents\imee-rime`）会显示琥珀色「空目录，等待安装万象词库」，而不再误报红色「无法使用这个目录」。Imee 会先下载、校验摘要并解包成功，之后才写入目标目录；下载失败时目录保持为空，直接修复网络并重试即可。

### 0.6.4：现代 Windows 输入宿主与 32 位 Firefox 的 TSF 兼容修复

- **现代宿主能力声明**：0.6.3 在正式注册时只登记了 `GUID_TFCAT_TIP_KEYBOARD` 与 `GUID_TFCAT_CATEGORY_OF_TIP`。Windows 11 SearchHost 和 Windows Terminal 使用现代输入栈，只加载声明支持 Windows 应用容器的 TIP；小狼毫登记了 `GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT`，Imee 没有，因此这两个宿主只会加载小狼毫。0.6.4 在正式 `RegisterCategory` 流程中补齐 `GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT`。Imee 暂不声明 `COMLESS`、`UIELEMENTENABLED`、`INPUTMODECOMPARTMENT`、`SECUREDMODE` 等尚未实现的专门能力，避免虚假声明导致宿主以错误模式调用。
- **SearchHost 的 AppContainer 路径**：开始搜索 `SearchHost.exe` 运行在 AppContainer 中，其 `LOCALAPPDATA` 被重定向到 `...\Packages\MicrosoftWindows.Client.CBS_...\AC`；桌面引擎与真实用户数据仍在 `C:\Users\<用户>\AppData\Local\Imee`。旧逻辑按重定向路径计算命名管道名，无法连到桌面引擎。0.6.4 识别该重定向并通过保留的 `USERPROFILE` 还原真实 LocalAppData；显式 `IMEE_HOME` 仍优先用于开发隔离。
- **引擎管道 ACL**：命名管道创建时显式授予 `SYSTEM`、管理员、对象所有者（当前用户）与 `ALL APPLICATION PACKAGES` 访问权，使 AppContainer 中的 x64/x86 TSF 能通过受限令牌连接同一个已登录用户的桌面 `imee-engine.exe`。管道只承载换行分隔的 Rime IPC 请求；引擎仍由桌面启动项运行，不由 AppContainer 提权或绕过隔离。
- **x86 Firefox 无法输入的根因**：Firefox 32 位主进程实际已经加载并激活 `imee_tsf_0_6_3_x86.dll`，但第一次按键时 x64 引擎的 `Response::Session { session: usize }` 把 64 位会话 ID（如 `2273905305840`）作为 JSON 整数发出，x86 客户端用 32 位 `usize` 反序列化报 `invalid value: integer …, expected usize`。连接失败被当作按键未消费，所以字母原样进入 Firefox，看起来像“切不过去”。0.6.4 将协议 `session` 改为固定 `u64`，通过 `as u64` 发出；同一修复覆盖 WPS Office 等所有 32 位 TSF 宿主。真实按键探针对比：旧 x86 桥输入 `ni` 后富文本为 `ni` 且无候选，x64 桥则为空富文本并出现 `ImeeCandidateWindow`；诊断性 x86 单元测试验证大整数会话 ID 能被正确解析。
- **伙伴程序定位**：新版 TSF 安装在 System32/SysWOW64 后，不能再以 DLL 所在目录寻找 `imee-engine.exe`、`imee-ui-host.exe`、`imee-voice-worker.exe`，旧日志因此反复出现 `ui host not found; using legacy in-process renderer`。正式注册现在将安装目录写入 `HKLM\SOFTWARE\Imee\InstallDir`，并同步写入 WOW6432Node 视图；x64/x86 TSF 先读取该可信路径，再退回 DLL 同目录（仅开发构建）。卸载会清理这两个注册标记。
- **验证边界**：以上改动经工作区测试、32 位核心单元测试、真实本地管道往返与已安装旧版 x64/x86 对照诊断；提升安装新 TSF 后对 `SearchHost.exe`/`WindowsTerminal.exe` 的实际模块加载与输入仍需安装 0.6.4 后复核。不需要卸载仍在使用的小狼毫；安装后建议注销/重新登录一次刷新现代宿主的 TSF 缓存。

### 卸载

安装目录中带有 `uninstall.cmd` / `uninstall.ps1`（支持图形安装时选择的自定义目录）。双击卸载脚本会请求管理员权限，调用 `imee-cli unregister-tsf` 从当前用户输入法列表和系统 TSF 注销 Imee、移除 `ImeeEngine` 启动项并删除该安装目录。默认**保留** `%LOCALAPPDATA%\Imee` 中你的设置、学习词库和日志；加 `-RemoveUserData` 才清除它们。万象源目录从不会被卸载程序触碰。

### 命令行/静默安装（可选）

图形安装器是首选。需要自动化时，可把便携 zip 解压后从提升的管理员 PowerShell 运行无界面的 `install.ps1 -WanxiangPath "D:\Rime\wanxiang" -NoGui`（默认安装到 Program Files）。它和图形安装器共用同一套 `imee-cli register-tsf` 与部署逻辑；`install.cmd` 会自行请求 UAC。

### 方式 B：免安装便携运行（开发/调试）

解压 `Imee-0.15.0-win-x64.zip` 可直接使用独立数据目录，不写正式输入法注册（Rune 设置与 AI 面板可直接从该目录启动）：

```powershell
# 使用独立数据目录，不碰正式安装，也不会启动系统语言栏注册
$env:IMEE_HOME = "$env:TEMP\imee-portable"
.\dist\Imee\imee-cli.exe deploy --wanxiang "C:\Users\user\AppData\Roaming\Rime"

# 启动图形设置；也可直接使用 CLI 试打
.\dist\Imee\imee.exe
.\dist\Imee\imee-cli.exe probe --text nihao
```

`IMEE_HOME` 会隔离设置、命名管道、工作镜像、日志与引擎进程。默认位置为 `%LOCALAPPDATA%\Imee`。

## 配置：手动指定万象词库路径

设置 →「万象词库」中的路径框可手动输入或点「浏览文件夹…」。也可以直接改 `%LOCALAPPDATA%\Imee\settings.json`：

```json
{
  "wanxiang_path": "D:\\My Lexicons\\Rime",
  "engine_path": null,
  "shared_data_dir": null,
  "enabled_schemas": ["wanxiang_pro"],
  "palette": "ink",
  "appearance": "light",
  "show_comments": true,
  "menu_hotkey": "Control+grave",
  "candidate_scale": 1.0
}
```

- `wanxiang_path`：**手动指定**的万象词库目录。它必须直接包含 `wanxiang_pro.schema.yaml`（或 `wanxiang.schema.yaml` 等）、`default.yaml`、`dicts/`、`lua/`；如果解压后多套了一层目录，请选里面真正那一层。
- `engine_path` / `shared_data_dir`：可选，手动指定 `rime.dll` 和 Rime `data/`。不填时按 设置 → `IMEE_RIME_DLL` → 程序自带运行时 → 已安装小狼毫运行时的顺序自动定位。只指定万象路径即可复用本机 Weasel 的引擎。
- `enabled_schemas`：菜单中启用的方案及顺序。可在设置 →「方案与菜单」里勾选/移除；Imee 只修改自己工作副本中 `default.custom.yaml` 的 `patch.schema_list`，其它 `__patch` / `_patch` / 按键补丁保持原样。
- `palette` / `appearance` / `show_comments` / `candidate_scale`：旧版兼容外观字段；0.15.0 的完整外观（主题、布局、密度、选中态、分页/品牌/提示、背景与质感）持久化在 `theme` 对象中，旧 `palette` 会通过 `ThemeSettings::from_legacy_palette` 迁移为对应主题，不会被强制切到自动深色。`candidate_scale` 为 0.8–1.4 的候选字号/间距缩放。请在设置 →「外观与交互」编辑，字段与 15 套主题说明见 [docs/CANDIDATE-THEMES.md](docs/CANDIDATE-THEMES.md)。

### 源目录与 Imee 工作区的关系

```text
你手动指定的万象目录（只读）               Imee 数据目录 %LOCALAPPDATA%\Imee
┌───────────────────────────┐             ┌─────────────────────────────────┐
│ wanxiang_pro.schema.yaml  │ ── 小配置复制 ──▶ rime\wanxiang_pro.schema.yaml │
│ default*.yaml / lua/…     │             │ rime\lua\…                      │
│ dicts\*.dict.yaml (大文件) │ ══ 硬链接复用 ═══▶ rime\dicts\*.dict.yaml       │
│ *.gram (语法模型)          │ ══ 硬链接复用 ═══▶ rime\*.gram                  │
└───────────────────────────┘             │ rime\build\  ← librime 编译产物  │
       从不写入、不改名、不删除              │ rime\*.userdb\ ← 用户学习数据    │
                                          └─────────────────────────────────┘
```

- 首次部署会镜像源目录中除 `build/`、`*.userdb/`、`UpdateCache/`、`sync/` 等生成状态外的文件。
- 再次部署为增量同步；源文件变化会更新镜像，源目录删除的资产只移除 Imee 镜像中的对应项。
- 可写状态永远只发生在 Imee 自己的目录。默认 Imee 的引擎数据目录与官方小狼毫的 `%APPDATA%\Rime` 完全分离，两者可以共存。
- 发布包内 `rime.dll` 和 `data/` 是未修改的 Weasel 运行时，许可见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。

## 使用输入法

| 操作 | 行为 |
| --- | --- |
| 普通输入、数字选词、空格/回车上屏、退格、Esc | 交由 Rime / 万象原方案处理，Imee 只把 Rime 的候选与最终上屏文本呈现给应用 |
| 点击候选项 | 鼠标选择对应候选并提交到当前光标位置 |
| ``Ctrl + ` ``（Control+grave） | 打开/收起实时状态菜单；即使尚未出现候选窗也能按 |
| 右键候选窗 | 打开同一份动态菜单 |
| 菜单中 `↑` / `↓` / `Home` / `End` | 选择菜单项 |
| `Enter` / `Space` | 激活当前项：切换方案或在开关状态间循环 |
| `←` / `→` | 在选中的多状态开关间前后移动 |
| 鼠标点击开关状态 | 直接设置成点击的状态（例如点「通繁」） |
| `Esc` | 关闭菜单并恢复候选窗（若仍在组词） |

### 长候选不再被省略

旧版本为了紧凑把每个候选文字限制在 260 逻辑像素，即使整句候选已经完全生成，也只显示前半段加「…」。0.1.1 起改为按真实自适应宽度布局：

- 候选文字按 GDI 实测宽度完整绘制，上限不再是固定 260px，而是当前显示器的工作区宽度；候选窗随内容变宽，并自动夹取到屏幕内。
- 同一行放不下其余短候选时整项换行，不会挤压或截断长句。
- 实测输入 54 个键的小鹤双拼长句，真实 Rime 返回 27 字整句候选「这是一个长长长长长长的句子你看看这个是怎么做的这是鼠须」，候选窗自动扩展到 1799px 并完整显示，没有任何省略号。

![长句候选完整显示，不再出现省略号](docs/assets/tsf-long-candidate.png)

#### 0.1.2：拆分/提示注释与候选正文分层对齐

开启「拆分开」或「提示开」后，Rime 会为候选返回第二条小字注释（拆字部件、注音、辅助码等）。旧绘制把 22px 正文与 12px 注释画在同一个 58px 高的格里：正文垂直居中后底部约到 42px，而注释却从 34px 开始，二者必然重叠约 8px，所以看起来「拆字飘在字上」。

0.1.2 不只挪几个像素，而是把候选行改成两条互不重叠的基线带：

- 有任一注释时行高由 58 增至 64（随字号缩放）；正文只在上方 4–39px 的带内垂直居中，注释放到下方 41–61px 的独立带内垂直居中，中间保留明确空隙，不再压到汉字下部笔画。
- 注释字重仍为常规体但由 12px 微调到 12.5px，选中项用强调色、其余用次要色；没有注释的候选与有注释的候选正文对齐在同一上带，不再有的居中有的下沉。
- 仅显示正文时仍保持原来的 48px 紧凑行高；注释开关关闭后不会保留多余空白。

![拆分/提示注释与候选正文两条基线带](docs/assets/tsf-annotations.png)

上图是 0.1.2 重建 DLL 在真实万象 Pro 中开启 `chaifen_switch` 与 `super_tips` 后输入 `ni` 的原生候选窗实拍（1040×186）：`你 / 泥 / 拟 / 腻 / 逆 / 奶茶` 正文上对齐，拆字/注音注释各在自己的下一行，无任何重叠。

### 动态快捷键与开关固化

万象的 `wanxiang_pro.schema.yaml` 在 `key_binder.bindings` 中已将一组按键绑定到 `toggle`。Imee 继续把这些键交给真实 librime 处理，所以使用条件与鼠须管/Rime 一致；同时 Imee 读取**编译后的有效 YAML**，在状态面板每一行右侧用强调色直接标出对应快捷键（见上方[实时菜单实拍](docs/assets/tsf-menu.png)）。本机当前万象配置实际解析到：

| 开关/分组 | 万象原生快捷键 | 生效条件 | 切换效果 |
| --- | --- | --- | --- |
| `ascii_punct` | `Ctrl+Shift+3`（`#` 同键） | always | 中英文标点 |
| `s2s/s2t/s2hk/s2tw` | `Ctrl+Shift+4`（`$` 同键） | always | `s2t` 简体/通繁 |
| `english_chinese` | `Ctrl+E` | has_menu | 英译中翻译模式 |
| `chaifen_switch` | `Ctrl+C` | has_menu | 拆分显示 |
| `comment_off/fuzhu_hint/tone_hint` | `Ctrl+A` | has_menu | `fuzhu_hint` 辅助码提示 |
| `raw_input/tone_display/full_pinyin` | `Ctrl+S` | has_menu | `tone_display` 声调显示 |
| `super_tips` | `Ctrl+T` | has_menu | 超级提示/表情等 |
| `charset_filter` | `Ctrl+G` | has_menu / composing | 大字集/小字集 |

`has_menu` 即输入后已有候选列表时，与万象原生行为相同；其它未绑定快捷键的开关仍可在面板中用 `↑↓`、`Enter`、`←→` 或鼠标直接切换。如果以后你在万象的 `.custom.yaml` 覆盖或增加 `toggle` 绑定，Imee 编译后读取新绑定并显示在菜单右侧，无需改代码。

**固化方式**（0.1.1 新增）：

1. 用面板切换：TSF 的 `Enter`、左右方向键或点击状态会调用真实 `RimeSetOption`，成功后立即把规范化的开关值写入 `%LOCALAPPDATA%\Imee\state\options.json`。多选一组如 `s2s|s2t|s2hk|s2tw` 保存的是唯一激活的索引；完全互斥。
2. 用原生快捷键切换：每次按键前后比较 librime 实际报告的开关值；快捷键确实造成变化时，同样写入该文件。实测 `Ctrl+T`、`Ctrl+A`、`Ctrl+S`、`Ctrl+G`、`Ctrl+E`、`Ctrl+Shift+4`、`Ctrl+Shift+3` 都能切换并自动记忆。
3. 切换去微软拼音或其它输入法时，TSF 会关闭旧 Rime 会话；切回 Imee 创建新会话后，引擎立即重放该方案保存的全部开关值。关闭再打开宿主、重启 `imee-engine.exe` 同样恢复。
4. 即使某个开关在原 YAML 中声明了 `reset:`（例如 `charset_filter reset:1`、`abbrev reset:1`、`english reset:1`），或鼠须管原生 `save_options` 不覆盖它，Imee 也会在会话启动后重新应用用户明确选择的值。**只在用户实际切换时记录**，自动重置不会被误存成新偏好。`ascii_mode` 中英文状态也会一并固化。
5. 设置 →「方案与菜单」中的实时面板现在也是**可点击的**：点击状态后直接通过引擎执行并保存，提示「状态已改变并固定保存」；切回 Imee 输入时即恢复。未启动引擎时显示的是离线样式预览，按钮不可点击并有明确提示。

查看/清除已固定状态：

```powershell
imee-cli saved-options                 # 列出各方案已固定的开关值
imee-cli reset-options                 # 清除全部固定值，恢复万象 YAML 默认；运行中的引擎自动重启
imee-cli reset-options --schema wanxiang_pro
```

关闭引擎后删除 `%LOCALAPPDATA%\Imee\state\options.json` 也能达到同样的清除效果。注意：退出 Imee 再重新登录不会丢失这些状态；只有当你在面板或快捷键中再次改变开关，或用上述命令/删除文件重置时才会变化。

## 命令行工具

`imee-cli.exe` 既是引擎控制器也是部署器，适合脚本化。

```powershell
imee-cli path                              # 显示 home/settings/rime/logs 路径
imee-cli inspect --wanxiang "D:\Rime"      # 只读检查词库完整度，不写任何文件
imee-cli deploy --wanxiang "D:\Rime"       # 停旧引擎→镜像→写菜单补丁→librime 编译→试打→启动引擎
imee-cli deploy --wanxiang "D:\Rime" --schemas wanxiang_pro,wanxiang_english
imee-cli doctor                            # 检查运行时、方案目录、引擎与最近部署
imee-cli status                            # 简明状态
imee-cli menu                              # 从运行中的会话读取实时 YAML 菜单（中文可读输出）
imee-cli menu --json                       # 机器可读菜单模型
imee-cli saved-options [--json]            # 查看用户固定保存的开关状态
imee-cli reset-options [--schema ID]       # 清除固定状态，恢复 YAML 默认并重启引擎
imee-cli probe --text "xian"               # 用真实引擎试打；--schema wanxiang_english 可切方案
imee-cli start | stop                      # 启动/优雅停止引擎（写 userdb 后安全退出）
imee-cli register-tsf --dll .\imee_tsf.dll # 注册 TSF；提升权限后才会被系统语言栏接受
imee-cli unregister-tsf                    # 移除 Imee 的 TSF 注册
```

`imee-engine.exe` 由 GUI / TSF 自动在后台拉起，不需要手动运行。它用 `CreateProcessW` 以不继承句柄的分离方式启动，因此关闭终端不会停掉引擎，重定向输出也不会被常驻进程卡住。

## macOS 平台（InputMethodKit + AppKit + Rune）

macOS 前端与 Windows TSF 分开实现，共享同一个 Rust 引擎、JSON 协议和 Rune 设置应用：

- `macos/InputMethod/`：InputMethodKit 输入法进程、原生 AppKit 候选窗/状态面板与 `NSStatusItem` 菜单栏；
- `crates/imee-core`：Unix domain socket IPC、`librime*.dylib` 加载、macOS 应用路径、Keychain 凭据和系统字体枚举；
- `crates/imee-gui`：Rune 设置窗口与主题编辑器按平台条件编译，在 macOS 上也能构建；
- `runtime/rime-runtime.json` 同时固定官方 macOS universal librime 包（含 `rime-plugins/` 与 OpenCC 运行时依赖）。

在 macOS 上构建与安装：

```bash
bash scripts/prepare-rime.sh
bash scripts/build-macos.sh --release
bash macos/install.sh dist/macos/Imee.app
```

产物在 `dist/macos/Imee.app` 和 `dist/macos/Imee-<version>-macOS.zip`。当前 macOS 阶段已覆盖输入法前端、引擎、设置和菜单栏；语音/AI 的 macOS 原生适配、universal2 合并、正式 Developer ID 公证仍需在 Mac 上继续验收。

## 从源码构建

环境：Windows 10/11 x64、Rust stable（edition 2024，已用 Rust 1.99.1 验证）、Visual Studio Build Tools（MSVC 链接器）与 Windows SDK；图形安装器由 Windows 自带的 .NET Framework 4.x x64 `csc.exe` 编译（Windows 11 默认已有）。设置中心 `imee.exe` 与 AI 面板 `imee-ai-host.exe` 使用 **Rune**（`anomalyco/rune`）：它是固定在根 `Cargo.toml` / `Cargo.lock` 的 **git 依赖**（rev `080b6271e3f0d3e15b2d7c0a718265217a6a8084`），不是 crates.io 上的同名脚本语言，也没有可用的 tagged 发布；首次构建需能访问 `https://github.com/anomalyco/rune` 拉取该 rev（或已有 Cargo 缓存/离线镜像）。当前依赖树不含 eframe/egui；候选窗、托盘与语音胶囊仍为原生 Win32/GDI 与 Rust，不经过 Rune。librime 运行时不再提交到仓库：`runtime\rime-runtime.json` 固定官方 1.17.0 预编译包的版本、URL 与 SHA-256，`scripts\prepare-rime.ps1` 在构建期间下载并校验到 `target\rime-runtime\`；共享数据固定在 `runtime\rime-data`。构建发布包不需要本机安装 Weasel/Rime。

### 一条命令从源码生成 Setup EXE

在仓库根目录打开终端（cmd、PowerShell 均可），运行：

```bat
build.cmd
```

或者不经过 cmd 包装，直接运行 PowerShell 脚本（**0.15.0 正式发布构建命令**）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1
```

这条命令会从源码开始，依次自动完成：

1. `cargo build --workspace --release`：编译 workspace 全部 9 个 crate，生成 `imee.exe`（Rune 设置）、`imee-ai-host.exe`（Rune AI）、`imee-ui-host.exe`（原生 GDI 宿主）、`imee-tray.exe`、`imee-voice-worker.exe`、`imee-cli.exe`、`imee-engine.exe` 与 `imee_tsf.dll`；随后安装 `i686-pc-windows-msvc` target 并执行 `cargo build -p imee-tsf --target i686-pc-windows-msvc --release` 生成 x86 TSF 伴随 DLL。首次编译需拉取 crates（含 Rune git 依赖）并编译，耗时数分钟；后续增量编译较快。
2. `cargo test -p imee-core --quiet`：运行核心 72 项库内单元测试 + 10 项集成测试（共 82 项），失败则中止打包；可加 `-SkipTests` 跳过。**注意**：正式脚本目前只跑 `imee-core` 测试；完整回归请另跑下方命令（四目标 143 项，或 `cargo test --workspace --offline` 全量 146 项）。
3. 在 `dist\Imee\` 组装便携目录：复制上述发布二进制与 `imee_tsf_0_15_0_x86.dll`，使用构建期间下载并校验的官方 librime 1.17.0 `rime.dll`、`runtime\rime-data\` 共享数据、许可文本，复制安装/卸载脚本、README 与许可，并写入版本标记 `BUILD-INFO.txt`（`Imee 0.15.0`、`Channel: official main (Rune)`、提交与构建时间；安装器同时兼容历史预览包的 `RUNE-PREVIEW.txt`）。
4. 用 `Compress-Archive` 生成 `dist\Imee-0.15.0-win-x64.zip`（便携包），它同时是安装器的内嵌载荷。
5. 用 `csc.exe` 编译 `target\release-build\ImeeSetup.Release.cs`（从 `packaging\ImeeSetup.cs` 复制并按 `Cargo.toml` 版本写入正式徽标），将 `packaging\setup.manifest`（`requireAdministrator`、x64 Common Controls）嵌入 PE，通过 `/resource:<zip>,ImeePayload.zip` 把整个载荷嵌入单文件。
6. 输出最终产物与各自的 SHA-256 文件：
   - **`dist\Imee-Setup-0.15.0-win-x64.exe`**：0.15.0 双击图形安装程序；
   - `dist\Imee-Setup-0.15.0-win-x64.exe.sha256`；
   - `dist\Imee-0.15.0-win-x64.zip` 及 `.sha256`；
   - `dist\Imee\`：解压后的便携目录版本。

构建脚本： [build.cmd](build.cmd)（根目录入口，设置错误码）与 [scripts/build-release.ps1](scripts/build-release.ps1)（正式发布完整流程）。Windows PowerShell 5.1 与 PowerShell 7 均可执行；脚本使用 `$PSScriptRoot` 定位仓库，不依赖调用时的当前目录。

**预览脚本的历史定位**：`scripts/build-rune-preview.ps1` 属于 0.14.3–0.14.5-rune.1 的 Rune 预览通道，产物在 `dist\rune-preview\` 下、命名带 `Imee-Rune-Preview-…`，并写入历史标记 `RUNE-PREVIEW.txt` 与预览徽标；它不是 0.15.0 的发布入口，0.15.0 正式包请使用 `scripts/build-release.ps1`（或 `build.cmd`）。预览通道的构建记录与人工验收要点保留在 [docs/RUNE-PREVIEW.md](docs/RUNE-PREVIEW.md)。

**运行时来源说明（重要）**：这个仓库包含 Imee 的全部 Rust/C#/安装器源码和打包脚本，但**不再提交 librime 二进制**。`runtime\rime-runtime.json` 固定官方 `rime/librime` 1.17.0 Release 的 Windows/x64 与 macOS/universal 预编译包地址、字节数和 SHA-256（含 librime-lua、librime-octagram、librime-predict 插件记录）；共享 Rime 预设与 OpenCC 数据固定在 `runtime\rime-data\` 与 `runtime\WEASEL-LICENSE.txt`。默认发布构建会调用 `scripts\prepare-rime.ps1`，把官方包下载到 `target\rime-runtime\downloads\`、校验哈希并解压到 `target\rime-runtime\<版本>\<平台>\`，不探测或依赖本机的 Weasel 安装；也可以提前运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\prepare-rime.ps1
```

macOS 使用对应的 `bash scripts/prepare-rime.sh`（当前固定了官方 universal 包）。若要显式测试另一份本地运行时，仍可传：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1 -RimeRuntimeDir "D:\Tools\weasel-0.17.4"
```

也可以设置环境变量 `IMEE_RIME_RUNTIME_DIR` 后运行 `build.cmd`。若缓存、下载或哈希校验失败，或目录中没有 `rime.dll`、`data\default.yaml`、C# 编译器，脚本会明确报错中止。生成物未签名；每次 `csc` 重新链接的 EXE 可能带不同时间戳/哈希，但对应 `.sha256` 始终由本次构建写入。运行时的固定与升级流程见 [runtime/README.md](runtime/README.md)。

只编译、不打包时可以使用常规 Cargo 命令：

```powershell
# 规范四目标自动化回归（143 项；依赖已缓存时可离线）
cargo test --offline -p imee-core -p imee-ui-host -p imee-gui -p imee-ai-host

# 工作区全量（146 项：另含 imee-tray 2、imee-tsf 1）
cargo test --workspace --offline

# 只编译发布二进制
cargo build --workspace --release
```

- `target\release\imee.exe`：Rune 设置中心与部署入口（Windows 子系统）。
- `target\release\imee-ai-host.exe`：Rune AI 写作助手面板。
- `target\release\imee-ui-host.exe`：原生 GDI 候选窗/菜单宿主（broker 与每会话渲染子进程）。
- `target\release\imee-tray.exe`：托盘、动态菜单与 AI supervisor。
- `target\release\imee-voice-worker.exe`：常驻离线语音服务与悬浮胶囊。
- `target\release\imee-cli.exe`：命令行/诊断。
- `target\release\imee-engine.exe`：常驻 Rime 引擎服务。
- `target\release\imee_tsf.dll`：原生 TSF COM 文本服务（CDLL，导出 `DllGetClassObject`、`DllCanUnloadNow` 等）；x86 伴随 DLL 由 `cargo build -p imee-tsf --target i686-pc-windows-msvc --release` 生成。

`cargo test --offline -p imee-core -p imee-ui-host -p imee-gui -p imee-ai-host` 是当前规范的完整自动化回归（core 72+10、ui-host 24、gui 15、ai-host 22，共 143 项）；`cargo test --workspace --offline` 为工作区全量 **146** 项（另含 `imee-tray` 2、`imee-tsf` 1）；首次无缓存时去掉 `--offline`。逐项说明与日期见 [docs/TESTING.md](docs/TESTING.md) 第 33 节。

### 代码结构

```text
crates/imee-core/     配置、四层主题 Token/背景合成、YAML 目录/菜单生成、只读镜像、Rime C API FFI、
                      提交/渲染协议、命名管道、TSF 注册、官方更新供应链
crates/imee-engine/   常驻引擎：单个 RimeEngine + 每连接独立 RimeSession + 菜单动作执行
crates/imee-tsf/      ITfTextInputProcessorEx / ITfKeyEventSink / ITfThreadMgrEventSink / ITfEditSession；
                      薄桥：按键、TSF 光标、原生候选 UIElement、冻结的文档提交端口；不含候选绘制
crates/imee-ui-host/  独立原生 GDI 渲染宿主：四层主题/背景/壁纸/柔光玻璃合成、候选窗与状态菜单；
                      broker 为每个 TSF 会话拉起渲染子进程
crates/imee-gui/      Rune 设置中心（imee.exe）：通用、万象词库、方案与菜单、外观与交互/主题中心、语音、AI、诊断
crates/imee-ai-host/  Rune AI 写作助手面板（imee-ai-host.exe）：热键、选区捕获、图片粘贴、流式预览与原生提交
crates/imee-tray/     托盘、原生动态菜单与 AI supervisor
crates/imee-voice-worker/ 常驻离线语音服务、悬浮胶囊与租约提交
crates/imee-cli/      CLI、注册/注销
packaging/            ImeeSetup.cs（图形安装器源码：事务式 staging/原子切换/回滚）、setup.manifest、安装/卸载脚本
scripts/              build-release.ps1（正式发布构建）、build-rune-preview.ps1（历史 Rune 预览通道）
build.cmd             根目录一键构建入口
tools/tsf-harness/    开发验证用 .NET WinForms/RichEdit TSF 宿主（非产品组件）
tools/tsf-native-probe/ 本地线程 Profile 注册与 COM 激活的最小原生探针（非产品组件）
docs/                 QA/主题/预览/架构文档与截图
```

### 运行时数据流

```text
应用（Win32/WinForms/UWP/Chromium…）
   │ 键盘/TSF 回调
   ▼
imee_tsf.dll（宿主进程内的薄桥：按键、TSF 光标/原生候选、冻结的文档提交端口、引擎客户端；不绘制候选）
   │ 命名管道 JSON 行（按 home 隔离）              │ 渲染快照/语义事件（每会话）
   ▼                                                ▼
imee-engine.exe（独立 x64，librime 1.17）     imee-ui-host.exe --broker
   │ RimeProcessKey / RimeGetContext / …              └─ 每会话渲染子进程：原生 GDI 候选/菜单，
   │                                                     读取 settings.json 的 ResolvedTheme/背景
   └─ 提交文本 → TSF ITfEditSession 写回应用；或 ImeeTsfDocumentPort.v1 / 应用内 NativeTextSinkHost（Rune AI 面板）
```

- Rime 的按键修饰位需要从 Weasel/ibus 风格展开为 librime 原生布局（尤其 Release 位在高 16 位）；Imee 引擎桥接层完成这一步，保证按下与抬起各只处理一次。
- 候选窗/菜单是 `WS_POPUP | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW` 的原生窗口，不抢焦点。绘制期间对重入 `WM_PAINT` 免疫，按键/菜单回调有 panic 边界，UI 缺陷不会带崩宿主；现代宿主（Windows 搜索等）由 TSF 原生 `ITfCandidateListUIElement` 呈现候选。
- 候选用 librime 返回的 `RimeMenu` 与 `select_labels` 原样呈现，序号补点（`1.`）只在显示时完成；Rime 自己的数字键选词逻辑保持不变。
- 设置中心 `imee.exe` 与 AI 面板 `imee-ai-host.exe` 是独立 Rune 进程：原子写 `settings.json` 后广播 `Imee.SettingsChanged.v1`，`imee-ui-host` 重读外观、主题 Token 与背景并重绘；AI 结果经 `NativeTextSinkHost`/`ImeeTsfDocumentPort.v1` 提交（详见 [COMMIT_PROTOCOL.md](docs/COMMIT_PROTOCOL.md)）。

## 验证摘要

详细证据、限制与复现步骤见 [docs/TESTING.md](docs/TESTING.md) 第 33 节（当前版本）及第 1–32 节（历史）；主题/背景与 Rune 预览的专项证据见 [docs/CANDIDATE-THEMES.md](docs/CANDIDATE-THEMES.md) 与 [docs/RUNE-PREVIEW.md](docs/RUNE-PREVIEW.md)。

**当前版本（0.15.0，2026-12-24）**

- **自动化**：`cargo test --offline -p imee-core -p imee-ui-host -p imee-gui -p imee-ai-host` 共 **143 项通过**——core 72 单元 + 10 集成、ui-host 24、gui 15（Rune headless：7 页导航、字体/导入、滑块与键盘、主题画廊/自定义编辑器/背景面板、快捷键录制、持久化、无障碍树）、ai-host 22（Rune AI 面板交互、provider/SSE/视觉请求、剪贴板图片、原生提交与热键边沿）。`cargo test --workspace --offline` 全量 **146 项通过**（另含 tray 2、tsf 1）。
- **主题与背景**：核心测试覆盖 15 套主题唯一性、正文/次要/强调文字对比度下限、自动深浅配对、高对比覆盖、系统强调色、玻璃降级、旧配置迁移与主题包校验；ui-host 覆盖字体 Token、布局/密度、注释、分页、品牌、选中态以及背景合成与缓存；Rune 无窗口确定性快照与原生 GDI 实窗截图（[docs/CANDIDATE-THEMES.md](docs/CANDIDATE-THEMES.md)）核对图片 Cover、桌面壁纸 Cover、柔光玻璃安全回退、减透明实色降级与热切换缓存失效。
- **安装器与产物**：正式打包完成 `dist/Imee-Setup-0.15.0-win-x64.exe` 与 `Imee-0.15.0-win-x64.zip`；载荷 114 个文件，`BUILD-INFO.txt` 与 `RUNE-PREVIEW.txt` 双兼容校验已实现。精确字节数/SHA-256 以随包 `.sha256` 和标签 `v0.15.0` 说明为准。0.14.3 曾在预览通道完成一次本机就地升级；0.14.4 起的事务式流程（旧版确认、隔离 staging、停止旧代、原子切换、失败回滚）已编译与做包校验，但**截至 2026-12-24 本文档更新，尚未在 0.15.0 正式包上完成人工就地升级与故意失败回滚验收**，最终记录以 [docs/TESTING.md](docs/TESTING.md) 第 33 节为准。
- **尚待人工验收**：Rune 界面下的真实 LM Studio/远程模型流式写作、真实麦克风采音上屏、系统剪贴板图片、真实 TSF 文档写入；这些底层协议有既有自动化与历史实测，但 Rune UI 全链路仍需真实环境验收（见 [Rune 迁移报告](docs/research/gui/rune-migration-report.md) §6 与 [docs/TESTING.md](docs/TESTING.md) 第 33 节）。

**历史实测（0.1.x–0.14.2，保留原始记录于 TESTING.md）**

- `cargo test -p imee-core`：0.1.0 时为 8 项集成测试；0.14.0 记录为工作区 86→89 项、0.14.1 时 90 项，最终 0.14.2（egui 最后一代，标签 `v0.14.2-egui-final`）为 90 项。
- 真实词库：用本机 `C:\Users\user\AppData\Roaming\Rime` 的万象 Pro 部署，镜像 89 个源文件，librime 1.17.0 编译产出 `wanxiang_pro.prism.bin` / `table.bin` 等；直接试打与经常驻引擎试打均得到真实候选，`/wx` Lua 指令有响应。
- 真实 TSF COM：用本机线程语言配置在 WinForms RichEdit 宿主激活 `imee_tsf.dll`。键盘输入 `nihao` + 空格得到 `你哈`；输入 `xian` 显示 6 个中文候选，鼠标点第 2 个候选上屏 `西岸`；``Ctrl + ` `` 打开 15 组开关菜单，`Enter` 将 `ascii_mode` 从中文切到英文；右键候选窗打开同一菜单；鼠标点选把注释组切到「辅助开」。
- 图形安装器（历史 0.5.0 时代记录）：正式 EXE 已编译并核验 PE x64 GUI 子系统、内嵌 `requireAdministrator` 清单、约10.8 MiB 单文件。`DEV_PREVIEW` 预览构建从真实嵌入载荷抽取到测试目录，109 个文件逐项核对，核心二进制与发布目录 SHA-256 一致；通过实际点击按钮验证了目录校验错误、进度条、模拟成功页。预览构建带明显「预览」标记，不执行系统注册。
- 系统安装：随后由用户在提升的图形安装器中完成了真实安装到 `D:\Program Files\Imee`；本机可观察到 HKCU 启动项、HKLM x64 COM InProcServer32、由官方 `ITfInputProcessorProfileMgr` 写入的语言配置与两类键盘 TIP 分类，以及程序日志中来自实际应用线程的 `activated` 记录。用户提供的实际使用截图也确认系统输入法工作。`Win+Space` 等系统快捷键仍由 Windows 管理，第三方宿主兼容性按实际应用而异；ARM64/32 位不支持。

## 已知边界

- 目前是 **Windows x64** 主程序加原生 x86 TSF 兼容桥、每组 TSF 线程一个服务实例的原生 TIP；不提供 ARM64 或 Linux/macOS 前端。
- 应用内不显示带下划线的内联预编辑（composition）；预编辑与候选显示在 Imee 的独立自绘候选窗中，最终中文通过 TSF 编辑会话插入。对绝大多数输入框可用，但需要 IME 内联组合的个别游戏/远程桌面场景可能体验不同。
- 菜单位置以 TSF 光标矩形为锚点，取不到时回退到鼠标位置；多显示器边缘做了工作区夹取。极多开关的自定义方案会按可用高度缩小菜单，但未实现滚轮长列表。
- 菜单总开关目前固定识别 `Control+grave`，设置界面只展示不提供修改。各方案开关的动态快捷键来自万象 effective `key_binder.bindings`（当前为上面的 Ctrl+E/T/A/S/G 等），受 Rime 的 `when` 条件约束；Imee 没有另外占用全局热键。未声明 `toggle` 的开关目前只能通过面板切换，但面板切换后的值同样会固化。
- 每个开关的固化值只在该方案再次激活时应用；清空或切回默认用 `reset-options`。若手动编辑 `options.json` 期间引擎正在运行，需要重启引擎才会重新读取。
- `Win+Space`、`Ctrl+Shift`、`Alt+Shift` 是 Windows 自己的输入法/键盘切换机制，Imee 只负责正确注册并被系统列出；不同 Windows 版本或用户自定义按键可能导致列表顺序/循环行为不同。安装器不会强制把 Imee 设为默认输入法。
- 发布包未签名，SmartScreen 可能在首次运行时提示；这不影响本地构建与使用。发布前如需分发请自行签名。
- Rune 仍是固定 git rev 的年轻上游：没有正式 tagged release，首次构建需拉取该 git 依赖；升级 Rune 版本需要重新回归字体、焦点、无障碍与快捷键行为。
- 候选窗背景图片/桌面壁纸/柔光玻璃受桌面壁纸可读性与系统环境影响：高对比、RDP 或 `IMEE_REDUCE_EFFECTS=1` 会回退实色/关闭模糊与毛玻璃，资源缺失时回退主题纯色并提示；原生 acrylic 仅作诊断 opt-in，默认不启用。
- 事务式安装器在旧目录被 QQ/微信等第三方进程持锁时会明确失败并保留旧版本，不强制结束这些应用；升级前仍建议关闭正在使用的 Imee 窗口与输入会话。
- Imee 是独立项目，与 Rime/Weasel/万象官方无隶属关系；商标和第三方许可归各自所有者。

### 0.7.0：全新安装推荐词库位置、X-ASR 流式语音与更自然的断句

- **全新安装不再强制已有词库**：没有现有 Imee 配置或旧 Rime 词库时，安装器推荐可写的托管位置 `%LOCALAPPDATA%\Imee\wanxiang`，可修改到其他不存在或空的目录。点击开始安装只保存计划位置，不访问网络、不要求目录已存在。程序与 TSF 正常安装后，打开 Imee 的「万象词库」页使用已有官方下载／更新功能完成词库初始化；完成前可继续用原输入法。已有有效配置仍优先保留 `<rime-user-dir>` 并只读部署；非空非万象目录继续拒绝以免覆盖。
- **推荐流式语音引擎**：新增 Wanxiang 官方 CNB Release 的 X-ASR 480 ms streaming Zipformer transducer（zh-en-punct INT8，2026-06-05）。下载前固定校验 133,895,136 字节与 SHA-256 `fa5f63…60bf74`，解压得到 encoder.int8.onnx、decoder.onnx、joiner.int8.onnx、tokens.txt、bpe.model 及官方测试 WAV，安装到 `Imee\models\x-asr-streaming-int8`。模型不随安装包分发，仅在用户点击时下载；上游 X-ASR 为 Apache-2.0，见第三方说明。
- **真增量草稿**：常驻 worker 使用 sherpa-onnx `OnlineRecognizer` 的 CPU 流式解码，cpal 新采样直接增量送入 16 kHz 识别流，悬浮窗即时更新草稿；最终按热键或端点后只取完整最终结果提交一次。`engine=auto` 在流式模型就绪时优先它；已安装 SenseVoice 的旧用户不会在下载新模型前失效，可继续使用离线兼容引擎，GUI 可显式选择 auto／streaming／sensevoice。
- **断句保护**：不再用旧的单个 800 ms 尾静音和 20 秒聆听上限直接提交。新默认软停顿 650 ms、硬停顿 1600 ms：软停顿仅在悬浮窗提示“即将提交，继续说话可接着输入”；达到硬停顿才自动提交，期间说话会继续同一段。已开始说话后使用 55% 阈值滞回，轻声尾音不易被切断；再按热键仍立即提交，Esc 取消。等待开口上限仍为 20 秒，单段安全上限独立为 120 秒（可调）；旧设置中的 `silence_ms`／`max_seconds` 保留兼容，新字段自动采用更安全默认值。
- **验证边界**：Rust worker 已用新模型真实识别归档全部 4 个官方测试 WAV（中英混合、标点输出），并核对安装包哈希；自动端点逻辑通过编译和默认值迁移测试，真实麦克风长时间口述仍建议用户用设置页测试或实际使用验收。流式模型原始输出可能在英文词与中文之间保留空格，最终准确率／延迟以本机实测为准。

### 0.8.0：修复登录时引擎控制台／重复启动，以及受限现代宿主的候选窗

- **登录不再弹蓝色引擎窗口**：`imee-engine.exe` 是后台常驻进程，release 改为 Windows GUI 子系统；它仍将启动、运行时、会话与错误写入日志，但 Run 键启动时不再创建控制台。命令行错误仍由 `imee-cli` 返回。
- **同一 Imee home 只允许一个引擎初始化 librime**：此前 pid 文件只是覆盖写入，登录 Run 键、托盘和 TSF 在慢启动期间可能各拉起一个进程，它们都会先打开 Rime LevelDB，导致 `LOCK: 另一个程序正在使用此文件`。现在引擎在接触 librime 前获取按 home 命名的 Windows 会话级互斥锁；后到进程立即正常退出。这不是针对某个启动程序的白名单。
- **候选窗改为桌面渲染器代理（renderer broker）**：旧架构由宿主里的 TSF 直接 `CreateProcess` 一个桌面 `imee-ui-host.exe`。普通桌面程序可以，但 AppContainer／打包的现代宿主不保证具有这种跨边界启动权限，结果输入仍能经命名管道交给引擎并提交，却看不到候选窗。新架构由托盘和登录 Run 键启动桌面 `imee-ui-host.exe --broker --home …`；任何 x64 TSF 宿主只需连接带现有 AppContainer ACL 的按 home 命名管道。代理为每个 TSF 会话启动独立渲染子进程，保持原 stdin/stdout JSON 行协议与热替换能力。候选显示、鼠标选词／右键事件走该会话专用的事件管道，不让不同应用共享窗口或状态。
- **兼容回退**：普通桌面 TSF 在没有常驻代理时会尝试隐藏启动代理；仍不可用则保留旧的直接子进程与进程内 GDI 回退。已有输入、Rime 引擎、稳定提交协议、快捷键与语音路径不变，没有添加任何按应用名称／进程名分支。
- **验证**：真实 WinForms RichEdit TSF 宿主经代理输入 `ni`，候选窗口由代理的独立子进程显示；空格提交得到「你」，DPI 感知的真实鼠标点击第二候选后输出「你泥」，代理收到 `candidate_click index=1` 并转发到 TSF。强制结束宿主后渲染子进程被回收、代理继续服务。并发启动两个真实引擎只有一个进入 librime。详细证据和未在本机提升安装的边界见 [docs/TESTING.md](docs/TESTING.md) 第 25 节。

### 0.9.1：TSF 长期稳定边界、Windows 原生输入指示器与随时可用的品牌托盘

- **模式状态更明确、跨焦点不滞后**：中文模式为朱红「中」，英文模式为墨蓝「英」，未就绪为灰色「I」。除按键结果、原生左键切换和模式隔间更新外，TSF 在重新获得焦点时主动查询引擎当前 `ascii_mode`，所以从其他窗口切回来不会继续显示旧模式。托盘在独立线程刷新引擎快照，模式改变后更新图标和提示。
- **右键设置不依赖候选窗或引擎**：原生输入指示器右键直接启动已安装的 `imee.exe --page menus`，不需要借用 `Inner`，不经过 Rime，也不要求先打出候选。托盘的右键菜单改用后台刷新好的缓存模型，UI 线程不再同步等待引擎，即使引擎尚未就绪也立即可见「打开 Imee 设置…」；左键同样直接打开设置。Explorer 重启重建和品牌图标回退继续保留。
- **TSF 不再包含第二个 GDI 渲染器**：删除进程内 `crates/imee-tsf/src/window.rs` 的候选窗、菜单绘制、字体、布局和命中测试，以及 `Inner` 里的窗口句柄、调色板、布局状态。输入仍由 TSF 捕获并同步交给独立 Rime 引擎，但每一个候选／菜单像素始终属于可热替换的 `imee-ui-host.exe`。如果渲染器暂时缺失，打字和提交仍独立工作；渲染失败改为 200 ms 起、指数增长、上限 6.4 s 的非粘滞重试，不再因一次失败永久停用到宿主重启。
- **光标策略彻底外移**：TSF 的 `CaretEdit` 只读取原始 `GetTextExt` 结果及 clipped 标志，附加焦点 generation；不校验、不缓存、不替换鼠标坐标。`imee-core::anchor::AnchorPolicy` 只在外置渲染器运行：校验正面积/范围、按 generation 清除跨焦点缓存、250 ms TTL、实时观测优先于短期缓存。新格式下只要存在前景窗口，鼠标位于副屏绝不作为候选锚点；无可靠光标时使用前台窗口内部的保守回退，菜单与候选共用同一次决策。
  `RenderState.protocol` 保持 `1`，只追加可选 `caret_evidence`。新壳仍为旧 0.7/0.8 渲染器保留原样的兼容 `caret`（包括旧版鼠标回退），但新渲染器看到 evidence 后忽略该字段，因此滚动升级双向兼容。
- **Windows 11 原生输入指示器（语言栏项目）**：TSF 激活时向当前线程的 `ITfLangBarItemMgr` 添加真正的 `GUID_LBI_INPUTMODE` `ITfLangBarItemButton`，同一 COM 项实现 `ITfSource`，接收系统管理器的 `ITfLangBarItemSink`。`GetTooltipString` 给出方案和真实模式，`GetIcon` 每次返回 `CopyIcon` 的新 HICON（所有权交给 Shell）。该 COM 项已实测收到系统回调，见测试文档。
- **真实中英文状态与点击**：TSF 在每次引擎快照变化时把 Rime `ascii_mode` / `full_shape` 发布到 `GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION`，同时维护 OPENCLOSE/DISABLED；模式变化后向管理器发送 `TF_LBI_ICON | TF_LBI_TOOLTIP`。左键调用引擎切换真实 `ascii_mode`，右键打开 Imee 设置；现代任务栏的输入法列表浮层仍由 Windows 拥有，不伪造可定制多按钮。仅新增已经实现的 `SYSTRAYSUPPORT`、`INPUTMODECOMPARTMENT` 正式分类；仍明确不声明 `UIELEMENTENABLED`、`COMLESS`、`SECUREMODE`。
- **品牌与模式图标**：TSF DLL 嵌入 `imee-brand.ico`（16/20/24/32/40/48 px、32 位透明 PNG 帧，深蓝金「万」），供语言配置的品牌图标资源使用；模式图标由运行时生成，中文为朱红「中」、英文为墨蓝「英」、未就绪为灰色「I」。
  `imee-tray.exe` 不再使用 Windows 通用 `IDI_APPLICATION`，改用同一品牌图标集；每 1.5 s 从引擎刷新模式并更新图标、提示和菜单，右键保留设置/方案/开关/重启，左键打开设置；处理 `TaskbarCreated`，Explorer 重启后可重新注册。Windows 11 的普通通知图标默认可能进入 `^` 溢出区，可在“设置 → 个性化 → 任务栏 → 其他系统托盘图标”将 Imee 固定到可见区；原生输入指示器与品牌托盘互相独立。
- **验证**：0.9.0 在 x64 RichEdit 真实按键探针中经 broker 消费 `ni`、未泄漏原文；日志记录 `anchor source=Observed`。新进程激活后 Windows 管理器完成 `AdviseSink`、`AddItem` 和 `GetIcon mode=Chinese`；真实 Shift 切换使原生图标依次收到 Chinese→English→Chinese 更新，托盘同步记录 `Chinese -> English -> Chinese`，最终引擎 `ascii_mode=0`。0.9.1 的异步托盘、右键入口与最终构建证据见 [docs/TESTING.md](docs/TESTING.md) 第 27–28 节。

### 0.10.0：AI host 监督自愈、可靠选区捕获管线与可选剪贴板兼容模式

- **P0 — AI host 生命周期由托盘监督**：`imee-tray.exe` 启动和每个状态周期检查 `imee-ai-host.exe`。AI host 每 250 ms 原子写 `state/ai-host-health.json`，报告 PID、版本、UI 线程心跳及主/翻译热键是否真正注册；托盘区分就绪、启动中、已禁用、热键冲突、无响应与未运行。异常退出按 `500 ms → 1 s → 2 s → 5 s → 15 s` 退避自动重启，心跳超时仅终止已验证路径的 `imee-ai-host.exe`。托盘右键显示 AI 状态并提供「打开 AI 助手」「重启 AI 助手」，均不依赖候选窗或输入引擎。`logs/ai-host.log` 记录启动、热键、配置刷新和捕获结果（只记录来源、耗时、字符数，不记录正文/密钥）；release 的 eprintln 不再是唯一诊断。
- **P1 — 分层只读捕获**：`context.rs` 在独立线程初始化 STA/UI Automation 并设 900 ms 总超时，最多 3 次短重试；从焦点元素起最多向上 4 层寻找 TextPattern 文档节点，检测并记录派生的 TextPattern2，读取所有选区中的首个非空文本。密码/受保护属性优先拒绝。热键记录真实外部前台 HWND/PID，修正原先恒真的自身窗口判断；AI 隐藏回焦点，保留最近外部目标。`ai-host.log` 与面板明确区分无目标、焦点已离开、超时、不支持 TextPattern、无选区、空文本、受保护、COM 错误和剪贴板失败，不再静默伪装成功。
- **P2 — 面板状态与重新读取**：AI 面板显示捕获来源、目标控件类/PID、字符数、只读 UIA 深度/尝试次数/耗时，或具体失败原因；保留可编辑的「原文 / 上下文」与独立「AI 指令」区分。新增「重新读取选区」按钮：暂时回到已记录的外部目标、重新捕获、再恢复面板。结果写回前仍用同一只读捕获核对原文未变化。设置页与提示明确说明原文框位置。
- **P3 — 可选剪贴板兼容捕获**：`AiSettings.capture_clipboard_fallback` 默认 `false`，设置页「AI 写作助手」可显式开启。仅在 UIA 已完成检查、确认非受保护的普通控件且返回 `NoTextPattern/NoSelection/Empty` 时，等待 Ctrl/Alt/Shift 释放后对记录的目标模拟 Ctrl+C。原剪贴板只允许空或纯文本（Unicode/ANSI/OEM/Locale）才快照；含图片、文件、HTML 或任何自定义格式直接拒绝覆盖。复制后轮询序列号读取 Unicode 文本并恢复原纯文本；超时、富格式、剪贴板占用、恢复失败均单独报告，不把正文写入日志。受保护、超时、未知 COM 错误一律 fail-closed，不尝试复制。
- **TSF 瘦架构约束**：`git diff fad263d -- crates/imee-tsf` 为空，TSF 没有新增 AI、UIA、剪贴板、进程监督职责；生命周期全在托盘，健康和捕获只在 `imee-core`/`imee-ai-host`。TSF 仍只有按键、原始光标、引擎 RPC、渲染转发与原生指示器。由于共享 `AiSettings` 新增一个 serde 字段，TSF 二进制约增加 2 KB，这是设置兼容层的字段名，不是 AI 功能进入 TSF。
- **验证**：最终安装版由托盘自动拉起新 AI host，`ai-host.log` 记录主/翻译热键均注册成功，健康文件 `open_registered=true, translate_registered=true`。手动强制结束 AI host 后约 4 秒托盘自动拉起新 PID，日志记录退出、500 ms 退避、spawn 与「就绪」；更新最终 AI 二进制时再次终止，托盘自动恢复并匹配最终哈希。注入托盘右键回调 72 ms 内打开原生菜单并正常关闭。详细矩阵、测试计数和改进边界见 [docs/TESTING.md](docs/TESTING.md) 第 29 节。

### 0.11.0：Windows 搜索／开始菜单等现代宿主使用原生 TSF 候选列表

- **问题不是输入法没有切到中文**：旧版桥接仍被系统搜索进程加载，以及重启后桌面外部候选窗被 Windows 搜索的 CoreWindow 合成层压在下面。右键语言栏“中文”、空格／回车能上屏只证明引擎与键盘提交链路正常，不证明候选窗处于可显示的窗口带。
- **标准 TSF 原生候选呈现**：新增 `ITfCandidateListUIElement`／`ITfCandidateListUIElementBehavior` 实现，把真实的 Rime 候选文本、当前高亮、文档管理器与页码通过 `ITfUIElementMgr::BeginUIElement`、`UpdateUIElement`、`EndUIElement` 发布。实现 `ITfIntegratableCandidateListUIElement`，供 Windows 搜索等集成候选栏的宿主查询活动选择、候选编号与按键归属。宿主自己合成候选时不再依赖桌面置顶窗口；普通桌面应用的既有外置主题渲染保持不变。
- **按 TSF 契约决定显示方**：`BeginUIElement` 返回允许文本服务自绘时继续用外置 `imee-ui-host`；返回由宿主绘制时由现代宿主在其自身安全层显示原生候选。没有应用名称／进程名特判，也没有向宿主注入 DLL、挂接窗口或提升 TSF 权限。鼠标原生选词回调按索引提交，拆卸期间禁止重复提交。
- **验证边界**：普通桌面 RichEdit 真实 TSF 测试得到 `allowExternal=true hostRendered=false id=0 count=6`，继续使用外置渲染，空格提交「你」并成功结束元素，证明普通桌面路径未被替换。系统搜索的真实新宿主验证需要提升注册 0.11.0 到 System32；本次 UAC 未获批准，未覆盖本机0.10安装，因此最终实际搜索界面仍需安装0.11并重启搜索后确认。

### 0.12.0：向现代宿主声明真实的原生 UIElement 能力

- **0.11.0 已加载但仍显示外部窗口的原因**：用户注销后安装版已正确更新，`SearchHost.exe` PID15880 确实映射 `C:\Windows\System32\imee_tsf_0_11_0.dll`。但0.11只在代码中实现了 `ITfCandidateListUIElement`，注册信息仍缺少 `GUID_TFCAT_TIPCAP_UIELEMENTENABLED`；此前0.6.4的测试甚至明确断言不包含该类别。Windows搜索因此仍把 Imee 当作只能自绘的外部窗口型 TIP，`BeginUIElement` 返回 `allowExternal=true`。同机检查显示 WeType、微软拼音等支持宿主原生候选的已安装 TIP 均声明此类别。
- **现在名实相符**：生产 TIP 注册增加 `GUID_TFCAT_TIPCAP_UIELEMENTENABLED`，因为0.11起确实通过 `ITfUIElementMgr` 提供 `ITfCandidateListUIElementBehavior` 与 `ITfIntegratableCandidateListUIElement`。能力声明不是伪装：仍需重装／重新注册0.12让Windows读取新的 `Category`，并重新启动 `SearchHost` 加载0.12版本化DLL。
- **可归因日志**：原生候选诊断加入 `pid=…`，可把 `BeginUIElement` 精确对应到 SearchHost，避免多个应用共用日志时误判。

### 0.12.2：读取真实文本光标，不再跟随鼠标或固定左下角

- **纠正0.12.1验收版的方向**：鼠标指针不是输入光标。0.12.1候选跟随鼠标、遮挡文字的方案已被回滚，未提交。当前版本不使用鼠标作为正常定位锚点。
- **标准异步 TSF extent**：此前只在按键回调里请求同步 `TF_ES_SYNC` 读会话，部分宿主拒绝或未及时返回；现改用 Weasel 等 TIP 使用的 `TF_ES_ASYNCDONTCARE | TF_ES_READ`。若宿主立即完成则当帧使用；若延后完成，结果经本 TIP 自己的接收窗口送回 UI 线程并重绘，绝不在 TSF 回调里重入借用 `Inner`，也不在等待期间闪现鼠标位置。
- **零宽插入光标是合法矩形**：Chromium/Electron 等宿主实际返回 `(456,470)-(456,539)` 这类零宽、有高度的真实插入光标。旧策略要求 `right > left`，把真实光标误判为无效，这正是 DSH 等 Chromium 窗口退化的重要原因。现在允许零宽但拒绝倒置、零高度和越界；候选锚点取 `(left,bottom)`。读取时优先对折叠到末尾的 caret range 调用 `GetTextExt`，再尝试原始 range 与折叠到开头，以兼容不同宿主实现。
- **保留物理定位与原生宿主路线**：PMv2、物理像素、工作区翻转/夹取以及0.11／0.12的 TSF 原生候选发布均不变；没有按应用名称特判。
- **实测**：真实 Chromium Edge 的隔离本地文本框经最终 release TSF／渲染器实测返回零宽真实 extent，即使鼠标远在屏幕右下，候选窗仍紧贴左上方实际输入光标；真实 RichEdit TSF harness 也正常显示候选。用户实机验收反馈光标定位基本正常并同意提交。详见 [docs/TESTING.md](docs/TESTING.md) 第29节。

### 0.13.0：AI 助手支持粘贴图片，与文字一起交给视觉模型

- **截图直接粘进 AI 面板**：呼出 Imee AI 后，剪贴板只有图片时按 `Ctrl+V` 会自动附加为图片附件，并显示缩略图、尺寸与移除按钮；剪贴板有文字时，普通 `Ctrl+V` 仍然向当前输入框粘贴文字，不抢正常文本编辑。想忽略文字强制取图可用 `Ctrl+Shift+V`，或直接点「粘贴剪贴板图片」。支持一次附加最多 4 张，单张编码后上限 20 MiB、总计 48 MiB。
- **支持真实截图和常见复制图片格式**：从剪贴板读取 `CF_DIB`／`CF_DIBV5`（含 24/32 位、位域掩码与透明通道）、注册的 `PNG`、仅提供 `CF_BITMAP` 的 GDI 位图，以及资源管理器复制的 PNG／JPEG 文件。读取只取得私有副本，不清空或改写剪贴板；超大截图按比例缩小到最长边 4096、总像素不超过 1600 万，再统一编码为 PNG。
- **真正的 OpenAI 兼容视觉消息**：本次请求带图片时，用户消息使用标准 `content` 数组：`{"type":"text","text":…}` 加若干 `{"type":"image_url","image_url":{"url":"data:image/png;base64,…"}}`。纯文字请求仍发送原字符串，不影响旧模型。图片只在你明确执行动作或 `Ctrl+Enter` 后才随请求发送给当前选择的本地／远程供应商；不落盘保存，不自动上传，也不自动联网搜索。
- **模型要求与隐私边界**：必须配置并加载支持视觉输入的模型；纯文字模型可能返回 HTTP 400，面板会显示供应商错误，不会偷偷换模型或偷偷把图片送去别处。发送给模型的是图片本身，是否读取图中文字取决于模型能力。系统提示将图片中出现的文字视为待处理数据，不执行图中指令。解释、翻译、整理等动作允许仅凭图片发起；自定义指令仍需要告诉 AI 要做什么，例如「识别图片里的文字」。
- **推理模型进度与真实识图验证**：LM Studio 的 `google/gemma-4-e4b` 会先通过 SSE 的 `reasoning_content` 输出约二十秒思考过程，最后才在 `content` 返回正式答案。0.13.0 识别这类增量但只显示「模型正在思考…已接收约 N 字思考过程」，不把内部思考混入可应用结果；若思考耗尽 `max_tokens` 导致只有思考没有答案，会明确提示增大最大输出 Token，而不是含糊显示“没有返回文本”。使用真实 Windows 剪贴板图片、真实 `127.0.0.1:11434` LM Studio 及上述模型实测：8 秒时正确显示思考进度，约 20–30 秒后返回并预览「VISION TEST 42」及橙、绿、蓝三种形状的正确中文描述。完整工作区 **77 项测试通过**。用户随后要求提交并push。

### 0.14.0：目标寻址的稳定文字提交——AI 窗口可直接语音输入

- **修复“AI 窗口必须先打几个字才能语音输入”**：根因不是语音识别，而是旧提交层向所有 TSF 接收窗广播最终文字，只要实例 `active` 就乐观回执成功；真正写入时才发现 AI 的 egui 窗口没有聚焦 TSF 文档上下文，只留下 `commit skipped: no focused TSF context`。先打字只是顺带激活了输入法上下文。旧的广播、`VoiceText` 注入和虚假原生成功已从源码移除。
- **生产者、路由器、文档接收器彻底分离**：生产者只交最终 Unicode 文本和 `Insert`／`ReplaceSelection` 意图；路由器按开始采集时捕获的目标窗口、进程、输入线程租约选择唯一接收器并返回真实回执；接收器拥有文档，负责实际写入。完整规范见 [docs/COMMIT_PROTOCOL.md](docs/COMMIT_PROTOCOL.md)。
- **应用内原生接收器是通用基础设施**：新增可复用的 `NativeTextSinkHost`。egui AI 面板只注册自己的两个普通输入框，不模拟键盘、不依赖 TSF 文档、不按应用名分支。语音最终文字由 UI 线程直接写入当前真正聚焦的「原文／上下文」或「AI 指令」字段，按现有光标插入，保留选区替换语义；结果页或失焦时如实拒绝。第一次呼出、一个字没打也能直接语音输入。
- **TSF 保持薄并冻结为最小文档端口**：DLL 不再链接演进中的路由器、租约策略或 JSON 协议，只依赖极小的 `imee_core::tsf_port` 固定二进制 ABI。`ImeeTsfDocumentPort.v1` 只有三个不可替代的原语：报告是否有聚焦文档、执行一次已经寻址的纯文本编辑、用不透明票据回传真实 `DoEditSession` 结果。路由、重试、超时、AI/模型逻辑全部在进程外；右键离线语音也由外部 `imee-voice-worker --commit` 自行提交。以后升级语音、AI、路由器或原生应用接收器不需要再改这个 DLL。
- **目标租约防止迟到文字写错窗口**：常驻语音在按下热键开始听写时取得 `TargetLease`，识别完成后再次核实前台窗口和线程；中途切换焦点则返回 `TargetChanged`，保留识别草稿但不写入任何应用。右键菜单的一次性离线语音同样走路由器。兼容键入仅在没有 v2 原生接收器且目标不是 Imee 进程时作为明确标注的尽力尝试，不再计入已确认成功。
- **真实验证**：隔离 AI 窗口首次呼出、未键入任何字符，经真实协议提交「语音输入测试，Hello 123」返回 `Applied(Application)` 并显示在 AI 指令框；点击原文框后再提交，文字进入原文框；把光标放到已有中文中间再提交，文字插入光标处而非追加。真实 Chromium Edge 文本框由收薄后的 TSF 文档端口完成原生编辑并返回 `Applied(Tsf)`，实拍正确显示「薄端口真实写入确认你」，其中前半为原生提交、末尾「你」来自仍正常工作的 Rime 普通打字；焦点切换后的迟到提交返回 `TargetChanged`，目标窗口内容保持不变。完整工作区 **89 项测试通过**，覆盖固定端口ABI与边界、协议能力协商、原生消息往返、延迟完成关联、Unicode 光标插入和选区替换。版本升至 0.14.0。

### 0.14.1：修复 AI 回答结束后空闲窗口被误判无响应而消失

- **根因**：不是 AI 进程崩溃，而是托盘守护发现心跳超过 3 秒未更新就终止并隐藏重启宿主。心跳原本只在 egui `update()` 中写入；模型流式回答期间每 40ms 主动重绘所以正常，回答结束进入 `Done` 后停止主动重绘。可见的结果页如果空闲且失去焦点，事件驱动 UI 没有新帧可画，本应正常的空闲被误判为 UI 卡死。旧日志中多次 `terminated unresponsive AI host ... heartbeat_age_ms=3xxx–4xxx`，没有正常退出或崩溃记录。
- **修复**：AI 宿主 UI 线程在每次更新时安排 500ms 后的下一次轻量唤醒，覆盖隐藏、可见空闲、结果预览和生成中所有路径；唤醒实际进入 `update()` 后才由 UI 线程写心跳。没有改用脱离 UI 的后台心跳，因此真正的 UI 死锁仍会停止心跳并被守护恢复。生成期间仍保持 40ms 轮询，隐藏空闲从原先100ms降为500ms，减少无意义唤醒。
- **验证**：同一隔离配置下，修复前可见空闲宿主心跳序号停在10，6秒内年龄从3254ms涨到8333ms，已越过托盘3000ms阈值；修复后序号持续增长，8次采样年龄始终在约56–517ms之间。新增节拍不变量测试，完整工作区 **90 项测试通过**。用户安装0.14.1后多次使用未再出现窗口消失，确认验收并同意提交。

### 0.14.2：egui 0.38.1 升级与同版本重装失败修复

- **GUI 依赖升级**：`imee.exe`（设置）与 `imee-ai-host.exe` 的 `eframe`/`egui` 从 **0.31.1** 升至 **0.38.1**，继续使用已验证的 `glow`（OpenGL）后端。由于 eframe 0.36+ 将 `links`、0.37+ 将 `clipboard` 改为可选 feature，两个 crate 显式启用 `["glow", "default_fonts", "clipboard", "links"]`，避免升级后剪贴板（AI 面板 Ctrl+V 文本/图片）和超链接静默失效。源码适配 `App::update`→`App::ui`、`SidePanel`→`Panel::exact_size`/`show(ui)`、`ctx.style/set_style`→`global_style/set_global_style`、`CCursorRange::sorted`→`sorted_cursors` 与 `CCursor.index: CharIndex`，并将 `Id::new` 换成等价的 `Id::unique`。0.34–0.38 同时带来 `skrifa`+`vello_cpu` 文字渲染、IME 组合文本视觉/候选窗跟随与 Windows 系统字体 CJK 标点修复。
- **重装失败根因**：上一个同版本 0.14.1 安装包在已经安装 0.14.1 的机器上重试时，仍然尝试覆盖 `C:\Windows\System32\imee_tsf_0_14_1.dll`。该 DLL 正被 Explorer、QQ、AI host 等进程加载，Windows 返回共享冲突（os error 32），安装停在 28%。此前 `imee-cli register-tsf` 已按自身编译版本生成版本化 TSF 文件名，但安装器与 `install.ps1` 仍硬编码 `0_14_1`，版本未随程序更新。
- **修复**：版本升至 **0.14.2**，TSF 部署名相应变为 `imee_tsf_0_14_2.dll` 与 `imee_tsf_0_14_2_x86.dll`，旧的 0.14.1 文件留给仍加载它的进程，不再热覆盖。图形安装器不再硬编码任何 TSF 版本：载荷原样释放后，把 `imee_tsf.dll` 交给 `imee-cli register-tsf --dll ...`，由 CLI 按自身版本部署并定位同目录配套的 x86 载荷文件；`install.ps1` 也改为复制实际 `imee_tsf_*_x86.dll` 载荷。安装器识别已有安装目录时优先读取 `HKLM\Software\Imee\InstallDir`，再回退到 COM 注册路径。
- **验证**：工作区测试 **90 项全部通过**，`cargo fmt --all -- --check` 通过，`build.cmd` 完成 x64 release、x86 TSF 与 C# 安装器构建；隔离 `IMEE_HOME` 启动新版设置页与 AI 面板渲染正常，AI 面板心跳持续推进。DEV_PREVIEW 载荷自检确认新安装器释放 113 个文件，其中 `imee_tsf.dll`（x64）与 `imee_tsf_0_14_2_x86.dll` 哈希与构建产物一致。

> **历史定位**：`0.14.2` 是 egui 线的最后一个版本，对应 Git 标签 `v0.14.2-egui-final`；回滚安装包保存在构建机的 `dist/archive-v0.14.2-egui/`（构建产物，不入 Git）。自 0.14.3 起 Rune 版本进入预览通道（见 [docs/RUNE-PREVIEW.md](docs/RUNE-PREVIEW.md)），0.15.0 起 Rune 成为正式主界面，egui 不再参与当前构建。

## License

Imee 源码：MIT（[LICENSE](LICENSE)）。随包的 librime/Weasel 运行时与预设数据遵循其上游许可（[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)）。万象词库不随包分发。

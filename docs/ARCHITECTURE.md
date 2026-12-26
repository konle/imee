# Imee 架构与跨平台路线

## 当前可运行结构（0.15.0，Windows）

```text
Windows 应用（Win32/WinForms/UWP/Chromium 等 TSF 宿主）
  └─ imee_tsf_0_15_0.dll：薄 TSF 桥（按键、光标、原生候选元素、冻结的文档提交端口；不含候选绘制）
          │ 本机命名管道（JSON 协议，向后兼容地增加字段）
          ▼
     imee-engine.exe：唯一的 librime 实例、会话表、方案/开关菜单、状态发布与持久化
          ▲                    ▲                    ▲
          │ 渲染快照/事件       │ 引擎查询/动作       │ CLI
   imee-ui-host.exe       imee-tray.exe        imee-cli.exe
   --broker + 每会话原生  托盘 + AI supervisor
   GDI 渲染子进程（四层主题/背景/壁纸/柔光玻璃）

   imee.exe（Rune 设置，7 页）   imee-ai-host.exe（Rune AI 面板）   imee-voice-worker.exe（语音服务/悬浮胶囊）
```

- `imee-core` 是共享 Rust 核心：配置、四层主题 Token 与背景合成（`appearance`/`background`）、目录/YAML、协议、Rime FFI、提交/渲染协议、选项存储、更新供应链及 Win32 原生动态菜单构建器。引擎协议不包含 GDI 或 TSF 类型。
- `imee-engine` 拥有唯一 librime 实例及所有 Rime session。用户操作引起开关变化后先原子写入 `state/options.json`，再向同方案其它活动 session 重放固定值。自动 `reset:` 不写盘。
- `imee-tray` 不持有 Rime 状态，仅查询菜单、发送动作，由引擎统一广播；同时监督 `imee-ai-host.exe` 生命周期。托盘退出不影响正在输入的 TSF 会话和引擎。
- **0.15.0 界面栈**：设置中心 `imee.exe` 与 AI 面板 `imee-ai-host.exe` 使用 **Rune**（`anomalyco/rune`，工作区以 git rev `080b6271e3f0d3e15b2d7c0a718265217a6a8084` 固定，`Cargo.lock` 同步锁定）；候选窗、菜单、托盘、语音胶囊为原生 Win32/GDI。二者都不是 GPUI；当前依赖树不含 eframe/egui，最后一代 egui 实现（0.14.2）归档在标签 `v0.14.2-egui-final`。
- **候选窗主题与背景**：`imee-core::appearance` 定义四层共享 Token 并解析 `ResolvedTheme`/`ResolvedBackdrop`；Rune 设置预览与 `imee-ui-host` 原生 GDI 宿主消费同一解析结果。背景支持纯色、托管本地图片、Windows 桌面壁纸与安全柔光玻璃回退，并以逐像素最差对比度自动蒙层保证可读性；详见 [CANDIDATE-THEMES.md](CANDIDATE-THEMES.md)。
- **安装/升级**：`packaging/ImeeSetup.cs` 执行事务式升级：旧版确认 → 同级隔离 staging 解压与校验 → 停止旧代（先托盘后子进程）→ 旧目录改名备份 → 同卷原子切换 → 注册/部署/启动；失败回滚旧目录并恢复旧 TSF 注册与旧托盘。用户数据始终位于 `%LOCALAPPDATA%\Imee`，不随程序目录切换。正式包版本标记为 `BUILD-INFO.txt`，兼容历史预览的 `RUNE-PREVIEW.txt`；实际安装验收记录不随公开仓库分发。

> 以下 0.1.4–0.14.0 各节保留架构演进记录；其中 TSF 进程内 GDI 回退（0.9.1 已移除）、`eframe/egui` 设置界面与 AI 面板（0.14.2 后由 Rune 取代）以及旧安装器流程均已被后续版本取代，当前状态以本节与文末 0.15.0 节为准。

## 为什么升级以前要注销

TSF 是进程内 COM DLL：Explorer、QQ、终端等各自把同一路径的 DLL 映射进地址空间。正在映射的 DLL 文件不能被覆盖；Windows 也不会把已加载机器码自动换成新版本。Imee 0.1.2 把频繁变化的候选绘制、菜单逻辑和引擎客户端都放在这个 DLL 里，所以安装器只能写版本化文件名：新进程加载新 DLL，已加载旧 DLL 的进程仍运行旧代码，用户感知就是「要注销/重启才全生效」。

Weasel 等成熟前端把常驻职责放在独立服务器进程：宿主内只留很薄的 TSF 桥接，候选窗口由服务器进程绘制，升级主要替换并重启服务器。Imee 0.1.3 先把**引擎、开关状态广播、托盘和设置**移出 TSF；0.1.4 再把**候选窗、完整面板与右键菜单绘制**移入 `imee-ui-host.exe`。TSF 只把快照写成 JSON 行，并接收候选索引/语义点击事件；宿主结束或升级时，旧 TSF 保留进程内 GDI 回退，下一帧重新拉起磁盘上的新宿主。

### 0.1.4 已实现的热替换边界

1. TSF shim 保留按键、提交文字、光标查询及引擎会话；需要界面时懒启动同目录 `imee-ui-host.exe`。宿主是当前进程的子进程，随 TSF 失活/进程自然退出而结束，不留下常驻孤儿。
2. `imee-ui-host.exe` 拥有候选窗、完整面板、界面主题与原生右键菜单。TSF 发送快照；宿主回传候选索引、菜单语义点击、右键命令。视觉、布局、主题和动态菜单可只更新宿主。
3. 升级器停止旧 engine/tray/host 并替换文件；下一次输入自动拉起新宿主。已经实测同一次 TSF 宿主进程保留 PID，新宿主从磁盘启动并重建界面。
4. **仍需注意**：本次首次建立稳定桥接，从0.1.3较旧的内嵌 GDI TSF 升级到0.1.4，旧应用内已经映射的旧 DLL 不会自动变成新桥接，需要正常退出该应用一次。未来 shim 自身不可避免的大版本修改仍按版本化 DLL 发布；只改宿主/引擎的更新不需要退出宿主应用，也不需要注销 Windows。协议目前为严格版本号1，未知字段忽略；尚未实现多版本并行宿主协商。

跨进程无激活窗口、点击路由与宿主崩溃后自动重生已在真实 TSF/WinForms RichEdit 宿主回归；系统级升级器热替换0.1.4→0.1.5仍需在后续发布时实测，不能把实验进程替换等同于已经完成所有升级场景。

## 共享内核与 Android

可共享的是 Rust 引擎层的方案/菜单/状态/协议与 librime C ABI；Windows 的 TSF、GDI、命名管道不是 Android API。Android 目标结构：

- Kotlin `InputMethodService` 拥有键盘、候选栏、设置 Activity；不共享 Windows Rune/GDI。
- Rust 核心增加 Kotlin/JNI（或 UniFFI）边界，在同一 Android 进程内持有 librime 会话；使用 Android 私有目录保存部署、词库与 `options.json`。
- 每个 ABI 随 APK 打包 `librime-evo` 及 Lua/组句依赖的 `.so`，不能加载 Windows `rime.dll`。首期只以 `arm64-v8a` 为正式目标，模拟器另加 `x86_64`。
- 当前工作环境没有 JDK、Android SDK、NDK 或 Gradle，也没有 Android 设备；因此本仓库现状**没有可安装 Android APK**。在看到工程可编译、真机输入法可注册并上屏前，不把架构图当作 Android 已交付。

## 离线语音转文字

约束是默认离线、不向云端发送按键或音频。计划把它做成独立于 Rime 的可选本地模块，而不是把大模型塞入 TSF 进程：

- Windows/Android 共用 Rust `imee-voice` 门面，推理使用随应用本地运行的 ONNX Runtime，例如 sherpa-onnx 的 Paraformer/Zipformer 中文离线模型（量化版通常比桌面 Whisper small 更小，更适合 CPU 和移动端；最终引擎与模型需实测选型）。
- 麦克风音频只写进程内环形缓冲，VAD 判定一段话结束后本地推理，确认文字以普通提交路径上屏；无 TTS 联网、无遥测。模型文件与许可证单独分发/校验哈希，离线安装，不由安装器联网下载。
- Android 录音需 `RECORD_AUDIO` 权限与前台服务约束；Windows 需麦克风权限。模型体积、内存、CPU 指令集和中文准确率必须分别验收。
- **0.1.5 Windows 实验实现**：`imee-core::voice` 通过系统 `System.Speech` 的实机 `zh-CN` 离线听写引擎识别一段语音（Rust 进程不联网），候选右键选择本地识别后，后台线程把文本投递回 TSF 的接收窗口并由 `insert_text` 提交。`imee-cli voice-check` 已验证 `MS-2052-80-DESK`、离线中文模型和 DictationGrammar 可加载；没有采集真实说话音频，因此麦克风端到端准确率、降噪和超时体验尚未验收，也未集成任何 ONNX/Whisper 本地大模型。Android 语音仍未实现。
- **0.1.6 离线文件转写验收**：新增 `transcribe_wave` 与 `imee-cli voice-transcribe --wav`，用 `SpeechRecognitionEngine.SetInputToWaveFile` 离线处理 PCM WAV。以本机 `Microsoft Huihui Desktop` 合成「今天天气很好」的104730字节 WAV，再由独立 Imee 进程识别，实际输出恰好「今天天气很好」（6字，exit0）。这验证了真实离线识别链路，不采集物理麦克风；真实说话仍待用户体验。

## 0.1.7 外观设置分发与私有字体

`settings.json` 是设置唯一真源；GUI 原子写入。已激活 TSF 宿主在每次按键前重新读取（复用现有 refresh_settings），下一次快照把 `palette/scale/show_comments/candidate_font/candidate_font_path` 发送给独立 UI 宿主，宿主对同一窗口调用重绘。对于已经映射旧版实验 DLL 的进程仍不能注入更新代码，这是二进制热替换边界，不是设置保存问题。第三方字体通过纯 Rust sfnt `name` 表读取族名、原子复制到 `<安装目录>/fonts`，宿主用 `AddFontResourceExW(FR_PRIVATE)` 进程内私有加载，不污染系统字体。

## 0.1.8 DPI 坐标一致性

Windows 高分屏有多个坐标空间。Electron/Chromium TSF 宿主为 PMv2、150% 下光标物理矩形需直接作为屏幕物理坐标使用；DPI-unaware helper 的坐标被系统虚拟化，绘制表面还会被 DWM 位图放大。独立宿主现在最早阶段声明 PMv2，GDI 使用物理像素；从 `GetDpiForWindow` 取得96基数乘数，`effective_scale = candidate_scale * dpi/96`。字体像素、边距、圆角、命中测试全部共用 effective_scale，避免只放大字形却保留旧几何或反之。

## 0.1.9 官方万象供应链

`imee-core::upstream` 将 Wanxiang 源分成两种模式：用户已有目录只读镜像；Imee 托管目录可下载升级。官方 GitHub Release 通过 API 查询 tag、资产大小与 `sha256:` digest，语法模型位于官方 `RIME-LMDG`（API 资产域名可能规范化为 `rime-wanxiang-data`，两者均属 amzxyz，白名单限定 HTTPS 前缀）。纯 Rust SHA-256 验证归档、语法与逐文件摘要；系统 tar 解到专用 staging，校验后复制到托管目录。`ManagedInstall.file_digests` 是三方合并的基线：新包中的文件若本地 SHA 与旧基线不同即视为用户编辑并保留，只升级没改的官方文件。清单 `.imee-wanxiang.json` 在镜像阶段忽略。GUI 的下载/检查在后台线程，成功安装后沿用现有 stop→mirror→deploy→probe→start 流程启用。

### 0.2.0 两层方案选择

官方资产（辅助码词库）与基础拼音/双拼 algebra 是两个维度。`InstallReport.scheme` 和 manifest `scheme` 持久化实际选择；`replace_scheme_tokens` 按上游 Lua 的 token 边界，只改 `wanxiang_algebra:/<profile>/` 后的已知方案名，不触碰 `/直接辅助`、`/间接辅助`、模糊音、`/26jian` 或注释选项列表文字。`apply_input_scheme` 对现有根目录 `.custom.yaml` 做最小替换，缺失时从包内 `custom/` 初始化五份官方文件，确保 Rime 实际读取的是根目录 patcher 文件而非未生效的嵌套模板。替换后由既有部署流程重新生成 `build/*.schema.yaml` 并真实 probe；QA 已确认小鹤 `gw→给/gx→挂/gz→够` 与 `gwsk→给`。

### 0.2.1 单一尺寸模型

`imee-ui-host` 仍是 Per-Monitor V2 aware：这让 `GetWindowRect`/TSF 光标/工作区都是真实物理像素，GDI直接在同像素表面绘制，避免0.1.7的位图拉伸与错位。但布局不再乘 `GetDpiForWindow/96`。`candidate_scale` 是唯一乘数，基准字体和所有尺寸由它缩放，同一全局设置在任何宿主应用、任何系统缩放百分比下得到同一物理像素观感（跨不同物理PPI显示器时物理像素大小按硬件本身不同）。菜单沿用同一物理基准。这样不必也无法给各应用分别补偿旧内嵌渲染器差异；长期方案是旧进程一次性迁移后全部使用同一宿主。若未来提供自动 OS缩放，应是明确可见的全局选项，不能按应用隐性决定。

### 0.3.0 稳定桥与外观所有权

依赖方向固定为：GUI 原子持久化统一设置 → 发出固定注册消息 `Imee.SettingsChanged.v1` → 各独立宿主自行读盘并比较 `RuntimeAppearance` → 仅在归一化外观变化时重载字体、重算布局、重绘可见的候选/菜单。消息只是无数据的唤醒；不需要发件人枚举进程，也不存在某应用专属设置副本。TSF 保留通用按键、候选快照、光标、提交和语义事件；`RenderState` 的旧 palette/scale/comments/font 字段供尚未升级的 helper 回退，`appearance_owner=2` 明示新宿主所有。旧 TSF 启动新宿主时，新宿主仍优先以磁盘为准，所以不需要同步升级所有进程。新增外观字段的变更面只有 core Settings/RuntimeAppearance、GUI、helper，TSF 保持冻结。只有必须进入进程内完成的新 TSF 能力才要求相关应用重启；不通过注入/远程卸载规避 Windows 边界。私有外部字体由 helper 自己以 `AddFontResourceExW(FR_PRIVATE)` 加载；公开 GDI 族名取英文 legacy 名称。

### 0.4.0 配置预览与语音工作进程

安装器优先解析现有 `settings.json` 的 `wanxiang_path`，仅在无配置时回退旧 Rime 默认。GUI 预览用 HKCU 后 HKLM 的字体注册值定位字体文件，将选中字体装入独立 egui 家族（这是 0.4.0–0.14.2 egui 时代的实现；0.15.0 起 Rune 预览直接加载真实字体，见 0.15.0 节）；私有字体读持久化副本。语音配置 `Settings.voice` 持久化在统一设置文件。`imee-voice-worker.exe` 是独立进程并用官方 `sherpa-onnx` Rust crate 静态链接推理内核；模型仅由用户按钮按需下载到 `<Imee home>/models/sense-voice-int8`，不走安装器或网络推理。TSF 的 `VoiceInput` 动作在工作线程调用 worker `listen --home <home>`，worker 自读 `voice` 配置，`cpal` WASAPI 采集→混单声道→线性重采样16k→SenseVoice CPU离线解码，stdout 最后一行 JSON 回传纯文本，TSF 通过现有 `VoiceText` 语义事件在活动编辑会话提交。错误通过 `VoiceError` 记录日志。当前每次动作一个短命进程，模型启动约1秒；未来常驻/流式后端可替换 worker 而不改薄桥语义。Ollama 与任何网络服务都不在此语音调用链。

## Rime 运行时分发

### 0.5.0 常驻语音控制面

语音服务与 Rime 引擎/TSF 渲染器继续进程隔离。`serve` 主线程拥有 native overlay 和热键注册；命令线程拥有热态 `Engine` 与 cpal 捕获流；GUI 设置页只负责持久化和唤醒。捕获 PCM 存内存，常驻 worker 累积解码仅更新独立悬浮窗，不写应用。0.5.0 最初的 TSF 广播提交已由下方 0.14.0 的目标寻址提交协议取代；流式草稿/最终模型、VAD、热词重打分仍只在 worker 内演进，不进入提交层或外观宿主。

### 0.14.0 目标寻址的稳定文字提交

文字提交拆成三个中立角色：生产者只提交最终纯文本与编辑意图；路由器用目标租约绑定前台窗口、进程和输入线程，选择唯一接收器并返回真实回执；接收器拥有文档并负责实际编辑。应用内原生接收器与 TSF 接收器是平等实现，TSF 保持薄且无业务逻辑。

流式语音在开始采集时取得 `TargetLease`，最终文本只在结束时以该租约提交；中途切换焦点则拒绝且不写入新窗口。AI 结果在用户确认并核实原选区后以同一入口提交，替换与插入是显式意图。0.14.x 的 egui AI 面板通过通用 `NativeTextSinkHost` 注册自己的原文与指令输入框，按真实焦点选择字段并在 egui 字符光标处修改文本缓冲；不需要先键入字符来激活 TSF，也不按进程名写特例。0.15.0 的 Rune AI 面板继续接入同一 `NativeTextSinkHost`/提交协议。

应用内接收器使用带版本和请求标识的有界 JSON envelope 经 `WM_COPYDATA` 发给 `ImeeNativeTextSink.v2`，由 UI 线程完成真实编辑后直接回执。TSF DLL 不链接这套演进中的路由器：它只保留冻结的 `ImeeTsfDocumentPort.v1` 固定二进制原语，提供“查询聚焦文档”“执行一次已寻址编辑”“用不透明票据回传真实编辑会话结果”三种操作，不包含寻址、租约、重试、超时策略、模型或 AI 逻辑。TSF 的语音/菜单等生产者全部在进程外，右键离线语音由 `imee-voice-worker --commit` 自行取得租约并提交。超时只算未确认；只有没有任何匹配的原生接收器且目标不是 Imee 进程时，才保留明确标注、未经确认的兼容 Unicode 键入。详见 [COMMIT_PROTOCOL.md](COMMIT_PROTOCOL.md)。

开发机最初从已安装 Weasel 1.17.0 读取 `rime.dll` 和共享数据，随后曾将该运行时原样固定在仓库 `vendor/rime/win-x64`。现已移除仓库内的 librime 二进制：`runtime/rime-runtime.json` 固定官方 `rime/librime` Release 的资产、版本、插件与 SHA-256；`scripts/prepare-rime.ps1` / `prepare-rime.sh` 在构建期间下载官方预编译包并校验到 `target/rime-runtime/<version>/<platform>/`，仓库只保留共享预设与许可数据 `runtime/rime-data/`。Windows 与 macOS 共用这一清单（macOS universal 包含 `librime*.dylib` 与 `rime-plugins/`），显式 `-RimeRuntimeDir` / `IMEE_RIME_RUNTIME_DIR` 仍作为实验覆盖；`build-release.ps1` 默认自动准备运行时。当前固定版本为 1.19.0，清单同时保留 1.17.0 作为回退条目（1.17.0 与先前 vendored `rime.dll` 哈希 `86b4c7357d4c6d293ce5589b234d8859ca2ac30923a03bedfa3926eeaf97fb0b` 一致）；后续升级需在 Windows 与 macOS 上重新跑 Wanxiang 部署/Lua/OpenCC 回归并更新许可证说明。

## 跨平台接入：macOS InputMethodKit 前端（进行中）

Windows 与 macOS 共享 `imee-core` / `imee-engine` / `imee-cli` 的 Rust 引擎、YAML 菜单模型和 JSON 协议，平台前端按目标系统分别实现：

- **IPC / 路径 / 运行时**：`imee-core::ipc` 在 Windows 使用命名管道，在 Unix 使用 `/tmp/imee-*.sock` Unix domain socket；`AppPaths` 在 macOS 使用 `~/Library/Application Support/Imee`，`rime.rs` 用 `dlopen` 加载 `librime*.dylib`，`runtime.rs` 从 `Contents/Frameworks` 与 `Contents/Resources/rime-data` 解析应用包内运行时；`instance.rs` 在 Unix 使用 `flock`；凭据在 macOS 走登录 Keychain。
- **macOS 输入法前端**：`macos/InputMethod/` 为 Swift + InputMethodKit + AppKit 的约 500 行 MVP，`EngineClient` 通过同一 Unix socket 协议与 `imee-engine` 通信并自动拉起引擎，原生 `NSPanel` 渲染候选窗与 `Ctrl + \`` 状态面板，`NSStatusItem` 提供菜单栏入口；`scripts/build-macos.sh` 组装 `Imee.app`、复制官方 universal librime/dylib/plugins、共享 `rime-data` 并 ad-hoc/Developer ID 签名、打包 zip。
- **Rune 设置**：`imee-gui` 去掉无条件 Windows 依赖与 `creation_flags`，字体枚举在 mac 上通过扫描系统字体目录的 OpenType `name` 表实现，AI 面板唤醒/目录打开按平台分支；`cargo check --target x86_64-apple-darwin -p imee-gui` 已通过。
- **未完成边界**：macOS 语音 worker/全局热键、AI 选区捕获与原生提交、universal2 合并、正式公证仍需在真实 Mac 上开发验收；当前 Windows 构建与回归保持通过。

## 0.15.0 Rune 主界面、候选窗主题/背景与事务式安装器

### Rune 设置与 AI 面板

- `imee-gui`（`imee.exe`，7 个设置页面）与 `imee-ai-host`（`imee-ai-host.exe`）从 eframe/egui 迁到 **Rune**（`anomalyco/rune`）。工作区在根 `Cargo.toml` 以 git rev `080b6271e3f0d3e15b2d7c0a718265217a6a8084` 固定 `rune`，`Cargo.lock` 锁定同一 rev 及其 `rune-*` 依赖；两个 crate 直接依赖 `rune` facade，`imee-gui` 保留 `rfd` 负责原生文件对话框。当前锁文件不含 `eframe`/`egui`/`egui-winit`/`egui_glow`/`winit`/`glow`。
- Rune 只替换 UI 层：设置业务、DPAPI 凭据、供应商/SSE、选区捕获、剪贴板图片与 `NativeTextSinkHost` 等模块保留。`imee-gui`/`imee-ai-host` 的 `cargo test` 直接运行生产 Rune 视图与事件处理器的 headless runtime（合成指针/键盘，断言内存状态、磁盘设置、安全模型与无障碍树），分别覆盖 15 项与 22 项。
- 原生窗口冒烟（0.14.3 预览构建）：`imee.exe --page general` 为 `RuneWindow` 类、标题 `Imee 输入法`；`imee-ai-host.exe` 为 `RuneWindow` 类、标题 `Imee AI`，`WM_CLOSE` 隐藏后同一 HWND 可被热键消息重新显示并持续写心跳。
- 最后一代 egui 实现发布于 0.14.2，归档标签 `v0.14.2-egui-final`（回滚包 `dist/archive-v0.14.2-egui/` 为构建产物，不入 Git）；Rune 迁移对齐范围与人工验收边界见 [research/gui/rune-migration-report.md](research/gui/rune-migration-report.md)。本机验收流水账与截图不随公开仓库分发。

### 候选窗主题与背景

- 四层共享 Token 定义于 `crates/imee-core/src/appearance.rs`：`ThemePalette`（配色）、`ThemeTypography`（字体）、`ThemeShape`（圆角/边框/玻璃不透明度等）、`ThemeSettings`（布局/密度/选中态/注释/分页/品牌/提示）；`schema_version=1`、范围归一化、自动深浅配对、15 套内置主题、自定义主题与旧 `palette` 迁移。字段、主题清单与导入/导出格式见 [CANDIDATE-THEMES.md](CANDIDATE-THEMES.md)。
- `imee-ui-host` 原生 GDI 宿主与 Rune 设置预览消费同一份 `ResolvedTheme`/`ResolvedBackdrop`：设置页解析当前主题、系统深浅/强调色、高对比、RDP/`IMEE_REDUCE_EFFECTS` 降级与背景；宿主读取 `settings.json`，收到 `Imee.SettingsChanged.v1` 后即时重绘。
- 背景与质感（`crates/imee-core/src/background.rs` 及 `appearance` 背景 Token）：`solid`/`image`/`wallpaper`/`acrylic`；本地图片经校验、规范化并托管复制到 `<home>/themes/backgrounds/bg-<hash>.png`；`cover`/`contain`/`tile`；图片贡献、预渲染模糊、主题蒙层与逐像素最差对比度自动可读性保护（正文 ≥4.5:1、次要 ≥3:1、高对比 7:1）。
- 玻璃安全策略：当前 Win11 26300 上 GDI 窗口启用 native accent 会内容不可见，默认不启用；壁纸可读时以模糊/着色壁纸样本作不透明柔光背景，无壁纸时才用受控 layered alpha + 主题纯色；高对比、RDP 或 `IMEE_REDUCE_EFFECTS=1` 回退实色，`IMEE_NATIVE_ACRYLIC=1` 仅诊断 opt-in。GDI 宿主按资源路径/大小/修改时间、背景 Token、主题色、窗口尺寸与缩放缓存已合成位图，避免逐键重复解码/模糊；菜单不绘背景图。
- 主题包 `.imeetheme.json` 自包含 base64 背景资源；导入校验格式/版本/资源名/MIME/大小与解码，重新规范化/哈希后写入托管目录；旧纯 `ThemeSpec` 兼容，引用图片但本机缺资源时明确报错。设计说明见 [CANDIDATE-THEMES.md](CANDIDATE-THEMES.md)。
- 颜色调色与原生预览：设置页的高级角色色块打开 HSV 调色盘，拖动只改变内存中的单 token 草稿；「确定」才把 `#rrggbb` 写入自定义主题、保存并广播，「取消」/Esc 丢弃，「恢复继承」清空可选覆盖。外观页右侧固定停靠区由设置页启动独立 `imee-ui-host.exe` 子进程；设置页发送仅 GUI 使用的 `HostCommand::Preview { render, appearance, dock }`，宿主把草稿与中性示例快照送入真实 `Render` 共用的 appearance 解析、`apply_with`、`show_candidate_window`、布局与 GDI 绘制，唯一不同是放置坐标以物理像素停靠矩形为准而非 TSF 光标。TSF 不发送也不处理该命令；草稿不写盘、不广播，不影响正在进行的输入。设置窗失去前台/最小化/切页时隐藏或关闭预览子进程。

### 事务式安装器与版本化 TSF

- `packaging/ImeeSetup.cs` 将升级做成事务：先在同一父目录的隐藏 `.Imee.imee-staging-<guid>` 完整解压新载荷并校验（主程序/引擎/托盘/UI 宿主/语音/AI/CLI/TSF/`rime.dll`/`data`、唯一 x86 TSF、版本标记、总大小），再停止旧代（先 tray 监督进程，再旧 CLI `stop`，随后 AI/语音/ui-host/设置窗/引擎；按可执行文件路径匹配），调用旧版 `unregister-tsf` 后把旧目录改名为 `.imee-backup-<时间>`，并把 staging `Directory.Move` 到安装位置。
- 旧目录被加载锁住时只受控重启确实映射旧目录 DLL 的 Explorer；QQ/微信等第三方不杀，仍锁住则明确失败且旧目录未动。激活阶段（注册 TSF、自启、部署、启动服务）任一步失败：停止该目录新进程，将不完整目录移为 `.failed-*`，备份改回原目录，调用旧 CLI 重新注册旧 TSF 并启动旧托盘；个人数据在 `%LOCALAPPDATA%\Imee`，不随目录切换。成功后才清理备份（旧组件被第三方加载时可保留，重启后手动清理）。
- 正式构建 `scripts/build-release.ps1` 写入 `BUILD-INFO.txt`（`Imee 0.15.0` / `Channel: official main (Rune)` / `Commit` / `Built-UTC`）作为版本标记，安装器同时接受 `BUILD-INFO.txt` 或历史预览的 `RUNE-PREVIEW.txt`；`scripts/build-rune-preview.ps1` 只服务历史预览通道。TSF 部署到 `System32`/`SysWOW64` 时使用版本号 + SHA-256 内容摘要命名（`imee_tsf_<version>_<digest>.dll`，x86 加 `_x86`），先写同目录临时文件再原子改名；即使同版本重构建，也不会在 `os error 32` 下覆盖仍被 Explorer/QQ/SearchHost 映射的旧 DLL。
- 验证边界：打包成功不等于真实升级验收；就地升级、失败回滚和回退后的实际输入仍须在对应发布环境单独验证，本机测试记录不随公开仓库分发。

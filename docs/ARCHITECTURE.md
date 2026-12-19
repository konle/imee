# Imee 架构与跨平台路线

## 当前可运行结构（0.1.3，Windows）

```text
Windows 应用（TSF 宿主）
  └─ imee_tsf_0_1_3.dll：按键、提交文字、当前 GDI 候选窗/完整面板
          │ 本机命名管道（JSON 协议，向后兼容地增加字段）
          ▼
     imee-engine.exe：唯一的 librime 实例、会话表、方案/开关菜单、状态发布与持久化
          ▲                         ▲
          │                         │
   imee-tray.exe             imee.exe (eframe/egui)
   原生通知区 + 同一菜单      设置、诊断与实时预览
```

- `imee-core` 是共享 Rust 核心：配置、目录/YAML、协议、Rime FFI、选项存储及 Win32 原生动态菜单构建器。引擎协议不包含 GDI 或 TSF 类型。
- `imee-engine` 拥有唯一 librime 实例及所有 Rime session。用户操作引起开关变化后先原子写入 `state/options.json`，再向同方案其它活动 session 重放固定值。自动 `reset:` 不写盘。
- `imee-tray` 不持有 Rime 状态，仅查询菜单、发送动作，由引擎统一广播。托盘退出不影响正在输入的 TSF 会话和引擎。
- 设置 GUI 是 Rust `eframe/egui` + `glow`；候选窗是 TSF DLL 内 Win32/GDI。二者都不是 GPUI。

## 为什么升级以前要注销

TSF 是进程内 COM DLL：Explorer、QQ、终端等各自把同一路径的 DLL 映射进地址空间。正在映射的 DLL 文件不能被覆盖；Windows 也不会把已加载机器码自动换成新版本。Imee 0.1.2 把频繁变化的候选绘制、菜单逻辑和引擎客户端都放在这个 DLL 里，所以安装器只能写版本化文件名：新进程加载新 DLL，已加载旧 DLL 的进程仍运行旧代码，用户感知就是「要注销/重启才全生效」。

Weasel 等成熟前端把常驻职责放在独立服务器进程：宿主内只留很薄的 TSF 桥接，候选窗口由服务器进程绘制，升级主要替换并重启服务器。Imee 0.1.3 已先把**引擎、开关状态广播、托盘和设置**移出 TSF；托盘/引擎更新可热重启。**候选绘制仍在 TSF DLL 内**，因此从 0.1.2 升到 0.1.3 的旧宿主仍需正常退出一次以加载新绘制。

### 完全热更新的目标结构（尚未实现）

1. 稳定最小 TSF shim：仅注册 COM、路由按键、插入上屏文字、提供光标矩形；很少修改，版本间协议可协商。
2. 常驻 `imee-host.exe`：拥有候选项/菜单窗口和视觉设置；TSF shim 将每次快照发给它，host 把点击/右键命令回传。重绘、布局、主题、动态菜单和引擎都可独立升级。
3. 升级器停止旧 host/engine/tray，替换文件，启动新 host/engine；各应用里的稳定 shim 保持连接。装载能力按版本协商，升级失败自动回退旧 host。
4. shim 自身不可避免的大版本升级采用并行版本和向后兼容 IPC；新宿主进程直接使用新版，旧宿主可继续使用旧 shim 到自然退出，不要求系统注销。

这一步涉及跨进程无激活窗口、点击路由、焦点/多屏/DPI 和崩溃恢复，必须独立完成并通过真实 TSF 宿主回归，0.1.3 尚不声称已实现。

## 共享内核与 Android

可共享的是 Rust 引擎层的方案/菜单/状态/协议与 librime C ABI；Windows 的 TSF、GDI、命名管道不是 Android API。Android 目标结构：

- Kotlin `InputMethodService` 拥有键盘、候选栏、设置 Activity；不共享 Windows egui/GDI。
- Rust 核心增加 Kotlin/JNI（或 UniFFI）边界，在同一 Android 进程内持有 librime 会话；使用 Android 私有目录保存部署、词库与 `options.json`。
- 每个 ABI 随 APK 打包 `librime-evo` 及 Lua/组句依赖的 `.so`，不能加载 Windows `rime.dll`。首期只以 `arm64-v8a` 为正式目标，模拟器另加 `x86_64`。
- 当前工作环境没有 JDK、Android SDK、NDK 或 Gradle，也没有 Android 设备；因此本仓库现状**没有可安装 Android APK**。在看到工程可编译、真机输入法可注册并上屏前，不把架构图当作 Android 已交付。

## 离线语音转文字

约束是默认离线、不向云端发送按键或音频。计划把它做成独立于 Rime 的可选本地模块，而不是把大模型塞入 TSF 进程：

- Windows/Android 共用 Rust `imee-voice` 门面，推理使用随应用本地运行的 ONNX Runtime，例如 sherpa-onnx 的 Paraformer/Zipformer 中文离线模型（量化版通常比桌面 Whisper small 更小，更适合 CPU 和移动端；最终引擎与模型需实测选型）。
- 麦克风音频只写进程内环形缓冲，VAD 判定一段话结束后本地推理，确认文字以普通提交路径上屏；无 TTS 联网、无遥测。模型文件与许可证单独分发/校验哈希，离线安装，不由安装器联网下载。
- Android 录音需 `RECORD_AUDIO` 权限与前台服务约束；Windows 需麦克风权限。模型体积、内存、CPU 指令集和中文准确率必须分别验收。
- **0.1.3 尚未包含录音、ASR 引擎或任何语音模型下载**；在完成真实离线识别测试前不将占位按钮当作功能交付。

## Rime 运行时分发

开发机最初从已安装 Weasel 1.17.0 读取 `rime.dll` 和共享数据。现已把该运行时原样固定在仓库 `vendor/rime/win-x64`：98 个文件、17.85 MiB，`runtime.json` 记录版本、来源、文件大小和逐文件 SHA-256，`rime.dll` 哈希 `86b4c7357d4c6d293ce5589b234d8859ca2ac30923a03bedfa3926eeaf97fb0b`。默认 `build.cmd` 只使用 vendored 目录，源码构建发布包不再要求本机另装 Weasel；显式 `-RimeRuntimeDir` 仅作为实验覆盖。最终用户安装包也自带该运行库。它仍是上游预编译二进制，并非从本仓库重编 librime，更没有 Android 二进制；面向未来的正式跨平台发行应固定 `librime` 或与万象官方对齐的 `librime-evo` 源码 commit，在构建流水线各平台编译/校验并附许可证。Android 与 Windows 的二进制不同、共享同一核心语义。

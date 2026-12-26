# Imee · 基于 librime 的个人自用输入法

> [!WARNING]
> **这是一个个人自用项目，不建议其他人安装或日常使用。**
>
> 代码放在 GitHub 上只是为了个人备份、版本管理和学习参考，不代表它是面向公众的成熟输入法产品。项目只针对作者自己的环境、词库和使用习惯开发和验收，没有经过其他场景的稳定性、兼容性或安全审计，功能与配置也可能随时变化或停止维护。
>
> 输入法会接触键盘输入，并以 DLL 形式加载到其他应用中，个人项目可能存在缺陷或数据损失风险。其他人如果仍想尝试，请务必先备份系统和数据，自行评估并承担风险，不要把它作为唯一输入法，也不要用于处理敏感信息。

给自己用的 Windows 输入法，基于 **librime** 开发，通过原生 **TSF** 接入系统；候选窗、状态菜单、托盘和语音胶囊由 Imee 自己绘制，不改词库源目录，也不依赖或修改小狼毫的界面。

**Imee 是独立项目，不是万象输入法，也不是万象词库的官方客户端。** 万象（Wanxiang）是另一位开源作者维护的第三方词库，Imee 只是读取并使用该词库；项目不以万象的名义宣传，也不代表获得其官方认可或背书。万象、Rime、Weasel 等名称归各自作者所有。

当前主线版本是 **0.15.0**：设置中心和 AI 写作助手使用 Rune，候选窗/菜单是原生 Win32/GDI，Rime 引擎和界面进程相互独立。这份文档只记录日常使用与维护所需的信息。

## 安装与升级

1. 运行 `dist\Imee-Setup-0.15.0-win-x64.exe`，按 UAC 提示允许管理员权限。
2. 安装向导里选择程序安装目录和万象词库目录。已有有效配置或 `%APPDATA%\Rime` 会优先沿用；全新安装可以先用推荐的空目录，装完再到「万象词库」页下载。
3. 安装完成后按 `Win + Space`，选择 **Imee 输入法**。默认不会强行替换系统默认输入法。

安装器会先校验新版本，再事务式切换：

- 新版先解压到安装目录旁的隔离 staging 目录并校验。
- 旧版正在运行时会先停止 Imee 自己的进程；旧目录改名备份后再切换新版本。
- 注册或启动失败会自动回滚旧版本。升级前建议先关闭 Imee 设置窗口和 AI 面板。
- `%LOCALAPPDATA%\Imee` 中的个人设置、词库工作区、学习数据和模型不随程序升级删除。

直接运行新版安装程序即可原位升级，不需要先卸载。默认保留用户数据；卸载脚本为安装目录里的 `uninstall.cmd` / `uninstall.ps1`，只有显式加 `-RemoveUserData` 才会清理用户数据。万象源目录始终只读。

## 日常操作

| 操作 | 作用 |
| --- | --- |
| `Win + Space` | Windows 的系统输入法切换，选择 Imee |
| ``Ctrl + ` `` | 打开/收起实时状态面板，可在输入前呼出 |
| 右键候选窗或托盘图标 | 打开同一套动态菜单，也可进入设置、重启引擎 |
| 面板中 `↑` `↓` `Enter` | 选择并切换开关；多状态项可用 `←` `→` 或鼠标直接点选 |
| 点击候选项、数字选词、空格/回车、退格、`Esc` | 沿用当前 Rime 方案的原始行为 |
| `Ctrl+Alt+Space` / `Ctrl+Alt+I` | AI 写作助手 / 翻译，可在设置中重录 |
| 默认 `Ctrl+Alt+V` | 全局语音输入，可在设置中修改 |

状态面板的内容来自万象 YAML 的 `schema.switches` 和 `key_binder.bindings`。在面板或快捷键切换后，Imee 会把实际生效的开关保存在自己的状态目录，下次会话继续生效。

## 配置与数据位置

默认用户目录是 `%LOCALAPPDATA%\Imee`；设置 `IMEE_HOME` 可用于便携运行或隔离调试，此时设置、引擎、管道、日志和模型都使用该独立目录。

- `settings.json`：外观、方案、语音、AI 等设置，建议通过图形设置页修改。
- `rime\`：Imee 自己的 Rime 工作区、编译产物与用户词库；不会写入源目录。
- `state\options.json`：已固化的方案开关。
- `logs\`：引擎、UI 宿主等日志。
- `models\`、`secrets\`：按需下载的本地模型和经 DPAPI 加密保存的凭据。

可以在设置 →「万象词库」里选择目录，也可直接编辑 `%LOCALAPPDATA%\Imee\settings.json`：

```json
{
  "wanxiang_path": "D:\\Rime\\wanxiang",
  "enabled_schemas": ["wanxiang_pro", "wanxiang_english"],
  "menu_hotkey": "Control+grave",
  "candidate_scale": 1.0
}
```

- `wanxiang_path` 指向真正包含 `wanxiang_pro.schema.yaml`、`default.yaml`、`dicts\`、`lua\` 的那一层目录；默认自动探测 `%APPDATA%\Rime`，也可指定任意本地目录。
- `engine_path` / `shared_data_dir` 可不填，默认使用随包运行时；也可手动指定 `rime.dll` 和数据目录。
- 外观、主题、背景、布局等在设置中心编辑并保存到 `theme` 等字段，不建议手工改。自定义主题的高级编辑器另有 13 个可选角色颜色（预编辑高亮、选中文字/序号/注释、边框、标记、翻页等），留空即继承基础配色；详见 [候选窗主题说明](docs/CANDIDATE-THEMES.md)。

首次部署会只读镜像源目录中的必要文件：小配置复制，同卷的词典/语法模型等大文件尽量用硬链接复用；编译产物和用户学习数据只写 Imee 自己的工作区。再次部署为增量同步。源目录里的 `build/`、`*.userdb/`、`UpdateCache/`、`sync/` 等生成状态不会镜像。

## 命令行

安装目录或 `target\release` 下的 `imee-cli.exe` 可用来部署和排查：

```powershell
imee-cli path                                   # 查看 home、设置、工作区和日志路径
imee-cli inspect --wanxiang "D:\Rime\wanxiang"  # 只读检查词库，不写文件
imee-cli deploy --wanxiang "D:\Rime\wanxiang"   # 镜像、编译、试打并启动引擎
imee-cli deploy --wanxiang "D:\Rime\wanxiang" --schemas wanxiang_pro,wanxiang_english
imee-cli doctor                                 # 检查运行时、词库、引擎与部署状态
imee-cli status                                 # 简明状态
imee-cli probe --text "nihao"                   # 用真实引擎试打
imee-cli probe --text "app" --schema wanxiang_english
imee-cli menu                                   # 查看实时菜单
imee-cli saved-options                          # 查看已保存的开关
imee-cli reset-options [--schema wanxiang_pro]   # 清除固定开关，恢复 YAML 默认
imee-cli start
imee-cli stop                                   # 优雅停止，写回用户词库
```

`imee-engine.exe` 由托盘、TSF 或设置程序自动拉起，不需要手工常驻。需要排查安装注册时才会用到管理员命令 `imee-cli register-tsf --dll .\imee_tsf.dll` 和 `imee-cli unregister-tsf`；正常安装、升级交给安装器即可。

便携调试时可以让构建产物和正式安装完全隔离：

```powershell
$env:IMEE_HOME = "$env:TEMP\imee-portable"
.\target\release\imee-cli.exe deploy --wanxiang "D:\Rime\wanxiang"
.\target\release\imee.exe
.\target\release\imee-cli.exe probe --text "nihao"
```

## 从源码构建

环境：Windows 10/11 x64、Rust stable（edition 2024）、Visual Studio Build Tools（MSVC 链接器）与 Windows SDK，以及 Windows 自带的 .NET Framework 4.x x64 `csc.exe`（编译安装器）。

- 设置中心和 AI 面板使用 **Rune**（`anomalyco/rune`，不是 crates.io 同名项目），版本锁在根目录 `Cargo.toml` / `Cargo.lock` 的 git rev；首次构建需要联网拉取或已有缓存。
- 仓库不提交 librime 二进制。`runtime\rime-runtime.json` 固定官方预编译包的版本、地址和 SHA-256；`scripts\prepare-rime.ps1` 会把运行时下载、校验并解包到 `target\rime-runtime\`。共享 Rime/OpenCC 数据固定在 `runtime\rime-data\`。构建时不依赖本机安装小狼毫。

在仓库根目录运行：

```powershell
build.cmd
# 等价于：
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1
```

`-SkipTests` 可跳过打包前测试。脚本会编译 x64 主程序与 x86 TSF，准备 librime 运行时，组装 `dist\Imee\`，并生成：

- `dist\Imee-Setup-0.15.0-win-x64.exe`：内嵌载荷的图形安装器。
- `dist\Imee-0.15.0-win-x64.zip`：便携压缩包。
- 对应的 `.sha256` 校验文件和已解包的 `dist\Imee\`。

只编译或跑测试时直接使用 Cargo：

```powershell
cargo build --workspace --release
cargo test --offline -p imee-core -p imee-ui-host -p imee-gui -p imee-ai-host
cargo test --workspace --offline
```

首次没有完整依赖缓存时去掉 `--offline`。只准备运行时而不打包：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\prepare-rime.ps1
```

主要产物位于 `target\release\`：`imee.exe`（Rune 设置）、`imee-ai-host.exe`（AI 面板）、`imee-ui-host.exe`（原生候选窗/菜单宿主）、`imee-tray.exe`、`imee-voice-worker.exe`、`imee-cli.exe`、`imee-engine.exe`、`imee_tsf.dll`；x86 TSF 由 `cargo build -p imee-tsf --target i686-pc-windows-msvc --release` 生成。构建脚本和产物未签名，首次运行可能触发 SmartScreen。

## 代码结构

```text
crates/imee-core/          配置/主题模型、万象 YAML 与菜单、只读镜像、Rime FFI、IPC、注册与更新
crates/imee-engine/        常驻 librime 引擎，每个连接独立会话
crates/imee-tsf/           薄 TSF 文本服务：按键、光标、原生候选接口与文字提交端口
crates/imee-ui-host/       独立 GDI 候选窗/状态菜单宿主，含按会话渲染的 broker
crates/imee-gui/           Rune 设置中心（imee.exe）
crates/imee-ai-host/       Rune AI 写作助手面板（imee-ai-host.exe）
crates/imee-tray/          托盘、动态菜单与 AI 宿主监督
crates/imee-voice-worker/  本地离线语音服务与悬浮胶囊
crates/imee-cli/           命令行、部署、诊断与 TSF 注册
packaging/                 安装器源码、清单与安装/卸载脚本
scripts/                   发布构建与 Rime 运行时准备
macos/                     macOS InputMethodKit 前端源码（独立实现，尚未作为日常使用路径）
tools/                     开发验证用 TSF 探针与测试宿主
docs/                      设计、主题、测试等补充资料
```

运行时分工：应用进程只加载轻量的 TSF 桥；按键交给独立引擎，候选和菜单由可替换的 UI 宿主绘制。设置保存在同一用户目录，外观修改可即时生效。AI 输入默认走 OpenAI 兼容接口，可接本机 LM Studio 或远程 API；API Key 不写入日志或 `settings.json`。语音模型和 AI 模型不随安装包分发，需按需下载或自行配置。

## 已知边界

- 主要是 Windows x64 日常使用，另带 x86 TSF 桥；不提供 ARM64 或 Linux 前端。macOS 侧仍在完善，未作为当前稳定使用路径。
- 候选显示在独立自绘窗口中，不在应用内显示带下划线的预编辑；个别要求内联组合的游戏、远程桌面体验可能不同。
- 安装、卸载和 TSF 注册需要管理员权限；升级时若旧组件被其他进程占用，安装器会报错并回滚，不会强杀第三方应用。
- 菜单总开关 `Control+grave` 固定在交互约定中；各方案自己的快捷键与开关以万象有效 YAML 为准。
- AI 写作、远程 API、语音识别分别依赖所配置的模型、服务、麦克风与网络环境；外部服务失败不会自动切换供应商。
- 本项目为自用，与 Rime、Weasel、万象官方无隶属关系；未签名，不保证对外分发质量。

## License

Imee 源码采用 MIT，见 [LICENSE](LICENSE)。随包的 librime/Weasel 运行时、预编译库与预设数据遵循其上游许可，见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)；万象词库不随包分发。

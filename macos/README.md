# macOS 接入（Stage 3 MVP）

当前目录包含 macOS InputMethodKit 输入法前端的最小实现：

- `InputMethod/main.swift`：启动 `IMKServer`；
- `InputMethod/ImeeInputController.swift`：按键转发到 Imee 引擎、预编辑、候选上屏、`Ctrl + \`` 状态面板；
- `InputMethod/EngineClient.swift`：通过 Unix domain socket 与 `imee-engine` 通讯，自动拉起引擎；
- `InputMethod/Panels.swift`：原生 AppKit 候选窗与状态面板；
- `scripts/build-macos.sh`：在 Mac 上构建 `dist/macos/Imee.app`。

## 在 macOS 上构建

```bash
bash scripts/prepare-rime.sh
bash scripts/build-macos.sh --release
```

构建产物位于 `dist/macos/Imee.app`，其中：

- `Contents/MacOS/imee-inputmethod`：InputMethodKit 输入法进程；
- `Contents/Helpers/imee-engine`、`imee-cli`：与 Windows 共用的 Rust 引擎；
- `Contents/Frameworks/librime*.dylib` 与 `rime-plugins/`：官方 universal librime；
- `Contents/Resources/rime-data/`：Rime 共享预设与 OpenCC 数据。

## 开发安装

```bash
mkdir -p ~/Library/"Input Methods"
cp -R dist/macos/Imee.app ~/Library/"Input Methods"/
open "$HOME/Library/Input Methods/Imee.app"
```

然后在「系统设置 → 键盘 → 输入法」中添加 Imee，或在输入法菜单中启用。首次使用前在 Imee 设置页中指定万象词库目录并完成部署。

## 验证边界

本阶段在 Windows 开发机上完成源码与交叉 `cargo check`（`imee-core` / `imee-engine` / `imee-cli` 的 `x86_64-apple-darwin` 目标），Swift/AppKit/InputMethodKit 代码需在真实 macOS + Xcode Command Line Tools 上编译和人工验收。

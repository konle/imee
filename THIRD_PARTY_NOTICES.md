# 第三方组件与许可说明

Imee 自己的源代码采用 MIT License（见 [LICENSE](LICENSE)）。

发布的 Windows 包还包含以下未经修改的第三方运行时/数据：

## Rime 输入法引擎（librime）

- 文件：`rime.dll`（Windows）或 `librime*.dylib` 与 `rime-plugins/*.dylib`（macOS）。构建期间由 `scripts/prepare-rime.ps1` / `scripts/prepare-rime.sh` 从官方 `rime/librime` GitHub Release 1.19.0 下载，并按 `runtime/rime-runtime.json` 校验字节数与 SHA-256；仓库本身不保存这些二进制文件。
- 项目：<https://github.com/rime/librime>
- 许可：BSD 3-Clause；该官方构建包含 Rime 生态插件 `hchunhui/librime-lua`、`lotem/librime-octagram`、`rime/librime-predict`（版本记录于 `runtime/rime-runtime.json`），OpenCC 等第三方组件各自许可与版权归原作者所有。
- 随包 `WEASEL-LICENSE.txt` 与 `THIRD_PARTY_NOTICES.md` 作为上游说明与许可提示；请以各上游项目的许可文本为准。

## Rime 共享预设数据

- 目录：`runtime/rime-data/`（打包后为 `data/`，例如 `default.yaml`、`key_bindings.yaml`、`punct_translator` 所需预设、OpenCC 配置与内置预览配置）。
- 来源：自本机安装的 Weasel 0.17.4 的只读 `data/` 目录整理而来，原样随包提供；运行时下载的官方 librime 包本身不含这些预设文件。
- 项目：<https://github.com/rime/weasel>、<https://github.com/rime/rime-prelude> 等。
- 许可：以各预设文件所属上游项目为准；Weasel 整体采用 GPL-3.0。

## 万象拼音（Wanxiang）

- 项目：<https://github.com/amzxyz/rime-wanxiang>（词库与语法模型数据：<https://github.com/amzxyz/rime-wanxiang-data>）。
- Imee 是独立的个人自用输入法，与万象作者无隶属、合作或官方背书关系。“万象”仅用于说明所使用或兼容的第三方词库来源，不是 Imee 的产品名称、商标主张或宣传名义。
- **本包不包含万象词库文件、Lua 脚本或 `.gram` 语法模型。** 它们始终由用户手动指定路径并保留在用户自己的万象目录中；Imee 只在自己的数据目录生成只读工作镜像。

## 本地离线语音（sherpa-onnx）

- `imee-voice-worker.exe` 使用官方 Rust 封装 crate `sherpa-onnx` 2.0.4（Apache-2.0，<https://crates.io/crates/sherpa-onnx>，<https://github.com/k2-fsa/sherpa-onnx>），其底层静态链接上游 sherpa-onnx 原生推理库及 ONNX Runtime 等组件。各原生依赖的许可文本以其上游发行物为准；Rust 麦克风采集使用 cpal（Apache-2.0 / MIT）。
- **Imee 安装包不包含 SenseVoice 模型权重。** 用户在语音设置页主动点击后，Imee 才从官方 `k2-fsa/sherpa-onnx` GitHub Releases 的 `asr-models` 标签下载 `sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2`，核对固定字节数与 SHA-256，再解包到用户自己的 Imee 模型目录。模型来自 FunAudioLLM/SenseVoice，许可说明见官方压缩包内的 `LICENSE`、<https://github.com/modelscope/FunASR?tab=readme-ov-file#license> 与 <https://github.com/FunAudioLLM/SenseVoice>；使用或再分发模型前请自行确认适用条款。
- 语音推理只在独立 worker 中本地执行，不将音频发往 Ollama、云服务或遥测；Ollama 不属于语音识别依赖。
- **推荐流式模型不随安装包分发。** 用户点击下载后，Imee 从万象官方 CNB Release 获取 `sherpa-onnx-x-asr-480ms-streaming-zipformer-transducer-zh-en-punct-int8-2026-06-05.tar.bz2`（133,895,136 字节，SHA-256 `fa5f63d618e5a01526e275a358bb7772e403f84808a4769fba52cffd8160bf74`），归档内 README 说明文件来自 <https://github.com/Gilgamesh-J/X-ASR>；该上游仓库采用 Apache License 2.0。归档本身未附独立 LICENSE 文件，再分发前请向上游及万象发行方确认适用条款。

## AI 写作助手（可选、按需联网）

- `imee-ai-host.exe` 使用 Rust `ureq`（MIT/Apache-2.0）与 rustls 系 TLS 依赖；不内嵌任何大语言模型。默认连接用户本机运行的 LM Studio OpenAI 兼容接口，也可由用户明确配置 DeepSeek 等官方远程 API。远程请求只在用户选择远程供应商、保存凭据并主动执行 AI 动作后发送，不参与语音识别或普通打字。

## 开发与测试期间的第三方参考

Weasel 源码仅用于核对 Windows TSF 注册方式、按键转换与 Rime 修饰键布局；没有复制其 C++ 源文件到 Imee。Rime 的稳定 C API 头文件信息用于 Rust FFI 声明。万象官方文档用于确认 Pro 方案的 YAML 结构、Lua 依赖与部署方式。

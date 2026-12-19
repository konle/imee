# 第三方组件与许可说明

Imee 自己的源代码采用 MIT License（见 [LICENSE](LICENSE)）。

发布的 Windows 包还包含以下未经修改的第三方运行时/数据：

## Rime 输入法引擎（librime）

- 文件：`rime.dll`（由本机已安装的 Weasel 发行版原样复制；开发验证时版本为 librime 1.17.0）。
- 项目：<https://github.com/rime/librime>
- 许可：BSD 3-Clause；同时该构建包含 Rime 生态的插件（如 librime-lua、librime-octagram、OpenCC 数据等），其各自许可与版权归原作者所有。
- 随包 `WEASEL-LICENSE.txt` 是运行时的上游发行说明与许可文本；请以其为准。

## Rime 共享预设数据

- 目录：`data/`（例如 `default.yaml`、`key_bindings.yaml`、`punct_translator` 所需预设、OpenCC 配置、内置预览配置）。
- 来源：本机安装的 Weasel 0.17.4 的只读 `data/` 目录，原样随包提供。
- 项目：<https://github.com/rime/weasel>、<https://github.com/rime/rime-prelude> 等。
- 许可：以各预设文件所属上游项目为准；Weasel 整体采用 GPL-3.0。

## 万象拼音（Wanxiang）

- 项目：<https://github.com/amzxyz/rime-wanxiang>（词库与语法模型数据：<https://github.com/amzxyz/rime-wanxiang-data>）。
- **本包不包含万象词库文件、Lua 脚本或 `.gram` 语法模型。** 它们始终由用户手动指定路径并保留在用户自己的万象目录中；Imee 只在自己的数据目录生成只读工作镜像。

## 开发与测试期间的第三方参考

Weasel 源码仅用于核对 Windows TSF 注册方式、按键转换与 Rime 修饰键布局；没有复制其 C++ 源文件到 Imee。Rime 的稳定 C API 头文件信息用于 Rust FFI 声明。万象官方文档用于确认 Pro 方案的 YAML 结构、Lua 依赖与部署方式。

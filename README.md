# Rolithax Schema SDK

Rolithax Schema 把 Minecraft 服务端日志转成 Android 与 Windows 的原生控制面板。插件由 JSON 元数据、XML 布局及 YAML 规则或 Lua 逻辑组成，不需要在服务器安装额外的 Rolithax 插件。

工具版本 **0.1.0**。清单里的 `sdkVersion` 是**插件格式**（1、2 或 3），与工具版本、原生 `runtimeVersion` 无关。校验与回放直接使用 [RolithaxLauncher 的 C++ 引擎](https://github.com/WLudy1012/RolithaxLauncher/tree/main/native/schema)。

**规范与结构：**

- [插件格式规范](spec/format.md)（版本矩阵、字段、控件、规则、Lua、动作与限额）
- [插件源规范](spec/repository.md)（README 围栏 V1/V2、文件/包、`source-index`、`fetch`）
- [plugin.schema.json](spec/plugin.schema.json) 与 [repository.schema.json](spec/repository.schema.json)：编辑器/结构提示，**不是完整校验器**；完整校验以 `check`/`validate` 与原生引擎为准。

## 开始

SDK CI 提供 Windows x64、Linux x64/ARM64 和 macOS x64/ARM64 的工具包。解压后运行 `bin/rolithax-schema-sdk`，Windows 运行 `bin\rolithax-schema-sdk.exe`。分发包内含 Rust CLI 与 C++ 解析器。从源码构建原生 CLI 需要 CMake 3.22+ 和支持 C++17 的编译器。

```sh
cargo build --locked --release
export PATH="$PWD/target/release:$PATH"
cmake -S ../RolithaxLauncher/native/schema -B build/schema -DCMAKE_BUILD_TYPE=Release
cmake --build build/schema --config Release --parallel
export ROLITHAX_SCHEMA_CLI="$PWD/build/schema/rolithax-schema"
rolithax-schema-sdk init ../my-panel example.my-panel
rolithax-schema-sdk check ../my-panel
rolithax-schema-sdk test ../my-panel
rolithax-schema-sdk pack ../my-panel ../my-panel.zip
```

Windows 使用 `$env:ROLITHAX_SCHEMA_CLI = "C:\path\to\rolithax-schema.exe"`（Visual Studio 多配置构建通常在 `build/schema/Release/`），或为每次调用在子命令前传入 `--native <路径>`。将本仓库 `bin` 加入 PATH 后可运行 `rolithax-schema-sdk`。

`init` 默认生成 **SDK 3** 项目；面向旧版 Launcher 用 `--sdk-version 2`。Lua 模板加 `--engine lua`。SDK 1 仅保留读取兼容，不提供脚手架。`doctor` 列出工具/运行时版本、SDK 范围、批量回放上限与 YAML 能力；0.1.0 要求目标引擎 `maxSdk >= 3`。

```sh
rolithax-schema-sdk init ../my-lua-panel example.lua-panel --engine lua
rolithax-schema-sdk doctor
```

## 命令

| 命令 | 用途 |
| --- | --- |
| `init DIR [ID] [--engine yaml\|lua] [--sdk-version 2\|3]` | 生成可回放的 SDK 2/3 项目（默认 SDK 3 / YAML） |
| `check TARGET [--format text\|json]` | 规范校验入口：目录或 ZIP，调用原生引擎并检查本地媒体；输出摘要或 inspect 元数据 |
| `validate TARGET` | `check --format json` 的兼容别名；输出与 JSON 模式的 `check` 相同 |
| `doctor` | 显示 SDK/运行时版本、平台、`minSdk`/`maxSdk`、`maxLogBatch` 与 `features` |
| `replay DIR LOG [EXPECTED] [--events FILE]` | 回放日志及有序宿主事件，可断言最终字段值 |
| `test DIR` | 运行 `fixtures` 下的日志样本、`actions.json` 与一级子目录用例 |
| `test-actions TARGET [CASES.json]` | 断言授权、参数约束、确切命令与宿主意图；默认 `fixtures/actions.json` |
| `bench DIR LOG [--runs N]` | 只读一次日志，再从内存重复回放，输出中位耗时与每秒行数（`N` 默认 5，1–30） |
| `pack DIR OUTPUT.zip` | 原生校验后生成确定性 ZIP，输出 `id/version/file/size/sha256`。可替换上次生成的 ZIP，禁止覆盖输入包、项目源码、素材和测试样本 |
| `source-index ROOT [--check]` | 校验并更新 README 中**所有** V1/V2 围栏的图标、文件摘要和大小 |
| `fetch REPOSITORY_URL ID OUTPUT.zip [--asset-cache DIR]` | 从 GitHub/GitLab/HTTPS README 校验并下载完整插件与外链媒体 |

- `replay` 的 EXPECTED 是字段名到字符串值的 JSON 对象，只检查写出的字段；日志 ≤16 MiB / 100000 行，events ≤256 条且 ≤256 KiB。事件数组的元素为 `{ "eventType": "preflight" | "action", "result": { ... } }`，按顺序在日志后交给 Lua 回调；`replay` 不连接实例或执行动作。上限与错误详见[格式规范](spec/format.md)。
- `test DIR` 扫描：`fixtures/logs.txt`、`fixtures/*.log`，以及一级子目录 `fixtures/<case>/logs.txt`。每个日志的预期文件按 `<stem>-expected.json` → `<stem 去掉 -en>-expected.json` → `expected.json` 查找；`events.json` 位于同一目录。`test` 同时运行 `fixtures/actions.json`（若存在），每项 `{actionId, expected, grant?, arguments?}`：`expected` 是确切命令文本、文件/宿主意图对象，或拒绝时的 `null`；`grant` 默认 `true`，`arguments` 默认 `{}`。最多 256 条动作断言。
- `check`/`pack` 输出摘要与 ZIP 字节只在同一 Rust CLI 入口下保证确定性。`fetch` 默认把外链资产保存在 `<OUTPUT>.assets/`（可用 `--asset-cache DIR` 覆盖），文件名为资产 `sha256`。
- `source-index`、`fetch` 的完整规则（V1/V2 共存、路径与预算、缓存语义）见[插件源规范](spec/repository.md)。任何校验、回放、摘要或路径错误都会非零退出；不会自动回退到其他解析器。

## 插件结构

```text
plugin.json
ui.xml
rules.yaml       YAML 引擎
business.lua     Lua 引擎
fixtures/        日志、预期值、事件与动作样本，不打入插件 ZIP
assets/          SDK 3 声明的包内媒体（外链媒体不进入 ZIP）
```

SDK 1/2/3 的差别、控件/属性/捕获/参数校验的版本门槛、全部限额，见[插件格式规范](spec/format.md)。SDK 3 的元数据、媒体、`actions` 与 `preflight` 也在其中；`init` 的 SDK 3 模板可作可回放示例。

- [模板仓库](https://github.com/WLudy1012/rolithax-console-plugin-template)：包含 SDK 2 与 SDK 3 的 YAML/Lua 示例。
- [官方插件源](https://github.com/WLudy1012/rolithax-schema-plugins)：服务端、代理、权限、地图和监控面板。
- [Agent skill](skills/rolithax-schema-plugin/SKILL.md)：供编码代理开发与审查使用；分发包中的 `references/` 由 `spec/` 自动复制。

## Python 兼容 API

Rust CLI 是发行包入口，也是命令语义的唯一实现。源码中的 `rolithax_schema_sdk.py` 保留原有导入接口：`validate`、`check`、`replay`、`pack`、`source_index`、`fetch`、`initialize`、`doctor` 与命令行一样委托 Rust CLI；`native()` 保留原生协议调用。`read_repository`、`safe_relative`、`https_url`、`zip_bytes` 等低层 helper 仅为旧导入保留，不是规范校验器。两者不一致时以 Rust CLI 与原生引擎为准。

## 开发与 CI

```sh
cargo test --locked
python -m pip install -r requirements-dev.txt
python -m unittest discover -s tests -v
```

CI 从工作流固定的 Launcher 提交构建原生引擎并运行其 CTest，然后构建 Rust CLI、运行 Python 兼容层测试与 Rust 测试、打包 SDK 并用分发包自检。本地运行原生集成测试前设置 `ROLITHAX_SCHEMA_CLI`（否则相关用例跳过）。仓库变量 `ROLITHAX_RUNTIME_REPOSITORY` 与 `ROLITHAX_RUNTIME_REF` 可覆盖来源；runtime pin 需要包含文档声明的 features 与修复。SDK、模板、官方插件源与客户端升级时一起回放样本。

日志和事件结果只更新显示字段；需要与服务器交互时，Launcher 在选定实例上核对授权，并请用户确认具体操作。宿主任务使用 Daemon 管理员配置的任务 ID。

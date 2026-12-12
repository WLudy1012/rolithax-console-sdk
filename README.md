# Rolithax Schema SDK

Rolithax Schema 把 Minecraft 服务端日志转成 Android 与 Windows 的原生控制面板。插件由 JSON 元数据、XML 布局及 YAML 规则或 Lua 逻辑组成，不需要在服务器安装额外的 Rolithax 插件。

开发工具版本为 **0.1.0**。清单里的 `sdkVersion` 表示插件格式，可取 1、2 或 3。校验与回放直接使用 [RolithaxLauncher 的 C++ 引擎](https://github.com/WLudy1012/RolithaxLauncher/tree/dev/native/schema)。保留 SDK 1、2 插件格式，新增图片、视频、原生组合控件、版本预检和需要授权的文件及宿主机动作。

## 开始

SDK CI 提供 Windows x64、Linux x64/ARM64 和 macOS x64/ARM64 的工具包。解压后运行 `bin/rolithax-schema-sdk`，Windows 运行 `bin\rolithax-schema-sdk.exe`。分发包内含 Rust CLI 与 C++ 解析器。从源码构建原生 CLI 时需要 CMake 3.22+ 和支持 C++17 的编译器。

```sh
cargo build --locked --release
export PATH="$PWD/target/release:$PATH"
cmake -S ../RolithaxLauncher/native/schema -B build/schema -DCMAKE_BUILD_TYPE=Release
cmake --build build/schema --config Release --parallel
export ROLITHAX_SCHEMA_CLI="$PWD/build/schema/rolithax-schema"
rolithax-schema-sdk init ../my-panel example.my-panel
rolithax-schema-sdk check ../my-panel
rolithax-schema-sdk replay ../my-panel ../my-panel/fixtures/logs.txt ../my-panel/fixtures/expected.json
rolithax-schema-sdk pack ../my-panel ../my-panel.zip
```

Windows 使用 `$env:ROLITHAX_SCHEMA_CLI = "C:\path\to\rolithax-schema.exe"`，Visual Studio 多配置构建的程序通常在 `build/schema/Release/`。也可以为每次调用传入 `--native <路径>`，放在子命令之前。将本仓库 `bin` 加入 PATH 后可运行 `rolithax-schema-sdk`。

生成 Lua 模板：

```sh
rolithax-schema-sdk init ../my-lua-panel example.lua-panel --engine lua
```

`init` 默认创建 SDK 3 项目。面向旧版 Launcher 使用 `--sdk-version 2`。安装工具后先运行 `rolithax-schema-sdk doctor` 查看引擎提供的格式版本、批量回放上限和 YAML 能力。

## 命令

| 命令 | 用途 |
| --- | --- |
| `init DIR [ID] [--engine yaml\|lua] [--sdk-version 2\|3]` | 在新目录或空目录生成可回放模板 |
| `check DIR_OR_ZIP [--format text\|json]` | 离线校验项目或构建包，检查本地媒体及原生布局 |
| `doctor` | 显示工具版本、目标平台和原生 SDK 范围 |
| `validate DIR` | 用原生引擎检查 manifest、XML、YAML/Lua 和动作绑定 |
| `replay DIR LOG [EXPECTED] [--events FILE]` | 回放日志及模拟宿主事件，可断言最终字段值 |
| `test DIR` | 依次运行 fixtures 本身及一级子目录内的用例。每组包含 logs.txt、expected.json，可附带 events.json；也识别官方源的版本化 .log 和对应的预期值文件 |
| `test-actions TARGET [CASES.json]` | 用原生引擎断言授权、参数约束、确切命令与宿主意图。默认读取项目的 fixtures/actions.json |
| `bench DIR LOG [--runs 5]` | 重复回放同一份日志，输出中位耗时与每秒行数，包含项目加载到引擎、日志读取和最终快照 |
| `pack DIR OUTPUT.zip` | 原生校验后生成确定性 ZIP，输出 SHA-256 与字节数 |
| `source-index ROOT [--check]` | 更新或校验 README 中所有 V1/V2 目录的纯文件摘要和大小 |
| `fetch REPOSITORY_URL ID OUTPUT.zip [--asset-cache DIR]` | 读取 GitHub、GitLab 或 HTTPS README，校验并下载完整插件与外链媒体 |

`replay` 的 EXPECTED 是字段名到字符串值的 JSON 对象；仅检查写出的字段。样本上限 16 MiB / 100000 行。任何校验、回放、摘要或路径错误都会非零退出；不会自动回退到其他解析器。

事件样本是由 `{ "eventType": "preflight" | "action", "result": { ... } }` 组成的 JSON 数组，按顺序在日志样本之后交给 Lua 回调。`replay` 不连接实例或执行动作。

`test DIR` 会额外运行 `fixtures/actions.json`（若存在）。每项包含 `actionId` 和 `expected`，可选 `grant`（默认 true）与 `arguments`（默认空对象）。`expected` 为确切命令文本、文件或宿主动作对象，或表示拒绝的 `null`。校验只生成命令或意图，CLI 不会连接服务端或执行动作。

## 插件结构

```text
plugin.json
ui.xml
rules.yaml       YAML 引擎
business.lua     Lua 引擎
fixtures/        开发样本，不打入插件 ZIP
assets/          SDK 3 声明的包内媒体
```

YAML 的根目录包含 `plugin.json`、`ui.xml`、`rules.yaml`。Lua 使用 `business.lua`，也可以附带空的 `rules.yaml`。SDK 3 包一并收录清单声明的 `assets/` 媒体。外链提供 HTTPS、大小和 SHA-256，`fetch` 校验后保存在输出 ZIP 旁的 `.assets` 目录。旧包的 512 KiB 限额保持不变。Lua 使用预构建 ZIP 分发，包内保留可审阅的 Lua 源码。

- [格式规范](spec/format.md)：元数据、原生 XML、规则、Lua、参数校验与热替换。
- [插件源协议](spec/repository.md)：README 发现、纯文件下载、预构建包和完整性检查。
- [模板仓库](https://github.com/WLudy1012/rolithax-console-plugin-template)：可直接创建自己的仓库。
- [官方插件源](https://github.com/WLudy1012/rolithax-schema-plugins)：包含服务端、代理、权限、地图和监控面板。
- [Agent skill](skills/rolithax-schema-plugin/SKILL.md)：供社区开发与审查使用。

将分发包中的 `skills/rolithax-schema-plugin/` 放入 Codex 的用户技能目录，即可在新会话中使用插件开发技能。分发包自带相同版本的格式与插件源规范。

## 开发与 CI

```sh
cargo test --locked
python -m unittest discover -s tests -v
```

Rust CLI 是发行包入口。源码中的 Python 模块保留原有导入接口；命令行调用会转入 Rust。在运行原生集成测试前设置 `ROLITHAX_SCHEMA_CLI`。

CI 默认使用工作流中固定的 Launcher 提交构建原生引擎。仓库变量 `ROLITHAX_RUNTIME_REPOSITORY` 和 `ROLITHAX_RUNTIME_REF` 可覆盖来源。SDK、模板和客户端升级时一起回放样本。

日志和事件结果只更新显示字段。需要与服务器交互时，Launcher 在选定实例上核对授权，并请用户确认具体操作。宿主任务使用 Daemon 管理员配置的任务 ID。

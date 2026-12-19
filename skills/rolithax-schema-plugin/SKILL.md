---
name: rolithax-schema-plugin
description: 开发、移植与审查 Rolithax Schema 插件。适用于按 Minecraft、代理或模组日志构建 YAML 或 Lua 原生面板，定义可授权动作，回放样本，打包与维护 README 插件源。
---

# Rolithax Schema 插件开发

先运行 `rolithax-schema-sdk doctor`，确认原生引擎和目标 Launcher 支持的格式。CLI 的 0.1.0 与清单里的 `sdkVersion`（插件格式 1/2/3）含义不同。格式与插件源规范在技能的 `references/format.md`、`references/repository.md` 中，是唯一权威；直接从 SDK 仓库读取本技能时，在仓库根目录的 `spec/` 查阅同名文件。`init` 默认生成 SDK 3，面向旧版 Launcher 加 `--sdk-version 2`；SDK 1 仅保留读取兼容（YAML-only，manifest 只允许 4 个键，≤8 KiB）。

## 取样和实现

1. 从目标平台、版本及默认语言的官方源码或实机日志提取稳定的信号。记录观察到的命令、消息来源、测试样本和实机范围。玩家输入、聊天、相似插件的日志和断线后的历史都可能产生误判。
2. 运行 `rolithax-schema-sdk init DIR namespace.panel`（默认 SDK 3），先用 YAML 和 XML 串起一个可回放面板。需要跨事件关联或接收预检、动作结果时用 `--engine lua`。Lua 回调只更新声明字段，优先用普通字符串查找并控制工作量。控件、属性与捕获的版本门槛见 `references/format.md` 的能力矩阵。
3. 面板对等待、空值和过期数据使用明确的状态。按钮优先提供可从服务端控制台运行的只读查询。用户输入要用枚举或小范围参数约束，避免自由文本拼接。宿主机动作引用管理员预设的任务 ID，Windows、Linux 和 macOS 可以在服务器侧给同一个 ID 配不同程序。文件动作声明实例或 MCDR 根目录中的操作。
4. 在 `fixtures/logs.txt` 与 `fixtures/expected.json` 放一组脱敏日志和预期字段。为语言差异、重叠前缀、聊天伪装和缺少数据等情况增加 `fixtures/<case>/logs.txt` 与 `expected.json`。Lua 可用 `events.json` 注入有序的宿主事件；事件样本格式与限制见 SDK README 的 `replay` 说明。

## 校验和分发

运行 `rolithax-schema-sdk check DIR`（`validate` 是 `check --format json` 的兼容别名）和 `rolithax-schema-sdk test DIR`。需要性能基线时运行 `bench DIR LOG --runs 5`，比较同一引擎和样本的中位耗时。检查通过后，用 `pack DIR plugin.zip` 打包，再用 `check plugin.zip --format json` 校验生成文件。

在 `fixtures/actions.json` 声明动作边界。下例断言 `online` 动作在获准时生成 `list`，在取消授权后被拒绝。

```json
[
  {"actionId":"online","expected":"list"},
  {"actionId":"online","grant":false,"expected":null}
]
```

给有参数的命令补一个合法值和一个非法值，分别断言确切命令和 `null`。文件或宿主任务用完整意图对象作为 `expected`。使用 `test-actions DIR` 单独运行，也可随 `test DIR` 一起运行。这些检查只读取本地项目并调用原生解析器。

V2 插件源按 `references/repository.md` 补齐根与插件的元数据、图标、资产与来源规则；保存正确信号所依赖的平台、版本及语言。更新条目后运行 `source-index ROOT` 和 `source-index ROOT --check`：它会校验并更新 README 中**所有**现存 V1/V2 围栏（两版共存时旧围栏也必须保持最新），客户端与 `fetch` 才会在 V2 存在时优先只用 V2。最后在目标客户端看一次面板，检查授权、加载与回退的交互。

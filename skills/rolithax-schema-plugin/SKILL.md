---
name: rolithax-schema-plugin
description: 为 Rolithax Schema 开发、调试和审查 YAML 或 Lua 控制台插件，通过 Rust CLI 回放日志、验证媒体与动作、打包插件和维护 README 插件源。
---

# Rolithax Schema 插件开发

从要支持的服务端版本、语言和真实日志入手。把样本来源和预期显示字段写进项目。CLI 版本 0.1.0 和清单里的整数 `sdkVersion` 分别表示工具版本和插件格式。先运行 `rolithax-schema-sdk doctor` 查看目标引擎能力。插件格式与动作约束见 [格式规范](../../spec/format.md)。

## 从样本到面板

1. 用 `init DIR namespace.plugin` 创建 YAML 项目。需要关联多行事件、处理预检结果或维护派生状态时，用 `--engine lua`。旧宿主可选 `--sdk-version 2`。
2. 把一组输入放进 `fixtures/logs.txt`，在同目录的 `expected.json` 写出最终字段和值。为语言差异、重复日志、聊天干扰或预检失败建立独立的 `fixtures/<case>/`，每组都写这两个文件。用 `events.json` 注入按顺序到达的预检和已确认动作结果。运行 `rolithax-schema-sdk test DIR`。
3. 优先用稳定的日志前后缀匹配。使用 `exclude` 或 `capture: "boolean"` 前检查目标运行时的 features。Lua 使用切片和普通 find，每次回调有 4 MiB、100000 工作单位和 25 ms 预算。长日志处理变慢时，用 `bench DIR LOG --runs 5` 记录同一引擎和日志上的中位耗时。
4. UI 给等待和空数据留出状态。指标用 metric/progress，长列表放进独立 section。图片和视频引用清单资源 ID，并提供说明。回放能验证字段和动作声明，布局仍需在目标客户端查看。
5. 读写文件时声明实例或 MCDR 根目录内的具体动作。宿主任务引用管理员配置的 taskId，由 Launcher 根据当前实例授权并确认。Lua 日志回调只产生显示数据。

## 验收与分发

依次运行 `check DIR`、`test DIR`、`pack DIR plugin.zip` 和 `check plugin.zip --format json`。失败时先读报错中的文件、行号或用例目录。回放验证的版本、实机验证的版本分别记录。

维护插件源时阅读 [README 协议](../../spec/repository.md)。V2 目录需补全作者、主页、图标及插件许可证。YAML 可列文件，Lua 需提供预构建 ZIP 的 HTTPS 地址。变更后运行 `source-index ROOT` 然后 `source-index ROOT --check`，确认 SHA-256、大小与最终文件一致。

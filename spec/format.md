# Rolithax Schema 插件格式

本文件是插件作者与 SDK 的**唯一格式规范**。真实校验由 RolithaxLauncher 的 `native/schema` C++ 引擎完成；SDK 的 `check`/`validate`、`replay`、`pack` 与宿主使用同一引擎。原生 ABI 与 JSON 协议见 Launcher 的 [`native/schema/contract.md`](https://github.com/WLudy1012/RolithaxLauncher/blob/main/native/schema/contract.md)。

## 版本与术语

`sdkVersion` 是**插件格式版本**，取 `1`、`2` 或 `3`；它与 SDK 工具版本（`0.1.0`）和原生引擎 `runtimeVersion`（`0.1.0`）互不相关。下文“SDK n”均指 `sdkVersion: n`。

- **SDK 1**：旧版 YAML-only 格式，仅支持 `initial/rules/commands` 与基础控件；manifest 只允许 4 个键，上限 8 KiB。
- **SDK 2**：增加 `engine`（`yaml`|`lua`）、可选名称/说明、`row/metric/progress/badge/divider`、展示属性、`number`/`percent` 捕获、多参数命令与 Lua。manifest 上限 16 KiB。
- **SDK 3**：增加必填元数据、包内/外链媒体、`tabs/tab/expander/toggle/select/option/image/video`、`boolean` 输入与 `boolean` 捕获、规则 `exclude`、`actions`、`preflight` 及 Lua 结果回调。manifest 上限 16 KiB。

`init` 生成 SDK 2 或 SDK 3 项目（默认 SDK 3）；SDK 1 仅保留读取兼容，不提供脚手架。SDK 0.1.0 的 `doctor` 要求原生引擎 `maxSdk >= 3`；只支持旧格式的宿主不能运行该工具，但宿主仍可读取原有 SDK 1–3 插件。

所有长度均为 **UTF-8 字节数**。除特别说明外，文本不得含控制字符（C0/C1 控制码；允许换行的字段会注明）。JSON 对象不允许重复键或未知属性。

### 能力矩阵

| 能力 | SDK 1 | SDK 2 | SDK 3 |
| --- | --- | --- | --- |
| `engine` | 不允许声明（恒为 YAML） | `yaml` / `lua` | `yaml` / `lua` |
| manifest 上限 | 8 KiB | 16 KiB | 16 KiB |
| `name`/`description` | 不允许 | 可选，≤512 B | 必填、非空白、≤512 B |
| `authors`/`license`/`homepage`/`icon`/`assets` | 不允许 | 不允许 | 必填 |
| `actions` / `preflight` / 资产媒体 | 不允许 | 不允许 | 可选 `actions`/`preflight`；`assets` 必填 |
| 控件 `section/text/status/list/field/button` | ✓ | ✓ | ✓ |
| 控件 `row/metric/progress/badge/divider` | — | ✓ | ✓ |
| 属性 `description/tone/unit/placeholder` | — | ✓ | ✓ |
| 控件 `tabs/tab/expander/toggle/select/option/image/video` | — | — | ✓ |
| 捕获 `number` / `percent` | — | ✓ | ✓ |
| 捕获 `boolean`、规则 `exclude` | — | — | ✓（需引擎 feature） |
| 命令 `inputs` 与 `player/token/integer/number` 校验 | — | ✓ | ✓ |
| 命令 `boolean` 校验 | — | — | ✓ |
| Lua 引擎、`on_log` | — | ✓ | ✓ |
| Lua `on_preflight` / `on_action` | — | — | ✓ |
| 包体预算（定义 + 全部声明资产，含外链 `size`） | 512 KiB | 512 KiB | 128 MiB |

## plugin.json

通用约束（所有版本）：

- `id`：至少两段、以 `.` 分隔的小写命名空间；每段匹配 `[a-z][a-z0-9-]{0,63}`，总长 ≤96。`rolithax.paper` 是内置插件保留 ID，SDK 的 `check`/`pack`/`init` 会拒绝。
- `version`：恰好三段非负整数，每段匹配 `0|[1-9][0-9]{0,8}`（0–999999999，不允许前导零）。
- `server`：匹配 `[a-z][a-z0-9-]{0,63}`。
- `sdkVersion`：整数 `1`、`2` 或 `3`。
- 顶层键按版本严格区分；未知属性一律拒绝。

| 版本 | 必填 | 可选 | 备注 |
| --- | --- | --- | --- |
| SDK 1 | `id` `version` `sdkVersion` `server` | — | 不能出现 `engine/name/description/compatibility` 或更后面的元数据；manifest ≤8192 B；始终按 YAML 处理 |
| SDK 2 | `id` `version` `sdkVersion` `server` `engine` | `name` `description` `compatibility` | `name`/`description` 各 ≤512 B，可为空字符串；manifest ≤16384 B |
| SDK 3 | SDK 2 基础 + `name` `description` `authors` `license` `homepage` `icon` `assets` | `compatibility` `actions` `preflight` | 见下方元数据与 [`assets`](#sdk-3-资产动作与预检)；manifest ≤16384 B |

SDK 3 元数据：

- `name`、`description`、`license`：非空白，各 ≤512 B。
- `authors`：1–16 个字符串，每项非空白、≤128 B。
- `homepage`：`https://` 开头、无凭据、无 fragment、无空白，≤512 B。
- `icon`：必须等于 `assets` 中某个**图片**资产的 `id`（不能引用视频）；`id` 规则同控件 id（小写 symbol，≤64）。
- `compatibility`：供展示/记录的自由对象；不参与格式校验。

## ui.xml

根节点必须是唯一的非空 `<panel title="...">`，`title` 非空白且 ≤256 B，不允许其他属性。XML 不支持注释、处理指令、DTD 或自定义实体；只接受 `&amp; &lt; &gt; &quot; &apos;`。控件内不能出现文本节点。

公共规则：

- 最多 128 个控件，嵌套深度最多 8 层（根 `<panel>` 的第 1 层子节点深度为 1）。
- 每个控件有全局唯一的 `id`（`[a-z][a-z0-9-]{0,63}`）和必填 `label`；所有属性值非空白、≤256 B。
- 只允许下表中的属性；`field`、`action` 必须是小写 symbol。非输入控件的 `field` 引用的状态字段必须在 `initial` 或 `rules` 中声明；输入控件（`field`/`toggle`/`select`）的 `field` 是用户输入而非状态字段。`button.action` 必须引用已声明的命令或 `actions` 条目。
- SDK 2 起，所有控件都可选追加 `description`、`tone`、`unit`、`placeholder`。
- SDK 3 起，输入字段（`field`/`toggle`/`select` 的 `field`）必须唯一；`select` 的 option `value` 不能重复。

| 控件 | 版本 | 绑定 / 子节点 | 说明 |
| --- | --- | --- | --- |
| `section` | 1+ | 任意子控件 | 分区容器，可空 |
| `text` | 1+ | 可选 `field`，无子节点 | 静态说明或动态文本 |
| `status` | 1+ | 必填 `field`，无子节点 | 状态标签 |
| `list` | 1+ | 必填 `field`，无子节点 | 按换行拆分条目 |
| `field` | 1+ | 必填 `field`，无子节点 | 文本/参数输入 |
| `button` | 1+ | 必填 `action`，无子节点 | 触发命令或宿主动作 |
| `row` | 2+ | 任意子控件 | 同组布局容器 |
| `metric` | 2+ | 必填 `field`，无子节点 | 关键数值 |
| `progress` | 2+ | 必填 `field`，无子节点 | 0–100 百分比；宿主截断显示值 |
| `badge` | 2+ | 必填 `field`，无子节点 | 标签/徽标 |
| `divider` | 2+ | 无子节点 | 分隔线 |
| `tabs` | 3+ | 1–32 个 `tab` 子节点 | 标签页容器（可带通用展示属性） |
| `tab` | 3+ | 任意子控件 | 必须是 `tabs` 的直接子节点 |
| `expander` | 3+ | 任意子控件 | 折叠组 |
| `toggle` | 3+ | 必填 `field`，无子节点 | 命令输入，值为 `true`/`false` |
| `select` | 3+ | 必填 `field` + 1–32 个 `option` | 命令输入，只接受声明的 `option.value` |
| `option` | 3+ | 必填 `value`，无子节点 | 必须是 `select` 的直接子节点；`value` 为 1–128 字节命令 token（`A-Za-z0-9_.:/+-`） |
| `image` | 3+ | 必填 `asset`，无子节点 | 引用 `plugin.json.assets` 中的图片；`label` 为无障碍文本 |
| `video` | 3+ | 必填 `asset`，无子节点 | 引用 `plugin.json.assets` 中的 MP4；由用户主动播放 |

插件不能注入 HTML、脚本、样式、外部实体或任意属性。SDK 3 的 `image`/`video` 只能引用清单中声明的资产 ID；XML 内不能直接写 URL。外链资产（`assets[].url`）仅允许 HTTPS，由宿主下载并校验 `size`/`sha256` 后才可安装。

## rules.yaml（YAML 引擎）

采用两空格缩进的受限映射格式：只允许 `initial`、`rules`、`commands` 三个顶层分区；所有标量必须用双引号包围并可按 JSON 字符串解码，标量 ≤512 B、不得包含控制字符。每个分区最多 128 项，每个规则/命令条目最多 8 个属性；重复的节、条目、属性均拒绝。空行和以 `#` 开头的整行注释可忽略。

- `initial`：`字段名: "值"`。字段名为小写 symbol。
- `rules`：每个条目必须有至少一个 `prefix`/`suffix`/`contains`；出现的匹配条件必须**同时**满足。规则先去掉常见 Minecraft 时间/等级/颜色前缀，再按 `prefix` 开头、`suffix` 结尾、`contains` 包含关系匹配。
- 每条规则必须声明 `field`（状态字段），并且**恰好**声明 `value` 或 `capture` 之一。
- `operation`：`set`（默认，覆盖字段）或 `append`（把新值追加为一行，去掉空行，只保留最近 16 行；用于玩家进出记录）。
- SDK 2 起支持 `capture: number` 与 `percent`；SDK 3 起支持 `capture: boolean` 与规则的 `exclude`。`exclude` 在去掉日志外层后的整行上做字面量查找，命中则跳过该规则。

| 捕获 | 版本 | 结果 |
| --- | --- | --- |
| `text` | 1+ | prefix 与 suffix 之间的文本；超过 512 B 时按 UTF-8 边界截断 |
| `player` | 1+ | 匹配段（prefix/suffix 中间）必须是完整 Java 玩家名（1–16 位 `A-Za-z0-9_`）；非法则不更新 |
| `player-event` | 1+ | 匹配段是合法玩家名时返回**整行**（供进出记录）；非法则不更新 |
| `players` | 1+ | 匹配段必须是 `, ` 分隔的玩家名单（最多 64 个）；各名均须合法，结果为换行分隔名单 |
| `online` | 1+ | 必须匹配 `There are N of a max of M players online: ?<名单>`（N≤2 位、M≤9 位）；N 与名单人数一致，结果为换行分隔名单 |
| `online-summary` | 1+ | 同 `online` 的匹配，但结果为 `N 人在线` |
| `number` | 2+ | 匹配段中首个可带负号/小数的十进制数，最多 32 B；保留原样字符串 |
| `percent` | 2+ | 同上，但数字后必须紧跟 `%` |
| `boolean` | 3+ | prefix/suffix 之间去首尾空白的完整值，**区分大小写**：`true/on/yes` → `"true"`，`false/off/no` → `"false"`；其他值不更新 |

`percent`/`number` 都接受 `-?[0-9]+(\.[0-9]+)?`；超过 32 B 时整条规则不更新。日志匹配与状态更新不会改变插件能力；显示字段不能作为命令的可信来源。

## 命令与参数

命令 ID（YAML `commands` 的键或 Lua `commands` 表的键）必须是小写 symbol。

**SDK 1（旧兼容，仅 YAML）**：

- 仅允许 `text` 与可选 `player` 两个属性；不能使用 `inputs`。
- `text` ≤160 B，首词匹配 `[A-Za-z0-9][A-Za-z0-9_:-]{0,63}`。
- 没有 `player` 时只能是单个命令词；声明 `player: "<name>"` 时 `text` 必须恰为两个以空格分隔的词，第二词是 `{name}`，`name` 为小写 symbol。对应 XML 输入字段的 `field` 必须等于 `<name>`。

**SDK 2+**：

- `text` ≤256 B，首词规则同上；后续静态词只能由 `[A-Za-z0-9_.:/+-]` 组成（不能有引号、换行、空词或 shell 分隔符）。
- 可声明 `inputs: "name:validator,name2:validator2"`。占位符 `{name}` 必须独占一个空格分隔的词；每个声明的输入都必须被使用，调用时必须提供完全一致的参数集合，未声明的占位符拒绝。
- 参数值必须是字符串；每个输入按声明类型校验，失败返回 `null`，绝不发送原样文本。替换后的命令 ≤4096 B。
- 宿主/客户端 MUST 为命令携带当前 `packageRevision` 作为 `expectedRevision`；0.1.0 原生协议为兼容旧客户端允许 `command` 省略该字段，但宿主不得依赖省略时的过期保护。`prepareAction` 与 `event` 必须提供且精确匹配。

| 校验器 | 版本 | 取值范围 |
| --- | --- | --- |
| `player` | 2+ | 1–16 位 Java 玩家名：ASCII 字母、数字、下划线 |
| `token` | 2+ | 1–128 位 ASCII 字母数字及 `_ . : / + -` |
| `integer` | 2+ | `-?[0-9]{1,10}`（可带负号，最多 10 位数字） |
| `number` | 2+ | `-?[0-9]+(\.[0-9]+)?`，最长 32 B |
| `boolean` | 3+ | 严格 `true` 或 `false`（`toggle`/`select` 输入也走声明值校验） |

```yaml
commands:
  add-parent:
    text: "lp user {target} parent add {group}"
    inputs: "target:player,group:token"
```

每个声明的输入都必须有对应 XML `field`；`toggle`/`select` 提供枚举输入，`select` 只接受自身 `option.value`。业务合法范围（例如半径大小）仍由服务端命令验证。

## business.lua（Lua 引擎，SDK 2+）

`engine: "lua"` 时脚本返回一个表：

```lua
return {
    initial = { state = "等待日志" },
    commands = { refresh = { text = "list" } },
    on_log = function(line, state)
        if string.sub(line, 1, 6) == "Done (" then return { state = "运行中" } end
        return {}
    end
}
```

- `state` 是当前字段的副本；`on_log` 返回的表只更新已存在的 `initial` 字段。值必须是字符串（列表用换行连接，≤8192 B；其他值 ≤512 B），未知字段/超限更新拒绝。
- `commands` 使用与 YAML 相同的 `text`/`inputs` 合同；SDK 2+ 不支持旧 `player` 简写。Lua 不能发送命令。
- SDK 3 可另定义 `on_preflight(result, state)` 与 `on_action(result, state)`，接收宿主传入的有界 JSON 结果对象；与 `on_log` 共用预算、只更新声明字段。无效/过期事件不会触发回调。
- 每次加载或回调的沙箱：脚本内存 4 MiB；加载阶段另有 256 KiB 宿主状态副本预留（回调期间不再提供）；100000 个工作单位；25 ms 截止时间。VM 指令与 C 标准库估算工作量共用额度；违规不提交字段更新，热替换失败保留旧面板。
- 不开放 `os/io/package/debug/require/load/loadfile/dofile/coroutine/pcall/xpcall/collectgarbage/print/warn`、元表访问、`string.dump/pack/packsize/unpack`；不接受 Lua 字节码。
- 模式函数输入 ≤8 KiB、模式 ≤256 B、至多一个量词；含量词的模式必须以 `^` 开头；`gmatch` 不允许量词；平衡/前沿/反向引用不可用。`string.find(text, literal, 1, true)` 可做普通查找；表操作最多 8192 元素（含 move/unpack 显式范围）。
- Lua 源码放在预构建 ZIP 中（`business.lua`）；若附带 `rules.yaml`，必须为空/仅空白。SDK 3 可在 ZIP 中带 `assets/` 包内资产。

## SDK 3 资产、动作与预检

### 资产与媒体

`assets` 是 1–64 项数组；每项包含唯一 `id`、`mediaType`、`size`、`sha256`，并恰好声明 `path` **或** `url` 之一：

- `mediaType`：`image/png`、`image/jpeg`、`image/webp`（单项 ≤8 MiB）或 `video/mp4`（≤64 MiB）；总大小 ≤128 MiB；`size` ≥1。
- `sha256`：64 位小写十六进制；`icon` 必须指向一个图片资产。
- `path`：必须以 `assets/` 开头、相对包根的安全路径（≤512 B；禁止 `\\ : % ? # < > | * "`、绝对路径、`.`/`..`、空段或 Windows 保留名；`id` 与 `path` 均不能重复；SDK/CLI 对 `path` 做大小写不敏感去重，比原生引擎更严格）。文件会进入 ZIP。
- `url`：无凭据、无 fragment、无空白的 HTTPS 地址，≤2048 B；不进入 ZIP，安装时另行下载并校验摘要、大小与媒体签名。
- 包预算：SDK 3 的定义文件 + 全部声明资产（含外链的 `size`）合计 ≤128 MiB；生成 ZIP ≤128 MiB；安装时 ZIP + 外链资产下载合计 ≤128 MiB。旧 SDK 1/2 的 ZIP 与未压缩总量 ≤512 KiB。

### actions

`actions` 最多 128 项，ID 为小写 symbol，不能与 `commands` 的 ID 重复。按钮可引用任一类型；`reload.allowedCommands` 同时接受两种 ID。每个动作按实例单独授权、每次执行前必须确认；数据或日志不能授予动作权限。

```json
{
  "actions": {
    "inspect-config": {"kind": "file", "operation": "list", "root": "mcdr-config"},
    "diagnostics": {"kind": "host-task", "taskId": "server-status"}
  },
  "preflight": [{"kind": "mcdrPlugin", "id": "example_plugin", "version": "2.1.0"}]
}
```

- 文件动作：`kind: "file"`，必填 `operation`（`list/read/write/upload/download/rename/delete/mkdir`）与 `root`（`instance`/`mcdr-config`/`mcdr-plugins`/`minecraft`），可选 `path`（相对 root 的安全相对路径）。文件内容与目的地由宿主收集；`prepareAction` 只返回动作声明，不接收插件参数。
- 宿主任务：`kind: "host-task"`，必填 `taskId`（`[a-z][a-z0-9.-]{0,63}`）。插件只引用 Daemon 管理员配置的任务 ID；Worker 按自身平台载入同名预设并核对用户与实例权限。
- `prepareAction` 必须携带精确 `expectedRevision`，`arguments` 只能缺省或为空对象；返回授权后的动作描述对象或 `null`。`command` 只解析控制台命令。`packageRevision` 变化使旧动作确认失效。

### preflight

`preflight` 最多 32 项，每项 `{kind, id, version}`：`kind` 为 `mod`/`minecraftPlugin`/`mcdrPlugin`；`(kind, id)` 不能重复；`id` 为 1–128 位 `[A-Za-z0-9_.-]`；`version` 为 1–64 位 `[A-Za-z0-9_.+-]`。宿主启用插件前按**完整版本字符串**核对当前实例；缺失、不匹配或无法确认时按宿主规则阻止/提示。预检不发送命令或修改文件。

## 原生引擎与运行时能力

- 原生 ABI、请求/响应 JSON 与操作见 Launcher `native/schema/contract.md`。0.1.0 的操作全集：`version`、`inspect`、`reload`、`log`、`logs`、`snapshot`、`command`、`reset`、`gap`、`restore`、`prepareAction`、`event`。
- `version` 返回 `minSdk: 1`、`maxSdk: 3`、`runtimeVersion: "0.1.0"`、`maxLogBatch: 128` 与 `features`：`yaml.exclude`、`yaml.boolean`、`logs.extended-headers`。
- 请求 ≤512 KiB；`logs.lines` 批量 ≤128 行。单行日志 >8192 B 触发 `gap`；历史保留 256 行 / 256 KiB。事件 `result` ≤16 KiB、≤256 个值、深度 ≤6、键 ≤128 B。
- `reload` 在候选包完整校验并回放通过后原子替换；失败保留当前包与授权；`packageRevision` 递增使旧确认失效。`gap` 标记数据可能过期，UI 必须可见。
- 带 `logs.extended-headers` 的回放接受 Velocity、BungeeCord、Forge/NeoForge 常见原生时间前缀；规则匹配已识别外层后的正文并保留插件标签。使用 `yaml.exclude`/`yaml.boolean` 前用 `doctor` 核对目标引擎 `features`。
- `restore` 恢复内置 Paper 面板；安装包、README 或日志不能自行授予动作权限。

## 工具与校验边界

`spec/plugin.schema.json` 与 `spec/repository.schema.json` 是编辑器/结构提示，**不是完整校验器**；唯一完整校验链是 `rolithax-schema-sdk check`/`validate` 与 Launcher 的原生引擎。模板与官方插件样本由 CI 实际调用 SDK 与原生引擎验证。格式变更时必须同时更新本文件、原生引擎（及其测试）、结构 Schema 与模板。

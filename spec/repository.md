# Rolithax Schema Git 插件源

用户向客户端添加一个 GitHub 或 GitLab 仓库主页（如 `https://github.com/WLudy1012/rolithax-schema-plugins`），或一个可直接下载的自托管 HTTPS `README.md`。客户端从固定提交（自托管地址没有 commit pin）读取 README，按围栏中的目录 JSON 安装插件。本文件是插件源与 `source-index` / `fetch` 的**唯一规范**。

README 最多 256 KiB，可同时包含：

- 一个 `rolithax-schema-repository`（**V1**）围栏：面向 SDK 1/2 旧客户端；
- 一个 `rolithax-schema-repository-v2`（**V2**）围栏：面向 SDK 3 客户端，也可列出旧 SDK 1/2 插件以统一展示。

同一版本围栏只能出现一次。支持 V2 的客户端与 `fetch` **优先读 V2**；没有 V2 时才读 V1。`source-index` 则校验并更新 README 中**所有现存围栏**（见[维护流程](#维护流程)）。

## 标识与通用约束

- 目录 `id` 与插件 `id` 使用与 `plugin.json` 相同的命名空间规则：至少两段、每段 `[a-z][a-z0-9-]{0,63}`、总长 ≤96。
- 插件 `version` 与 `plugin.json` 相同：恰好三段 `0|[1-9][0-9]{0,8}`。
- 同一目录内插件 `id` 不重复；一份目录最多 256 个插件。
- JSON 不允许重复键；所有字符串为 UTF-8，`name`/`description` 等元数据非空白且 ≤512 B。
- `readme` 是可选、相对 README 所在目录的安全路径（≤512 B，遵循下方通用路径规则），仅供展示；客户端不执行仓库内代码或 Git hooks。

## V1 目录

V1 根字段：必填 `schemaVersion: 1`、`id`、`name`、`plugins`；可选 `description`。V1 插件条目没有 `sdkVersion`，由旧客户端按 SDK 1/2 规则处理：

```json
{
  "schemaVersion": 1,
  "id": "example.repository",
  "name": "示例插件源",
  "description": "Minecraft 控制面板",
  "plugins": [
    {
      "id": "example.panel",
      "version": "1.0.0",
      "name": "示例面板",
      "description": "查看运行状态",
      "engine": "yaml",
      "source": {
        "type": "files",
        "path": "plugins/example",
        "files": [
          {"path": "plugin.json", "sha256": "由 source-index 生成", "size": 0},
          {"path": "ui.xml", "sha256": "由 source-index 生成", "size": 0},
          {"path": "rules.yaml", "sha256": "由 source-index 生成", "size": 0}
        ]
      }
    }
  ]
}
```

V1 条目必填 `id/version/name/description/engine/source`；可选 `readme`、`compatibility`。示例的摘要/大小先填 0 占位，运行 `source-index` 后必须替换为真实值。

V1 的 `source`：

- `files`：仅 YAML；`files` 必须且只能列出 `plugin.json`、`ui.xml`、`rules.yaml` 三项。
- `package`：YAML 或 Lua 预构建 ZIP；`{url, sha256, size}`，`size` ≥1，ZIP ≤512 KiB。
- V1 不支持 SDK 3 元数据、媒体资产、组合控件或动作；旧插件保持原格式，可以只存在于 V1 围栏中。

## V2 目录

V2 根字段：`schemaVersion: 2`，必填 `id`、`name`、`description`、`authors`（1–16）、`homepage`（HTTPS）、`icon`，以及 `plugins`；可选 `readme`、`compatibility` 等展示字段。

每个 V2 插件条目必填 `id`、`version`、`sdkVersion`（1/2/3）、`engine`、`name`、`description`、`license`、`authors`、`homepage`、`icon` 与 `source`；可选 `readme`、`compatibility`。**即使 `sdkVersion` 为 1 或 2，V2 条目也必须补齐作者/许可证/主页/图标**；其原包格式不变，目录元数据与 `plugin.json` 的说明性字段可不同（`sdkVersion: 3` 时必须与 `plugin.json` 完全一致）。V2 中的 SDK 1 条目只能使用 `engine: "yaml"`。

`icon`（根与插件）是图片描述：`mediaType` 为 `image/png`/`image/jpeg`/`image/webp`，`size` 为 1–8 MiB，`sha256` 为 64 位小写十六进制；再声明 `path`（相对 README 所在目录）或 `url`（无凭据、无 fragment 的 HTTPS）之一。SDK 3 插件的目录图标必须与 `plugin.json.icon` 指向资产的摘要、大小和媒体类型一致。

各版本的 `source` 规则：

| 插件版本 | `files`（仅 YAML） | `package` |
| --- | --- | --- |
| SDK 1/2 | **恰好**三项：`plugin.json`、`ui.xml`、`rules.yaml`；不得有 `assets/` | YAML 或 Lua；ZIP 与未压缩总量均 ≤512 KiB |
| SDK 3 | 三项定义文件 + 清单中所有 `path` 资产的 `assets/...` 路径；最多 67 项；外链 `url` 资产不列入 | YAML 或 Lua；定义 + 全部声明资产（含外链 `size`）≤128 MiB；ZIP ≤128 MiB；安装时 ZIP + 外链资产 ≤128 MiB；ZIP 中可含 `assets/` |

通用路径规则：

- `source.path`、`icon.path`、`readme` 及自托管 README 的相对路径都相对 **README 所在目录**；README 在仓库根时即仓库根。
- `source.files[].path` 相对 `source.path` 目录（如 `plugin.json`、`assets/icon.png`）。
- 所有路径 ≤512 B，禁止绝对路径、反斜线、`.`/`..`、空段、结尾空格/点、`\ : % ? # < > | * "` 与控制字符、Windows 保留名（`CON`/`NUL`/`PRN`/`AUX`/`COM0-9`/`LPT0-9`）；同一路径按大小写不敏感比较不得重复。
- `package.url` 为无凭据、无 fragment、无空白的 HTTPS 地址（≤2048 B）；`size` ≥1 且不超过对应版本预算；`sha256` 为小写 64 位十六进制。

ZIP 结构：根目录只允许 `plugin.json`、`ui.xml`、`business.lua`（Lua 引擎）或 `rules.yaml`（YAML 引擎；Lua 可附空 `rules.yaml`），以及 SDK 3 的 `assets/` 包内资产。禁止目录条目、符号链接、加密条目、重复条目、未知文件或路径穿越；条目数最多 68；所有条目按未压缩大小校验，且实际条目集合必须与 manifest 声明一致。`fetch` 对 `files` 模式重新打成 ZIP；对 `package` 模式不重打包，保留下载字节。

## 下载与校验

- GitHub/GitLab 仓库先解析为不可变 commit：GitHub 用 API，403/429 时回退 `commits/HEAD.atom` 提取 commit；GitLab 用 commits API。`raw.githubusercontent.com` 的 README 地址必须包含 40 位 commit SHA。自托管 HTTPS `README.md` 直接读取，不做 commit pin。
- 重定向仅允许 HTTPS；最多 5 次；单次请求 30 s 超时。带 `--asset-cache` 可覆盖默认 `fetch` 缓存目录。
- `files` 模式逐文件校验 `size`/`sha256`，校验后在内存/临时目录组装 ZIP，再校验 manifest、媒体与身份；`package` 模式校验 ZIP 的 `size`/`sha256` 后解包校验。
- 外链资产按 manifest 的 `url` 另行下载，校验大小、SHA-256 与媒体签名后存入缓存。`fetch` 不读取/信任缓存中已有文件；每次仍下载校验并按 `sha256` 覆盖写入。默认缓存目录是 **`<OUTPUT>.assets/`**（例如 `panel.zip.assets/`），每个文件名为其 `sha256`。
- `fetch` 输出 JSON：`file`、`repositoryReadme`、`size`、`sha256`，下载了外链资产时另有 `assetCache`。
- 摘要只证明下载内容与选定 commit/README 一致，不证明作者可信；宿主仍独立管理来源信任、实例安装与逐动作授权。安装前显示来源、版本与动作清单，更新不得扩张已授权动作。

## 维护流程

1. 修改插件、样本与官方格式来源，运行 `check`、`test`、`pack`。
2. 如需媒体：SDK 3 的 `assets/` 文件进入清单；外链资产确认 HTTPS、大小与 SHA-256；先 `pack`，再把 ZIP 上传到稳定 URL，并将 `url`/`size`/`sha256` 填回 `package` 条目。
3. 运行 `source-index ROOT`：
   - 解析 README 中**每一个** V1/V2 围栏（不是只改优先围栏）；校验 id、版本、元数据、source 与文件路径。
   - 对 V2 的根/插件 `icon.path` 读取本地图片，校验媒体签名并更新 `size`/`sha256`。
   - 对 `files` 插件用原生引擎校验 `source.path` 的目录，核对目录元数据与 `plugin.json` 一致，并用实际文件摘要/大小重写该围栏的 `source.files`。
   - `package` 条目不会由 `source-index` 自动改写 URL/摘要/大小，发布 ZIP 后需手工更新。
   - 只替换围栏 JSON 块，不改写 README 其他文字；`--check` 不写文件，只要任一现存围栏过期/无效就以非零退出。
4. 同时保留 V1 与 V2 时，**两个围栏都会校验和更新**；旧 V1 围栏不能被当作可忽略的存档。建议 V1 是 V2 的子集（相同插件 id/版本），官方源额外用 CI 断言这一点。
5. 在 CI 运行 `source-index ROOT --check`，再运行 `test`/`pack` 等实际校验；`.github/workflows` 固定 SDK 与 Launcher 的 commit SHA。

`source-index` 只校验本地声明；它不会访问网络下载 `package` 或外链媒体。`fetch` 才沿 README 的固定 commit 下载并校验全部内容。

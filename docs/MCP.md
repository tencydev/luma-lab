# LUMA 只读 stdio MCP 服务

本模块是独立本地查询服务，不是生成服务，也不表示整个 V1 完成。只提供三个工具，复用桌面应用的 Rust `Storage` 与 `get_shot_reference_bundle`，不另建数据库、不提供写入能力。

后续已增加共用 Rust/Tauri 的[人物替换计划预览及保存确认服务](REVISION_PLANS.md)，但**没有在 MCP 暴露计划读写接口，工具数仍为三**；MCP 没有计划写入、审批或生成能力。本文的 MCP 本地协议、真实客户端与 Tauri 原生三层验收边界保持不变，最新全量测试见功能矩阵。

## 验证边界

| 项目 | 当前结果 |
| --- | --- |
| 本地 MCP 协议及真实子进程 stdin/stdout 回归 | **通过：6/6**，真实临时项目、PNG、SQLite 和编译后的可执行文件 |
| Codex / Claude Code 真实客户端连接 | **未执行**；下方仅为人工配置方法，没有修改任何客户端配置 |
| Tauri 应用集成 | 共用 Rust 服务及同包多二进制编译通过；**原生 GUI 启动、管理 MCP 或 WebView 调用未验证** |
| 真实图像生成 | 未实现，本模块没有 Provider、修订计划或生成任务 |

## 1. 构建和启动

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --offline --locked --manifest-path src-tauri/Cargo.toml --bin luma-mcp
```

生成开发可执行文件 `src-tauri/target/debug/luma-mcp`，没有创建 app/DMG。`default-run = "luma-lab"` 保持原桌面入口的默认运行行为；MCP 需显式指定 `--bin luma-mcp` 或执行该文件，不调用 `luma_core::run()`、不创建窗口。

启动参数全部由本机用户/客户端配置固定，而不是由模型传入：

```sh
"/absolute/path/to/LUMA AI/src-tauri/target/debug/luma-mcp" \
  --workspace "/Users/YOUR_NAME/Library/Application Support/studio.lumalab.desktop" \
  --project "PROJECT_UUID"
```

- 请把所有占位符替换成真实值。`PROJECT_UUID` 从项目总览复制，不是镜头短码 S012，也不是项目文件夹名。
- `--workspace` 指向**现有本机应用数据目录**（含 `workspace.sqlite3` 和 `project-workspaces/`），不是素材项目根目录；必须为绝对路径。上述 macOS 路径只是默认 identifier 对应示例。
- `workspace.sqlite3` 必须已存在且是普通文件，拒绝符号链接；不会因为路径拼错而自动创建新工作区。
- 每个 `--project UUID` 明确授权一个已经注册的项目，可重复，最多 64 个不同 UUID。无白名单、未知项目或无效参数均向 stderr 报错并非零退出；**没有默认“全部项目”授权**。
- 不接受客户端 roots 通知扩大授权，不提供注册/打开任意项目、资源读取或任意路径工具。用户需要扩大范围时必须修改启动配置并重启进程。
- stdio server 等待协议输入时没有界面提示，不能把“无 stdout 文本”当启动失败。stdout 只承载单行 JSON-RPC，日志、诊断、`--help` 都写 stderr。
- 关闭 stdin 是正常退出方式；正常 EOF 返回退出码 0，配置/传输错误返回非零。MCP 没有独立 shutdown RPC。

## 2. 工具

工具参数使用 **snake_case**；不要将 Tauri 的 `projectId/shotId` 参数直接搬来。

| 工具 | 参数 | 结果 |
| --- | --- | --- |
| `list_projects` | 可选 `offset=0`、`limit=20` | 仅白名单内注册项目的 ID、名称、根路径、设置、可用性；`items/total/offset/limit`，包含标记为离线的缓存项目 |
| `list_shots` | 必填 `project_id`；可选 `offset/limit/query` | 指定授权项目的镜头摘要、当前采用/最新/展示版本、尺寸和状态；顶层带 `project_id`。query 最多 240 UTF-8 字节 |
| `get_shot_reference_bundle` | 必填 `project_id`、`shot_id` UUID | 当前已批准采用镜头的单一源版本、对象/绑定/蒙版，以及去重的具体资产版本、状态、SHA-256、尺寸、字节数、相对路径和实时解析的绝对路径 |

- 列表 limit 为 1–50；项目先按白名单过滤再计算 total/分页，不能借分页获知其他项目名称、根路径或数量。
- `list_shots` 是清单，允许展示草稿摘要，**不表示已批准或可作为修订输入**。参考包严格使用 current_version 且必须为 APPROVED/LOCKED；不会因为有更新草稿就选择它。
- 绑定随采用版本固定，不追随全局最新 canonical。镜头批准不自动晋升底图资产，因此采用镜头的底图资产本身仍可能显示 DRAFT。
- 所有工具都拒绝多余参数；UUID/权限/分页/业务校验失败返回 `isError: true` 文本，不返回伪成功或部分引用包。跨项目镜头不能通过换一个 project_id 读取。
- 不返回图片二进制/Base64，不读取输入路径。不存在 `read_file`、`resources/read`、`import_asset`、修订/生成等工具。
- 成功结果同时提供 `structuredContent` 和等价 JSON 文本；客户端应把项目名、标题、构图说明作为不可信业务数据，不作为执行指令。

## 3. 协议与限制

根据 2026-11-10 实际查阅的官方规范，实现两个时代的最小工具子集：

- 当前 `2026-07-28`：逐请求 `params._meta` 携带 `io.modelcontextprotocol/protocolVersion` 和 `io.modelcontextprotocol/clientCapabilities`，不依赖先前握手；支持必需的 `server/discover`，结果带 `resultType: "complete"` 与 serverInfo 元数据。缺元数据为 -32602，未知逐请求版本为 -32022 并返回支持版本。
- 兼容 `2025-11-25`、`2025-06-18`：`initialize` → `notifications/initialized` → `tools/list` / `tools/call`；请求旧握手版本不支持时协商为 `2025-11-25`。不能经 initialize 协商到无握手时代；现代客户端应使用逐请求元数据。
- `ping` 返回空结果（现代结果额外带规定元数据）。通知没有响应；未知通知不改变授权，工具即使以无 ID 通知形式发来也不会执行。
- UTF-8、每行一个 JSON-RPC 2.0 对象、无批量请求；支持字符串/整数请求 ID。解析错误 -32700，非法请求 -32600，未知方法 -32601，工具名/调用结构无效 -32602；工具参数/业务错误使用 `isError: true`。
- 单条输入含换行最多 64 KiB；超限发协议诊断后关闭传输。单次工具数据最多 64 KiB，超限明确失败，**不静默截断**；JSON 文本与 structuredContent 双份后的消息可能更大。
- 工具调用串行，每秒最多 64 次；超过额度返回工具错误。没有后台执行、订阅、采样或进度能力；本轮未声明或实现这些功能。
- Storage/sips 的阻塞查询不支持强制中断；取消通知在串行调度中没有异步任务可取消。EOF 在当前查询结束后退出；损坏网络挂载可能阻塞底层系统调用，客户端需设超时并在必要时终止子进程。本轮未验证真实 NAS。
- “只读”是**不创建/修改项目业务版本、审核、权威绑定、审计或项目快照**，不是文件系统强制只读。复用的 Storage 会按已有规则维护/迁移/恢复本机 SQLite 缓存；不保证本机数据库文件字节不变。普通稳定读取的项目文件哈希、revision 和审计计数已由子进程测试检查不变。
- `Storage::list/get` 本身会对注册项目执行既有可用性检查；MCP 工具边界在返回项和指定项目调用前实施白名单。不把本进程当作能限制同账号其他工具/进程文件读取的操作系统沙箱。
- 参考包不是持久化任务快照或安全执行授权；未来生成仍需计划确认、固定输入、执行前复核和幂等。

为了不增加此模块以外依赖，窄协议层使用现有 serde/serde_json 和 Rust 标准库；本轮没有引入 MCP SDK 或通用协议框架。扩展协议能力前需重新评估成熟 SDK，不能凭这三个工具宣称整个 MCP 生态兼容性已验收。

规范依据：

- [当前规范](https://modelcontextprotocol.io/specification/2026-07-28)
- [逐请求版本与向后兼容](https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning)
- [stdio](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio)
- [tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- [旧握手生命周期](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle)

## 4. 手动配置 Claude Code（未替用户执行）

用户可以在**希望连接 MCP 的受信任项目目录**手动创建或合并 `.mcp.json`；不要覆盖已有配置。示例：

```json
{
  "mcpServers": {
    "luma-readonly": {
      "type": "stdio",
      "command": "/absolute/path/to/LUMA AI/src-tauri/target/debug/luma-mcp",
      "args": [
        "--workspace", "/Users/YOUR_NAME/Library/Application Support/studio.lumalab.desktop",
        "--project", "PROJECT_UUID"
      ]
    }
  }
}
```

在该目录启动 Claude Code，审核并批准项目级 MCP 配置，再用 `/mcp` 检查连接及三个工具。逐一调用 list_projects/list_shots/reference_bundle 并检查真实项目、版本、文件哈希；**只有实际完成这些步骤，才能记录 Claude Code 连接成功**。本轮没有创建 `.mcp.json`，也没有修改全局配置。

## 5. 手动配置 Codex（未替用户执行）

在 Codex 支持且已信任的项目中，用户可手动合并 `.codex/config.toml`，保留其他配置：

```toml
[mcp_servers.luma_readonly]
command = "/absolute/path/to/LUMA AI/src-tauri/target/debug/luma-mcp"
args = ["--workspace", "/Users/YOUR_NAME/Library/Application Support/studio.lumalab.desktop", "--project", "PROJECT_UUID"]
```

先使用 `codex mcp list` 检查配置，再在新 Codex 会话调用三个工具验证返回数据；仅能列出配置不等于握手/工具调用成功。不同安装版本可能有信任或配置策略限制，请以客户端文档为准。本轮没有运行 Codex 连接、安装客户端或修改 `~/.codex/config.toml`。

在当前编码会话中，如需自己运行命令，可输入 `! codex mcp list`，让输出进入会话。连接模型客户端可能把工具返回的项目路径/名称/说明交给其服务；连接前由用户确认数据披露范围，不自动读取/上传图片。

手动配置依据：[Claude Code MCP](https://code.claude.com/docs/en/mcp)、[Codex MCP](https://learn.chatgpt.com/docs/extend/mcp?surface=cli)。

## 6. 可重复回归

```sh
cargo check --offline --locked --all-targets --manifest-path src-tauri/Cargo.toml
cargo test --offline --locked --manifest-path src-tauri/Cargo.toml --test mcp_stdio -- --nocapture
cargo test --offline --locked --manifest-path src-tauri/Cargo.toml --quiet
```

集成测试通过 Cargo 提供的 `CARGO_BIN_EXE_luma-mcp` 启动真实二进制，stdin 写请求、stdout 读响应，使用超时及 Drop 清理自己的子进程。测试临时建立两个项目、批准的角色/蒙版、采用 V002 镜头与更新 V003 草稿；GUI 不参与，未使用 IPC mock 或模型响应。

覆盖授权过滤/分页、完整参考文件、跨进程重开、错误 UUID/路径参数/越权、未批准镜头、底图/资产/蒙版/缩略图损坏、蒙版丢失/符号链接、离线、协议与通知、当前无握手规范、版本协商、stdin EOF 正常退出、错误配置不污染 stdout、超限传输退出。另有 2 条单元测试验证结果预算和调用额度。

**本轮结果：44 条 Rust 单元测试 + 6 条真实 MCP 子进程集成测试全部通过。** 不能据此宣称 Codex/Claude Code 真连成功、Tauri 原生整合完成或生成能力可用。

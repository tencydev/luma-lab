# LUMA AI STUDIO V1 功能矩阵

更新：2026-11-10。本文件基于当前 `phase-3-shots-storyboards` **未提交工作区**、源码和本轮实际测试，不仅依据阶段编号或测试数量。

**结论：V1 远未完成。已有项目/资产基础、部分镜头编辑和独立只读 MCP 查询；结构化修订任务、图像生成、结果任务链和恢复等核心链路尚未打通。MCP 本地协议通过，不等于 Codex/Claude 客户端真实连接或 Tauri 原生集成成功。本轮不是发布、打包或最终验收。** 代码和现有需求中的产品名仍为 LUMA LAB，未擅自更改品牌、identifier 或版本号。

## 本轮更新：修订计划持久化与显式确认服务（2026-11-10）

新增 `src-tauri/src/revision_store.rs`、`revisions_schema.sql` 和 `src-tauri/tests/revision_plans/mod.rs`。复用现有预览校验器、Storage Immediate 事务/审计/快照；只做人物替换计划的保存/查询/确认/取消，不生成图片，不增加 MCP 写工具。

| 子能力 | 当前状态 | 证据与边界 |
| --- | --- | --- |
| 计划 ID、不可变请求/文件输入、DRAFT/CONFIRMED/CANCELLED 状态及分页查询 | 已完成且已验证（Rust 服务） | `revision_store.rs:63,369,418,423,455,475`，新六条真实文件/SQLite 测试 |
| 确认前 expected_digest、源采用版本/替换 canonical/文件复核，失败不改变草稿 | 已完成且已验证（Rust 服务） | `tests/revision_plans/mod.rs:154,345`，权限受限快照发布失败时事务回滚；无自动挑选新版本 |
| 统一 schema3 快照、新本机索引/迁移恢复、旧 schema1/2 读取与缓存保护 | 已完成且已验证（临时目录） | `assets.rs:96,451,574,640`、`tests/revision_plans/mod.rs:51,398`；先验证完整计划再按外键顺序恢复，不用旧格式抹掉已有计划 |
| 计划引用/状态保护、取消保留历史、离线只读 | 已完成且已验证（Rust 服务） | `revisions_schema.sql`、`tests/revision_plans/mod.rs:255,498`；取消释放活动状态保护，不删除历史输入 |
| 真正的人工审核 GUI / 人员身份认证 / 原生调用 | **未实现 / 未实现 / 未验证** | confirmed_by 是调用方自报标记；测试调用确认接口不等于真人已审核；Tauri 五个薄命令只通过编译 |
| MCP 计划接口 / 生成任务/Provider/结果回存 | **未暴露 / 未实现** | 仍是三个只读 MCP 工具，没有修改客户端配置，CONFIRMED 不是生成成功或永久可执行保证 |

本轮最终：TypeScript、Rust 全目标检查、Vite 前端构建通过；**44 单元 + 6 真实 MCP 子进程 + 11 修订集成（5 预览、6 保存确认），共 61 项通过**；原有浏览器隔离 IPC **8/8**。格式检查/差异空白检查通过，未暂存提交；无真实客户端/原生 GUI/SSD-NAS/模型生成验收，无打包。

保存/确认/取消会有意增加业务审计和项目快照，但不改原图、资产权威或镜头采用版本。元数据 schema 升至3，不是产品发行升级；未在用户生产项目运行迁移。接口、状态、恢复和限制见 [修订计划文档](docs/REVISION_PLANS.md)。下一最小模块建议计划审核 GUI（预览→保存→重开→明确确认/取消），补真实数据调用及交互回归，再进入任务输入快照/执行前复核。

## 上轮更新：人物替换计划预览与校验（2026-11-10，历史结果）

新增共用服务 `Storage::prepare_revision_plan`（`src-tauri/src/revisions.rs:65`）及 Tauri 薄适配（`src-tauri/src/lib.rs:250`）。本轮把完整 RevisionPlan 拆为首个最小子模块：**只准备/校验 PREVIEW_UNSAVED，不保存、不批准、不生成**。MCP 保持原来三个只读工具不变，没有暴露计划接口；没有 schema/依赖/版本升级或新 UI。

| 子能力 | 状态 | 证据/边界 |
| --- | --- | --- |
| 人物替换的明确源版本、目标对象、替换资产/版本、允许属性及保留约束 | 已完成且已验证（仅预览） | `revisions.rs:34,46,52,65`，R：`tests/revision_preview.rs:208` |
| 当前批准采用版本、同项目/正确对象、目标自身已批准蒙版、替换版本批准/各属性 canonical、文件完整性校验 | 已完成且已验证（仅预览） | R：`revision_preview.rs:336,435,495,532`，不回退版本、不猜蒙版、不接收路径 |
| 源与替换输入的一致元数据读取 | 已实现但未验证（并发故障注入）；正常路径回归通过 | `shots.rs:622` 将既有参考包提取为内部读事务 helper；同一项目数据库读事务解析源/替换，原参考包及 MCP 六条回归不变；不是文件租约 |
| 计划保存、计划 ID、审批/取消、跨会话读取 | **未实现** | 返回 PREVIEW_UNSAVED、requires_human_confirmation=true；没有假审批记录或业务写入 |
| NL 语义理解、图像生成、像素保留/合成、结果差异审核 | **未实现** | 修改意见仅原文保留；保留项是约束而非结果保证，见 [详细边界](docs/REVISION_PLANS.md) |
| Tauri 原生调用 / 修订 UI / MCP 计划工具 | **未验证 / 未实现 / 未暴露** | 仅薄适配通过编译；现有 MCP 白名单、工具列表和配置不变 |

最新验证：TypeScript、Rust 全目标检查、Vite 前端构建通过；**44 单元 + 6 真实 MCP 子进程集成 + 5 真实文件/SQLite 计划预览集成，总 55 项通过**；浏览器隔离 IPC **8/8**。最初检查有一个测试未用导入警告，已定点移除，最终检查无该警告。成功/错误预览验证镜头、项目文件哈希、快照、业务 revision/审计不变；缓存维护仍沿用 Storage。未执行客户端真连、原生 GUI 或模型生成；未打包/暂存/提交。

下一最小开发模块是计划持久化与人工确认，需纳入 SQLite 关系/版本外键与统一项目快照恢复，审批时复核输入；不直接把预览视为已保存或执行授权，不提前做 Provider/队列。

## 上轮更新：独立只读 stdio MCP（2026-11-10，历史结果）

本轮新增 `src-tauri/src/bin/luma-mcp.rs`、`src-tauri/src/mcp.rs`、`src-tauri/tests/mcp_stdio.rs` 和 [MCP 手动配置/限制](docs/MCP.md)。只做三工具查询，不加入 Provider、RevisionPlan 或写入。复用 Storage 和 get_shot_reference_bundle，没有 schema 改动或新依赖；`lib.rs` 仅导出共用服务/入口，Cargo 增加 default-run 保持桌面默认入口。

| 必须区分的验证 | 本轮状态 | 证据 |
| --- | --- | --- |
| MCP 本地协议与真实子进程 | **已完成且已验证（当前只读子集）** | `tests/mcp_stdio.rs:313,401,514,575,619,637` 六条 stdin/stdout 集成测试全部通过，实际二进制、临时 PNG/SQLite，不使用 IPC mock |
| Codex / Claude Code 真实客户端连接 | **未验证** | 未安装/更改客户端配置、未发起客户端连接；仅提供手动项目级 JSON/TOML 示例 |
| Tauri 应用集成 | **共享代码编译通过；原生集成未验证** | `cargo check --all-targets` 包含桌面和 MCP；未启动 GUI，未增加 MCP 设置/管理 UI，也未做原生 WebView 验证 |

本轮最终：Rust `cargo check --offline --locked --all-targets` 通过；独立 `cargo build --bin luma-mcp` 通过；**44 条单元测试 + 6 条真实 MCP 集成测试通过（合计 50）**；TypeScript 通过；既有隔离 IPC UI **8/8**。上述 Rust 命令均带 `--manifest-path src-tauri/Cargo.toml`，测试使用离线/锁定依赖。未构建 app/DMG，未暂存/提交。

安全范围：启动时必须指定现有绝对 workspace 路径和 1–64 个已注册项目 UUID，默认不授权任何项目；工具拒绝任意路径/多余参数，项目在业务调用前鉴权。list_projects 只返回白名单内数据/数量；参考包只用批准采用版本。stdout 仅协议、stderr 诊断；输入与工具数据 64 KiB 限制、分页/额度约束，超限明确报错不截断。

当前规范按官方页面核对为 `2026-07-28`：支持逐请求元数据与 server/discover；另支持 `2025-11-25`、`2025-06-18` 的 initialize → initialized 流程。没有引入 SDK，窄协议层使用现有 serde 与标准库；不宣称完整 MCP 所有可选能力。同步 Storage 查询不支持强制中断，真实 NAS 阻塞、实际客户端兼容性留待验证。只读指不写业务版本/状态/权威/审计/项目快照；既有本机缓存维护不等于文件系统只读。

## 1. 依据、范围与状态口径

- 完整需求存在：`docs/REQUIREMENTS.md`，尤其第七至十三章（资产、镜头、修订、MCP、任务、生成），以及第十八章数据模型。不存在“缺少需求所以只做管理 UI”的理由。
- 架构/计划依据：`docs/ARCHITECTURE.md`、`docs/PLAN.md`。GUI 与未来 MCP 必须复用 Rust Application Service；不在 MCP 中另写数据库业务。
- 当前实现以 `src-tauri/src/{storage,assets,shots}.rs`、SQL schema、`src/` 及测试为准。
- 用户本轮新增/明确的优先级：同时面向 Codex/Claude；按 MCP → 权威引用解析 → 精准修订任务 → Provider → 新版本回存推进；每轮只做一个可验证模块。历史“先打包结束 Phase 3”“不启动下一阶段”不再是本轮约束，禁止擅自暂存/提交仍有效。

| 状态 | 含义 |
| --- | --- |
| 已完成且已验证 | 该行明确限定的能力已有实现和已运行的验证；不扩大为整个产品、所有硬件或原生 GUI 验收 |
| 已实现但未验证 | 对应实现可定位，但尚无覆盖该范围的实际运行证据，例如新命令的 WebView 调用或四类资产逐类原生流程 |
| 部分实现 | 需求的一部分已存在，仍有功能、集成或完整流程缺口；下表必须写明缺什么 |
| 未实现 | 当前可执行源码/数据模型/依赖中未发现该能力；需求文档、目录、普通元数据 revision 和测试 mock 不算实现 |

验证层级：**R** = 真实 Rust 服务、临时目录/图片/SQLite；**P** = 真实 MCP 子进程本地协议；**B** = Chrome/Playwright 隔离 IPC；**C** = 编译；**N** = 真实 Tauri 原生交互；**G** = 真实生成服务。P 不等于 Codex/Claude 真实客户端连接，R/P/B/C 均不能替代 N/G。

## 2. 按用户 12 项逐项核查

| # | V1 能力 | 当前状态 | 实际实现、源码依据 | 测试依据与缺口 |
| --- | --- | --- | --- | --- |
| 1 | 多项目管理及项目隔离 | **部分实现** | 创建、最近项目、搜索、重开、独立 UUID、身份核验、隔离路径已实现：`src-tauri/src/storage.rs:81-219`、`src/main.tsx:90-132`；资产和镜头均带 project_id 复合关系：`assets_schema.sql:7-29`、`shots_schema.sql:2-42` | R：`storage.rs:308` 的 `isolated_projects_reopen_and_migrate`、`:500` 重复身份拒绝；B：`tests/ui/workspace.spec.ts:41`、`linkage.spec.ts:4`。项目封面、重命名、归档、移除索引、真实进度等需求未实现；不是完整项目中心 |
| 2 | 本地/SSD/NAS 路径、离线识别与恢复 | **部分实现** | 用户选路径、相对路径解析、身份检测、离线缓存、重定位；本机 SQLite 与项目快照分离：`storage.rs:114-219`、`assets.rs:418-679`；前端轮询/focus 检测：`main.tsx:78-87` | R：`storage.rs:339` 路径逃逸/离线、`assets_tests.rs:233` 迁移/新索引恢复、`shots_tests.rs:432` 镜头关系恢复。仅临时目录测试，真实移动 SSD/NAS、断线中写入/重连、网络文件系统无覆盖原子发布仍未验证；不承诺多客户端写入 |
| 3 | 人物/场景/服装/道具分类与资产导入 | **已实现但未验证**（四类逐类完整流程） | 四类及其他五类均有 schema、路径映射和 UI；真实 PNG/JPEG 复制、哈希、缩略图、版本导入已实现：`assets_schema.sql:7-20`、`assets.rs:114-126,726-960`、`src/AssetLibrary.tsx:32-42` | 共用导入 R 已验证：`assets_tests.rs:74` PNG/缩略图/源文件不变、`:400` JPEG；分类筛选含 Character/Location，B：`tests/ui/assets.spec.ts:4,120`。未有 Costume/Prop 逐类完整原生验收，不能将共用路径测试称为四类全覆盖；本行不是说共用导入未运行 |
| 4 | 权威版本、引用关系与替换机制 | **部分实现** | 逐步审核/锁定、属性级 canonical、精确版本解析、关联镜头查询、手动改绑定并另存版本：`assets.rs:962-1053`、`shots.rs:777-868,928-1040`、`src/AssetShotReferences.tsx`。本轮增加当前采用镜头的已校验引用包：`shots.rs:613` | R：`assets_tests.rs:130`、`shots_tests.rs:102,253,666`；B：`assets.spec.ts:4`、`linkage.spec.ts:4`。尚无人物/场景/局部图像替换引擎、批量修订计划或结果验证；“替换绑定”不是“图片中的人物已替换” |
| 5 | 镜头底图、选区、蒙版、版本与审核 | **部分实现** | 镜头/底图复制导入、归一化矩形、明确资产版本绑定、同尺寸已批准 PNG、草稿另存、审核采用/历史采用：`shots.rs:552-868`、`src/ShotCanvas.tsx:18-31`、`src/ShotWorkspace.tsx:24-55` | R：`shots_tests.rs:102,163,370,602`；B：`tests/ui/shots.spec.ts:47,220`。首图→选区→已有资产/蒙版→新版本→批准→重开已分层验证；N 未验收。全新蒙版导入后保存会清空 importedMask、审核快捷入口消失，既有问题仍在；无像素绘制/自动分割/修改前后差异对比 |
| 6 | MCP 服务端与 Codex/Claude 客户端接入 | **部分实现** | 独立 stdio 二进制及窄 JSON-RPC 层：`src-tauri/src/bin/luma-mcp.rs`、`mcp.rs:188,225,366`，当前逐请求规范/旧握手、通知、错误、EOF、只读白名单均已实现；手动配置见 `docs/MCP.md` | P 六条通过：`src-tauri/tests/mcp_stdio.rs`；没有真实 Codex/Claude 连接或 GUI 管理集成。标准库/现有 serde 实现，不新增 SDK；不能把本地协议通过说成客户端接入成功 |
| 7 | MCP 项目/镜头/资产/权威版本查询 | **部分实现** | 本轮三工具 list_projects/list_shots/get_shot_reference_bundle：`mcp.rs:98,127,134`，复用 Storage 和 `shots.rs:613`。返回授权项目、镜头及已采用版本的明确资产/蒙版、哈希、尺寸、路径 | P：`tests/mcp_stdio.rs:313,401,575`，含进程重开读取、无业务写入。独立 list_assets/get_canonical_assets 等更广查询工具尚未暴露，无真实客户端跨会话证据；R 基础见 `shots_tests.rs:666,829,894` |
| 8 | 自然语言修改→结构化任务与校验 | **部分实现** | `revisions.rs` 有预览与严格校验；`revision_store.rs` 保存/读取/显式确认取消，schema3 三关系表与统一快照。预览仍为 PREVIEW_UNSAVED，保存为 DRAFT，确认单独复核输入后才为 CONFIRMED | R：原5条预览 + 新6条保存确认通过。**NL 语义理解、真正人工审核 UI、任务编排未实现**；confirmed_by 不是认证身份，后端确认测试不等于真人已操作，CONFIRMED 不能冒充已执行或已生成 |
| 9 | 生成前锁定与版本快照、防引用错乱 | **部分实现** | 已有具体版本引用、LOCKED、引用包；新计划保存完整文件输入、源版本/对象及 input_digest，确认时重算指纹/验证当前采用和 canonical；活动计划有 SQL 引用状态保护，计划随 schema3 快照恢复 | R：`shots_tests.rs:163,253,666`、`tests/revision_plans/mod.rs`。**没有生成任务快照/执行前校验/任务幂等/文件租约**；即使计划已确认，未来执行仍须复核，不能把计划记录当永久执行授权 |
| 10 | 可配置图像生成服务接口与真实调用 | **未实现** | 没有 Provider Adapter、服务配置/安全凭据、连接探测、上传/提交/轮询/下载、ComfyUI/RunningHub 等调用代码 | 无 G 测试；未验证任何模型服务/凭据可用性。本轮不调用外部生成服务、不付费、不发送素材，无伪生成或自动回退到示例图片 |
| 11 | 生成结果落盘、预览、审核、采用、回滚 | **部分实现** | 共用文件导入/哈希/新版本不覆盖、手动镜头底图导入/预览/审核/历史采用可以复用：`assets.rs:748-960`、`shots.rs:716-868`、`ShotWorkspace.tsx:34-44` | R：`assets_tests.rs:458` 无覆盖发布、`shots_tests.rs:163,253` 历史隔离；B：`shots.spec.ts:47`。没有“生成任务→外部结果→正确项目镜头→新版本”的关联、幂等入库、结果状态/审批记录、原图/新图/差异图、生成修订回滚；现有手动采用不能冒充生成闭环 |
| 12 | 错误反馈、任务日志、路径追踪与恢复 | **部分实现** | Result 错误、GUI alert、项目/资产/镜头 audit_logs、版本相对路径/哈希、元数据快照恢复已实现：`storage.rs:145-153`、`assets.rs:1010-1053,1084`、`ShotWorkspace.tsx:26,40` | R：`storage.rs:479` 审计、`assets_tests.rs:367,667` 失败/恢复；B：`shots.spec.ts:220` 导入/保存/批准失败反馈。计划 ID/创建确认取消审计及计划元数据重开恢复已实现；generation_tasks/checkpoints/外部请求 ID/错误分类/重试次数/生成任务取消恢复/任务日志查询及 UI 仍未实现，计划恢复不等于任务恢复 |

以上源文件简写 `assets.rs`、`shots.rs`、`storage.rs`、SQL 和 Rust 测试均位于 `src-tauri/src/`。

### 已验证能力与未验证集成必须分开

| 明确限定的子能力 | 状态 | 证据 |
| --- | --- | --- |
| 临时目录中的两项目身份、路径隔离、迁移与重开 | 已完成且已验证 | R：`storage.rs:308,339,500` |
| 真实 PNG/JPEG 复制导入、哈希/缩略图、原文件保护和精确版本权威引用 | 已完成且已验证 | R：`assets_tests.rs:74,130,400,458` |
| 已有批准 PNG 蒙版绑定、镜头另存/批准、数据重开保持 | 已完成且已验证 | R：`shots_tests.rs:163,602`；B：`shots.spec.ts:47` |
| 当前采用镜头的参考包解析、去重、完整性与迁移 | 已完成且已验证 | R 三项，见下节；本轮 P 另验证跨进程获取同一批准包 |
| 三工具独立只读 stdio MCP 本地协议与范围保护 | 已完成且已验证 | P 六条真实子进程 + 两条单元；不代表真实客户端连接 |
| 人物替换计划预览的结构化字段、权威/蒙版/文件校验与保留约束 | 已完成且已验证（仅预览） | R 五条，结果 PREVIEW_UNSAVED；未保存、未批准、未生成 |
| 新参考包命令的 Tauri WebView 真实调用 | 已实现但未验证 | `lib.rs:237` 注册/DTO 通过 C；本轮不加无业务必要的 GUI 按钮，没有原生 invoke 验证 |
| 系统原生选择器、窗口交互、真实 SSD/NAS 与断线恢复全流程 | 已实现但未验证（通用路径与接口；不等于有专用硬件保证） | 源码接口存在；现有 R/B 测试不构成 N/硬件证据 |
| 真实模型精准修订 | 未实现 | 无 Provider/任务/模型调用路径；本轮没有 G 验证 |

## 3. 已有共用模块：当前采用镜头参考包（上轮实现，本轮复用）

### 为什么先做这个

MCP 不应让客户端逐个猜路径或自行拼接不同时间点的 get_shot/get_asset/resolve_asset 返回值。最小共用前置能力是：**在一个读事务中确定当前批准采用版本，返回精确输入引用并验证真实文件**。该模块不依赖选定模型或外部凭据，后续 stdio MCP 与修订计划可以直接复用。

上轮仅补这个服务及现有 Tauri 风格的薄适配；本轮在其上增加独立 MCP 只读查询。**NL 解析、计划数据库、任务队列、Provider、结果入库和新 UI 仍未实现**。

### 输入/输出契约

- Rust：`Storage::get_shot_reference_bundle(project_id, shot_id)`。
- Tauri：`get_shot_reference_bundle`，顶层参数为 `{ projectId, shotId }`；只接受真实项目/镜头 UUID，不将短码 S012 当 ID。
- 输出 `ShotReferenceBundle`（`shots.rs:90`）：`schema_version=1`，项目 ID/名称/元数据 revision，镜头 ID/短码/标题，`reference_policy=pinned_adopted_shot_version`，唯一 `source: ShotVersion` 和去重排序的 `files`。
- `source` 包括当前采用版本及状态、底图具体资产版本、画面尺寸、构图说明、对象坐标/角色/层级、绑定属性/资产/版本、蒙版 ID/版本。**不返回其他镜头版本**。
- `files` 按 `(asset_id, asset_version)` 排序去重，保留同资产不同版本；包含底图、绑定资产和蒙版各具体版本的类型/名称/状态、相对路径、实时解析的绝对路径、SHA-256、尺寸、字节数。无图片二进制、Base64、日志或全局资产列表。
- 拒绝：未采用、只有草稿/待审核、离线、错误/跨项目镜头、文件缺失/损坏/符号链接逃逸，或复用现有服务验证出的无效引用/类型/蒙版尺寸及底图方向问题。
- 复用 `get_shot_in`、`verify_shot_version`、`references`、`asset_version` 和既有路径解析。**不以每个资产的最新版本或现时 canonical 覆盖历史镜头的已确认绑定**。
- 镜头批准不等于底图资产已批准：底图资产可能仍为 DRAFT；判断图像是否为采用画面以 `source.status` 和已采用镜头版本为准，不能自动晋升资产状态。

### 明确不保证的内容

- 这是**读时一致性引用包，不是持久化任务快照或文件租约**。`project_revision` 仅为读时令牌；后续建立/执行任务仍需重新校验、显式钉住输入及幂等约束。外部进程可能在读后改文件。
- 返回已绑定来源，不自动选择新的替换资产，不自动生成 preserve/修改计划；没有绑定的属性不会伪造权威来源。
- 复用现有 asset_connection，必要时会初始化/同步本机缓存；不新增业务版本、改变审核/权威状态或写项目业务快照。
- 共用服务最多返回该源版本既有限制下的 32 个对象、每对象 8 个绑定和 1 个蒙版；去重文件理论上最多 289 个。服务本身无 token 预算；本轮 MCP 层已加 64 KiB 工具数据上限，超限明确失败，不静默裁剪或丢弃必要引用。字节预算不是固定 token 预算。
- 尚无锁定属性策略、相邻镜头摘要、任务输出位置，这些依赖后续计划与任务模块；不虚构数据填充完整需求中的参考包字段。

### 上轮新增、当前仍通过的 R 测试

1. `shots_tests.rs:666` `reference_bundle_pins_adopted_inputs_and_relocates_without_business_writes`：全局 canonical 已变/已有更新草稿底图仍返回旧采用输入；两对象共享来源去重，同资产两个绑定版本均保留；哈希/路径/尺寸/状态准确；无历史/无关资产/图像二进制；正常读取不新增 revision/审计/快照、不改镜头与底图源文件；整体迁移、新本机索引恢复后重算路径。
2. `shots_tests.rs:829` `reference_bundle_requires_explicit_adoption_online_storage_and_project_identity`：空镜头、草稿/待审核不自动采用，批准后可读；错误 UUID/跨项目/缺失镜头/离线被拒绝，离线索引保留。
3. `shots_tests.rs:894` `reference_bundle_rejects_damaged_missing_and_symlinked_inputs`：底图、角色、蒙版和缩略图被篡改、蒙版缺失/符号链接均失败；恢复测试文件后可读，镜头业务状态未改变。

这些测试使用真实临时 PNG/SQLite/服务，不调用 MCP 或模型；不包含假生成响应。

## 4. 参考包模块的历史验证记录（本轮最新结果见顶部 MCP 更新）

| 命令/范围 | 结果 |
| --- | --- |
| `npx tsc --noEmit` | 通过 |
| `npx tsc -p tsconfig.tests.json` | 通过 |
| `cargo check --offline --locked --manifest-path src-tauri/Cargo.toml` | 通过，PATH 补 `$HOME/.cargo/bin` |
| `npm run build` | 通过，Vite 42 模块；仅前端构建，不是原生打包 |
| `cargo test --offline --locked --manifest-path src-tauri/Cargo.toml reference_bundle -- --nocapture` | 最终 3/3 通过；首次 2/3，失败是测试将 macOS `/var` 临时路径与 canonical `/private/var` 比较，规范化预期根路径后修正，未改生产解析逻辑 |
| `CARGO_NET_OFFLINE=true npm test -- --quiet` | **42/42 通过**：原 39 项 + 本轮 3 项 |
| `npm run test:ui` | **8/8 通过**；B 测试回归，未给新参考包命令添加模拟实现 |
| `git diff --check` / `git diff --cached --name-only` | 空白检查通过；暂存列表为空，未提交 |
| MCP/原生 GUI/真实生成/SSD/NAS | **本轮未执行**，不得由上述数字推导通过 |

未运行发布/打包、旧 app 启动测试或真实外部服务调用；没有新增依赖、升级版本或改动用户生产项目。全库格式检查在上轮已记录既有差异，本轮未做批量格式化。

## 5. 后续按最小模块推进，不在本轮一次实现

1. **MCP 本轮已完成最小三工具服务及本地协议测试。** 没有新增 SDK，采用现有 serde/标准库的受限实现。真实 Codex/Claude Code 连接和 Tauri 原生整合仍待用户手动配置/授权或后续独立验证；不可擅自安装配置。更广资产查询、可选协议能力应另定最小范围，并重新评估成熟 SDK，不能一次扩张所有工具。
2. 人物替换预览与计划保存/读取/显式确认取消服务已完成。**下一最小模块建议：计划审核 GUI 闭环**，预览→保存→重开计划→用户明确确认/取消，复用现有服务，不重新写业务。NL 理解、MCP 计划工具和真正执行另分模块，不把后端测试当真人审核完成，也不直接加入生成执行或队列。
3. 再做生成任务输入快照/执行前复核、状态与幂等；保存源引用与修改意图，防止新 canonical、重试或迁移导致漂移。
4. 确认可用生成平台后做一个真实 Provider Adapter（连接/上传/提交/查询/结果下载/明确错误），缺配置明确不可执行；不伪造成功。
5. 再做带任务/计划来源的结果校验与新版本入库、三种对比、审核/采用/回滚，随后完善任务取消/恢复与追踪。复用导入/版本保护，不另造绕过项目隔离的文件落盘。

这些是开发顺序，不代表已批准对外发送素材、付费生成、修改客户端配置或执行不可逆操作。

## 6. 其他 V1 缺口、文档冲突与待确认

- 完整需求还包括视觉圣经、分镜组织/关键帧视图、17 节点工作流及内置说明、批量建立修订计划、设置页（存储/MCP/模型/备份）、原图/新图/差异图、完整审核记录。当前仅有部分目录或通用资产类型，**不能据目录存在认定功能已实现**。相应独立 UI/业务模型尚未实现或仅有可复用基础。
- `README.md` 原先声称没有镜头绑定，已做最小说明校正并链接本矩阵。`PROJECT_STATUS.md`、`NEXT_TASK.md`、`USAGE.md`、`DESIGN.md`、`TEST_STATUS.md`、`PLAN.md`、`ARCHITECTURE.md` 中多处仍是 Phase 2 检查点，不能替代本矩阵的当前状态；本轮不大规模重写历史文档。旧 app/DMG 不代表当前工作区。
- 产品名称 LUMA AI STUDIO 与现有 LUMA LAB 的正式统一范围待确认；不影响当前模块，不进行品牌改名或发布准备。
- 首个真实图像服务/工作流、服务地址、支持的参考图与蒙版语义、所需凭据、允许发送的素材范围及费用授权待确认；到实现 Provider 模块时再询问，不为本轮参考解析索取凭据。
- 严格保留非目标像素应如何合成、差异阈值与人工审核标准尚未落实；不能承诺任一模型“其他内容 100% 不变”。
- MCP 范围已明确为启动时显式 workspace + 注册项目 UUID 白名单，默认无授权，无任意打开路径和写工具。更改授权必须修改启动配置并重启；未来写操作审批策略尚未实现，不安装客户端配置。
- 现有新蒙版审核快捷入口问题、异步竞态、复杂画布边界拖动，以及真实原生窗口/SSD/NAS验证仍留在后续开发队列；**不再把发布/打包或最终验收作为当前下一步**。

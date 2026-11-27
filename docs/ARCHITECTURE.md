# 架构与 Phase 2 数据模型

## 服务边界

React/TypeScript → Tauri commands → Rust `Storage` Application Service → 本机 SQLite + 项目目录。

- `storage.rs`：项目身份、注册索引、根路径解析和迁移。
- `assets.rs`：资产导入、审核、权威绑定、具体版本校验、缩略图和快照恢复，不依赖窗口。
- `lib.rs`：只做命令参数与 blocking worker 调度；GUI 和未来 MCP 必须共用上述服务，不能另写 SQL 业务逻辑。
- `assets_schema.sql`：每项目工作库 schema 1；旧 `schema.sql` 是本机项目注册库 schema 1。两者独立，不把阶段编号当 schema 版本。
- 当前没有 MCP 或生成服务执行路径。

命令：原有 `list_projects/create_project/open_project/reveal_project`，以及 `list_assets/get_asset/import_asset/set_asset_status/set_canonical_asset/resolve_asset/asset_preview/reveal_asset`。Tauri 参数用 camelCase，服务 DTO 使用 snake_case。

## 品牌与界面

品牌名称、Logo 与展示版本从 `src/brand.ts` 配置。界面 SVG 位于 `src/assets/luma-logo.svg`，保留原稿颜色和比例，以独立本地资源打包（`?url&no-inline`）。CSS 令牌在 `src/style.css`，资产布局在 `src/assets.css`，设计规范见 DESIGN.md。

原生窗口/安装包在 `src-tauri/tauri.conf.json`，Rust 包在 Cargo.toml；0.2.0 的 identifier 仍为 `studio.lumalab.desktop`。Dock/安装包图标从 `src-tauri/icons/source.svg` 生成，同样采用用户金色图形。正式改名需同步这些入口，不应只改界面标题。

CSP 仅给 `img-src` 增加 `data:`，用于服务返回的有界 JPEG 缩略图。没有全盘 asset protocol、任意文件读取命令或远端图片源。未来 MCP 不默认返回图像二进制。

## 存储布局

本机 `app_data_dir()`：

```text
workspace.sqlite3                      # 项目位置索引及项目审计
project-workspaces/<project_id>.sqlite3 # 每项目资产、设置、关系、资产审计
```

macOS 对应用户 Library/Application Support/studio.lumalab.desktop。SQLite 使用 WAL、外键与 busy timeout，仅单机工作，不放 NAS 上共享写入。

用户通过原生选择器选择项目父目录。项目包包含 `.lumalab/project.json`、标准影视目录和下列 Phase 2 数据：

```text
.lumalab/metadata/assets/snapshot-<20位revision>-<uuid>.json
02_Assets/<分类>/<asset_id>/V001-<uuid>.png
02_Assets/<分类>/<asset_id>/V001-<uuid>.thumb.jpg
```

文件名由程序 UUID 与版本产生，不使用资产名称拼接路径。原图保持输入字节；缩略图最长边 320px。Environment、ShotImage、Keyframe、Mask 等分类目录按首次导入创建。

项目清单保留可移植身份/设置，不存原 Mac 绝对路径。资产版本只保存项目相对路径；`storage_locations.root` 是本机位置缓存，不进入恢复快照。所有解析都需要 project_id + asset_id + 具体 version。

## 关系模型

### 本机项目索引 schema 1

| 表 | 关键约束 | 用途 |
| --- | --- | --- |
| schema_migrations | version PK | 索引迁移 |
| projects | project_id PK；root UNIQUE；manifest JSON CHECK | 身份与位置缓存 |
| audit_logs | project_id FK projects，DELETE RESTRICT | 创建/打开日志 |

### 每项目工作库 schema 1

| 表 | 主键与关系 | 用途 |
| --- | --- | --- |
| schema_migrations | version PK | 工作库迁移 |
| project_meta | project_id PK；revision >= 0 | 资产快照修订号 |
| project_settings | project_id PK/FK project_meta | 已类型校验的项目设置 JSON |
| storage_locations | project_id PK/FK project_meta | 当前本机根路径 |
| assets | PK(project_id, asset_id)；project_id FK；类型 CHECK | 资产身份、名称、描述 |
| asset_versions | PK(project_id, asset_id, version)；复合 FK assets | 原图/缩略图路径与哈希、尺寸、状态 |
| canonical_bindings | PK(project_id, asset_id, attribute)；复合 FK asset_versions | 属性权威版本 |
| audit_logs | id PK；project_id FK | 导入、状态与权威操作审计 |

asset_versions 的路径、缩略图路径、文件哈希在同项目内各自唯一；版本范围 1–100；状态与尺寸/字节数有 CHECK；删除默认 RESTRICT。触发器拒绝将未批准版本设为权威、修改锁定状态、归档已绑定的权威版本。

核心业务持久化在关系数据库。JSON 快照只用于可迁移恢复，导入时也必须通过关系约束和验证，不是另一套绕过服务的业务存储。

## 写入与恢复协议

1. 校验项目身份、分类、名称、输入格式及目录边界，以 Immediate 事务串行本机项目写入。
2. 源图片必须为普通 PNG/JPEG。复制到独占临时文件，流式 SHA-256、sync、再次读取比对，检测源长度/mtime 变化。
3. 用系统 sips 校验真实格式/尺寸，解码生成 JPEG 缩略图并校验哈希。原文件不变。
4. 在再次检查项目和目录边界后，用 macOS `RENAME_EXCL` 发布原图与缩略图，绝不覆盖既有正式文件。底层文件系统不支持时明确失败。
5. 写入资产/版本/审计关系，在项目内独占追加完整快照。快照携带 schema、project_id、revision、设置、资产、版本、权威绑定、审计及 payload SHA-256。
6. 快照持久化成功后提交本机数据库。快照之前失败，数据库事务回滚；已发布的孤立正式文件保留。只尝试清理该次操作自己的未发布临时文件。
7. 若快照已持久化但本机提交失败/进程崩溃，下一次读取发现快照 revision 领先后自动恢复，因此调用方收到错误也不能自行覆盖文件或假设磁盘没有变化。重试相同源文件按哈希去重，不重复入库。
8. 新本机数据库或重新定位后，验证最新快照的 SHA-256、项目身份、版本/状态/权威约束、每个原图和缩略图的真实哈希与项目边界，再在事务中恢复。
9. 最新快照损坏、落后于本机、素材缺失/被篡改时明确拒绝，不降级到旧快照或清空本机缓存。恢复成功后的正常读取不重复进行整库原图校验；单版本使用和审核仍校验具体文件。

每次资产连接会检查有界最新元数据快照；完整追加快照有存储增长和解析成本，恢复新库需要全量验证文件。当前限制：256 MiB/一亿像素图片、10000 资产、每资产100版本、16 MiB 单快照、100000 审计、10000 历史快照。无自动清理策略。

## 权威与版本规则

- `DRAFT → REVIEW → APPROVED → LOCKED`，驳回允许 `REVIEW → DRAFT`。
- 非锁定且没有被权威绑定的版本可显式 `ARCHIVED`；无直接解锁或反归档。
- 锁定不自动设置权威；权威操作单独明确执行，只能引用 APPROVED/LOCKED。
- 新版本始终 DRAFT，已有版本、文件和 canonical 绑定不改变。
- 属性支持 identity、face、hair、costume、shape、architecture、environment、reference；具体镜头对象如何组合这些权威来源属于 Phase 3。
- 审核、批准、锁定、驳回、归档、权威设置均在事务内校验所选版本的原图和缩略图，不能通过改状态掩盖外部损坏。

## 查询、离线与路径边界

- 列表用 SQL COUNT/LIMIT/OFFSET，只装载当前页；单资产按 project_id + asset_id 查询，不先装载整库。默认24、最大100项。Unicode 小写函数 + instr 保持普通子串语义，`%`/`_`/反斜杠不变成通配符。
- 离线保留本机 project/asset 索引；GUI 可只读查看缓存，禁止文件预览、导入、状态修改、解析和 Finder 定位。断线不当成删除。
- 只读 resolve 拒绝绝对路径、空串、`..`、符号链接逃逸及进入其他嵌套项目。
- Phase 2 写入/读取目录逐级拒绝符号链接、非目录和嵌套项目标记，在创建子目录或临时文件前停止。工作库文件与快照也拒绝符号链接。
- 这是应用服务边界，不是操作系统级全盘沙箱；尚不承诺防住不可信本机进程实时替换目录的所有竞态。

## 后续模型

Phase 3：shots、shot_objects、shot_asset_bindings、shot_versions、masks、visual_bibles 与受影响镜头查询；Phase 4：revision_plans/results、review_records；Phase 5：独立 MCP；Phase 6：generation_tasks、workflow_stages、checkpoints。后续恢复快照/迁移必须扩展为覆盖已存在关系的统一协议，不能直接沿用资产表清空重建去破坏镜头外键。

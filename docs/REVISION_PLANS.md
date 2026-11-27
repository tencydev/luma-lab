# 人物替换修订计划：预览、保存与确认

现有未保存预览，以及**关系化保存、读取、显式确认/取消与迁移恢复服务**。预览依旧返回 PREVIEW_UNSAVED；只有另行调用保存才创建 DRAFT，确认接口成功才创建 CONFIRMED 记录。**没有真实审核 UI、生成任务或结果图，也没有证明真人已操作确认**；confirmed_by 是调用方自报标记，不是认证身份。整个 V1 和精准图像替换仍未完成。

## 已有接口

- Rust：`Storage::prepare_revision_plan(RevisionPlanRequest)`，定义于 `src-tauri/src/revisions.rs`。
- Tauri：`prepare_revision_plan`，顶层参数为 `{ request: ... }`。内部字段保持 snake_case。
- 当前只读 MCP **仍是三个工具**；没有暴露这个接口，也没有新增写工具。
- 没有新 UI。Rust 服务经过真实文件/SQLite 测试；Tauri 薄适配仅通过编译，原生 WebView 调用未验证。

请求结构示意（必须替换成实际 UUID 和版本，不能直接执行占位符）：

```json
{
  "project_id": "PROJECT_UUID",
  "shot_id": "SHOT_UUID",
  "source_version": 2,
  "operation": "replace_character",
  "target_object_id": "OBJECT_UUID",
  "replacement_asset_id": "CHARACTER_ASSET_UUID",
  "replacement_asset_version": 1,
  "allowed_changes": ["identity", "face"],
  "instruction": "将目标人物的身份与面部参考替换为所选人物；其他属性和画面保持。"
}
```

`allowed_changes` 只能是 identity/face/hair 的非重复子集，1–3 项且必须包含 identity。仅发型修改或背景替换不是当前操作，明确拒绝而不是猜测。示例中的替换版本必须同时是 identity 和 face 的当前明确 canonical；只有 identity 权威时，应由用户/客户端明确只选择 identity，不能自动降级或选另一版本。

## 校验与输出

1. 四个 ID 必须为 UUID；源镜头与替换资产版本均需明确为 1–100。修改意见非空、最多 4096 UTF-8 字节，允许换行/制表，不允许其他控制字符。拒绝多余字段、未知 operation/属性、调用方指定 status/preserve/output_path。
2. 源镜头必须已批准采用，且 current_version 必须等于调用方显式 source_version；有更高版本草稿时不会跟随，采用版本变化时明确要求重读并确认。
3. 目标必须实际属于该源版本，是有 identity 绑定的 character 对象。必须使用该目标已绑定的整帧 PNG 蒙版；不把矩形伪装成像素蒙版，不借用其他对象的蒙版，不从名称推测人物。
4. 替换资产必须同项目、Character、指定版本存在且 APPROVED/LOCKED。每个允许变化的属性都必须将该具体版本列为当前 canonical；不使用最新草稿，不回退到其他权威版本。原镜头历史绑定则保持其已确认版本，不因全局 canonical 变化重写。
5. 使用现有 `verify_version` 和镜头参考包校验真实底图/所有源绑定/蒙版/缩略图，以及替换原图/缩略图。路径边界、哈希、大小和已有蒙版格式/帧尺寸/方向约束均复用，不引入第二套业务。
6. 从同一个项目数据库读事务解析源镜头和替换 canonical，避免拼接两个读取时点的元数据。为此只将既有参考包实现提取为内部 `shot_reference_bundle_in`；原公开方法和 MCP 返回契约不变。文件本身仍未加租约。
7. 返回 `PreparedRevisionPlan`：`schema_version=1`、`status=PREVIEW_UNSAVED`、`requires_human_confirmation=true`，原请求、已校验源引用包、替换文件的明确版本/路径/哈希/尺寸/状态、`proposed_target`、保留约束和警告。**没有 plan_id、批准记录、执行状态或输出文件路径**。

`proposed_target` 只是新绑定的预览：复制原目标后，仅将 allowed_changes 对应绑定指向所选替换版本，按属性排序；对象 ID/名称/角色、归一化区域、层级、蒙版和其他绑定不变。原镜头、全局权威和原始文件均不改动；完全没有绑定变化的空操作被拒绝。

保留约束包含构图、摄影机、光照、背景、其他对象、目标姿态/位置、原区域/蒙版及非目标像素；列出其他对象 ID 和目标保持的绑定。**这些是后续执行应遵守的要求，不是已经实现或验证的图像结果保证。**

## 计划保存、读取、确认和取消

服务位于 `src-tauri/src/revision_store.rs`，通过同一个 `Storage` 和现有 `mutate_asset` 事务/快照协议实现；没有另一套 JSON 业务存储。Tauri 对应接口已编译注册，尚未通过原生 WebView 实际调用：

| Tauri 命令 | 顶层参数 | 含义 |
| --- | --- | --- |
| `create_revision_plan` | `{ planId, request }` | 调用方预先生成并保持稳定的 UUID；重新运行预览校验，保存不可变请求与输入指纹，状态 DRAFT |
| `get_revision_plan` | `{ projectId, planId }` | 读取保存记录，不要求该历史计划仍符合现时 canonical；离线可看缓存 |
| `list_revision_plans` | `{ projectId, offset?, limit? }` | 项目隔离的分页，默认24、最大100，不加载全部计划到客户端 |
| `confirm_revision_plan` | `{ confirmation }` | confirmation 内部 snake_case：project_id、plan_id、expected_digest、confirmed_by |
| `cancel_revision_plan` | `{ projectId, planId }` | 取消草稿或已确认计划，保留全部历史输入及已有确认记录 |

状态仅允许 `DRAFT → CONFIRMED/CANCELLED`、`CONFIRMED → CANCELLED`。没有计划原地编辑/删除或取消后恢复；修改意见/输入需要新 plan_id。相同 ID 再次创建会明确失败，要求读取原记录，不能覆盖；这用于处理提交结果不确定后的安全重读，不是“所有重试自动成功”。

保存与确认都在现有项目 Immediate 写事务中复用 `prepare_revision_plan_in`：复核源仍为当前采用版本、替换版本的各属性 canonical、全部原图/蒙版及缩略图。确认还须匹配客户端读取的 expected_digest，且重新计算的输入与保存值完全一致。失败保持原状态、无确认时间或审计/快照变化。不可通过确认参数改请求、挑新草稿或静默刷新输入。

`input_digest` 为 policy_version=1 的 SHA-256，绑定规范排序后的请求、源底图/尺寸/构图/对象及全部明确文件版本/哈希/尺寸/相对路径。不包含绝对路径、可变化的全局 project_revision、资产显示名称或 APPROVED→LOCKED 状态变化；无关资产新增不会使计划失效。文件输入去重且包括替换来源；审批不是文件租约，生成执行仍需重新校验。

确认后只记录时间/confirmed_by 和审计，不改变镜头采用版本、资产权威或图片。`confirmed_by` 必须非空、无控制字符、≤120字节，**没有验证其对应真人身份或 UI 操作**。

### 关系与恢复

项目工作库和新写项目快照升级为 **schema 3**，不是产品发行版本升级：

- `revision_plans`：项目/计划复合主键；外键钉住源镜头版本的目标对象、替换资产的具体版本；不可变请求/指纹与 DRAFT/CONFIRMED/CANCELLED 状态及时间记录。
- `revision_plan_attributes`：允许改变的属性，一项一行、复合外键/唯一键。
- `revision_plan_inputs`：去重文件版本、相对路径、哈希、尺寸/字节数，外键指向真实 asset_versions。
- SQL 保护计划字段/输入更新和非法状态转换；活动计划阻止源镜头或替换版本被归档。取消后可按既有规则归档，仍不能删除外键引用的历史版本。
- 创建、确认、取消均写统一 audit_logs 和包含资产/镜头/计划的追加快照；素材不复制、不覆盖，不生成新镜头版本。
- 新本机索引/整体迁移恢复时先检查计划的项目/对象/版本/状态/完整输入指纹，再先清理计划引用、后恢复资产/镜头/计划。计划只存相对路径；后续需要预览/解析时从新项目位置计算绝对路径。
- 兼容读取旧 schema 1/2 快照（新增字段默认空并省略序列化，旧校验不变）。已有计划的缓存拒绝用缺计划的旧格式快照覆盖。当前状态/全局 canonical 变化不破坏历史计划恢复；它们在**新的确认动作**时验证，不在历史读取时静默改写。
- 恢复时快照损坏/计划指纹不符、schema 超前、素材缺失等明确拒绝，不清空业务缓存或回退旧快照。快照发布失败回滚本机事务；快照发布后数据库提交不确定仍沿用已有恢复协议，调用者应使用原 plan_id 重读。
- 每项目最多1000份计划，仍受16MiB统一快照上限；没有自动删除/垃圾回收。旧二进制不能读新格式，不应以旧包操作升级后的项目；本轮仅使用测试临时项目验证，未迁移用户生产项目。

## 明确尚未实现

- 修改意见原文保留，但**没有自然语言语义解析**。服务校验结构化字段，不能识别原文是否与 allowed_changes 矛盾；需要客户端规划和后续人工确认。
- 已有保存/读取/显式确认/取消服务，但没有真正的人工审核 UI、人员身份认证、MCP 计划接口、生成任务或外部请求。服务测试中的确认标记不是真人操作验收。
- 蒙版只核验引用、完整性和已有尺寸/格式约束，不自动判断黑白/透明像素是否真的覆盖目标。需要人工检查。
- 没有模型服务、支付或素材上传，没有修改区域保证、像素合成或差异审核。
- 预览的 project_revision/哈希不是任务快照或文件锁；保存和确认现已重新校验，未来执行仍需再次校验。进程退出后未保存预览不会恢复；保存的计划记录可以恢复，但 CONFIRMED 历史记录不证明其输入当前仍可执行。
- 本轮不扩大现有 MCP 只读工具范围，不自动修改 Codex/Claude 配置，也不声称真实客户端或原生 GUI 已使用计划预览。

预览/查询不新增业务记录，但 Storage 可能维护本机缓存；保存/确认/取消则是明确的业务写操作，会增加审计与快照。当前 MCP 未暴露这些写操作；均不等于操作系统沙箱或数据库文件字节只读。

## 验证证据

`src-tauri/tests/revision_preview.rs` 五条测试使用真实临时项目、PNG、Storage 和 SQLite，不使用模型响应或 IPC mock：

- 只变明确身份/面部/发型绑定，服装及未选属性、其他对象、原图与蒙版保持；允许锁定权威版本，忽略最新草稿和原来源 canonical 的后续变更；相同输入预览一致。
- 过期源版本、错误/跨项目资产、草稿、已批准但非各属性 canonical 的替换版本、缺失版本、采用版本后续变化都拒绝。
- 错误对象/背景/无身份/目标未绑定蒙版拒绝；不借用其他对象蒙版；空操作拒绝。
- 未支持操作、重复或冲突字段、非法 ID/路径/版本/修改意见拒绝；错误请求不写业务数据。
- 底图、原绑定、场景、蒙版、替换原图/缩略图损坏，以及替换文件丢失/符号链接与离线均拒绝；镜头缓存保留。

成功/错误预览检查项目文件树哈希、源镜头、快照、业务 revision 和审计计数不变。原有 6 条真实 MCP 子进程回归再次通过，证明参考包内部提取没有改变外部协议及三个工具的契约。

本轮最终：`cargo check --all-targets`、前端 TypeScript/构建通过；44 单元 + 6 MCP 集成 + 11 修订集成（5 预览 + 6 持久化，总 61）通过；原有隔离 IPC UI 8/8。新测试位于 `src-tauri/tests/revision_plans/mod.rs`，复用预览测试夹具，覆盖保存/确认/取消、重开迁移与后续资产写入、状态/指纹/引用保护、确认前变更、源文件损坏、快照发布失败回滚、schema2升级、异常/旧快照拒绝及离线隔离。Tauri 原生调用、真实人工审核和客户端接入未验证。

## 下一最小模块

下一最小模块建议接入真实项目数据的计划审核 GUI：选定源对象/替换权威 → 预览 → 保存草稿 → 重新打开计划 → 用户明确确认或取消，并补相应交互回归。此后再推进任务输入快照、执行前复核及 Provider，不把 CONFIRMED 直接当执行授权或生成成功；MCP 写操作继续单独设计权限和确认边界。

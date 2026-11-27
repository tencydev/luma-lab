# 真实测试记录

## 2026-11-10 · 0.2.0 界面重设计与 Phase 2

### 本轮实际验证

| 检查 | 实际结果 |
| --- | --- |
| TypeScript/Vite 生产构建 | 通过，36 模块；测试夹具不在生产入口 |
| 测试 TypeScript 检查 + `npm run test:ui` | **5/5 通过**，真实 Chrome + 独立 IPC mock |
| `CARGO_NET_OFFLINE=true npm test` | **28/28 通过**，锁定依赖，真实文件/SQLite/sips |
| `cargo check --offline` | 通过，Cargo/npm/Tauri 版本同步 0.2.0 |
| cargo fmt check / Git diff whitespace check | 通过 |
| app/DMG release build | 通过，app 约12.74 MiB，DMG约3.98 MiB |
| `npm run test:smoke:macos` | 通过，真实打包应用隔离 HOME 启动5秒，项目注册库 schema1、项目0项 |
| `hdiutil verify` | 0.2.0 DMG 校验和 VALID |
| 签名检查 | ad-hoc，TeamIdentifier未设置；没有 Developer ID/公证 |

当前产物：`src-tauri/target/release/bundle/macos/LUMA LAB.app`、`src-tauri/target/release/bundle/dmg/LUMA LAB_0.2.0_aarch64.dmg`。

DMG SHA-256：`9f4711e8b8eae0db40c4e353100b28e59bb90caff7265b7ee2af261c794ad0cc`。

### Phase 2 新增17项 Rust 回归

均在真实临时目录执行，不使用用户工程或未知外置卷；原 Phase 1 的11项继续通过。

1. 真实 PNG 复制、原文件不变、哈希/尺寸/缩略图、分页及重复导入拒绝。
2. 显式审核/批准/锁定、新版本不覆盖、canonical始终钉旧版本、草稿不得自动权威。
3. 跨项目 ID、错误版本、非法图片、分类与文件输入拒绝。
4. 整体迁移、新本机注册库恢复版本和属性权威来源。
5. metadata/素材目录的符号链接写入拒绝。
6. 原图、缩略图被篡改时解析拒绝，索引仍保留。
7. 本机工作库缺失时，坏快照/外项目快照拒绝。
8. 恢复时快照或素材符号链接拒绝。
9. 快照失败回滚状态，正式素材保留而非误删。
10. 真实 JPEG 导入，以及恢复路径校验。
11. 本机工作库符号链接拒绝。
12. 原子发布遇到已存在文件，原内容不变。
13. SQL分页、单资产和预览不装载损坏的无关版本；Unicode与通配字符按字面搜索。
14. 被篡改原图/缩略图不能审核、批准、锁定、设权威、归档或驳回，无审计/快照副作用。
15. 分类目录中嵌套项目边界在创建子目录/临时文件前拒绝，嵌套项目树不变。
16. 嵌套项目 metadata 阻止发布和恢复，无目录副作用。
17. 快照领先本机缓存时恢复，不重复导入。

### 浏览器、设计和资源

- 项目中心空态、Logo加载、品牌按钮色、弹窗初始焦点/Escape、项目搜索/筛选恢复/创建调用。
- 资产审核、批准、锁定、具体版本canonical；导入V002草稿后V001权威绑定不漂移；Finder/校验调用使用明确版本。
- 离线缓存可读，导入/审核/权威/预览等文件操作禁用。
- 资产搜索与类型筛选。
- 1280×840和920×640无横向溢出；项目中心与资产库截图已读取检查，检查器内部滚动。
- 主要文本对比度均实际计算超过4.5:1；具体数值见 DESIGN.md。SVG为独立本地资源，测试数据未写入生产项目。应用PNG/ICNS也由金色原稿重新生成并查看。
- 首轮浏览器测试发现原生dialog打开后焦点落到关闭按钮，而非项目名称；修复后全部通过。服务复核追加分页、完整性和嵌套写入边界补强，最终主线程独立复跑28/28。

### 本轮未验证 / 未执行

- **原生 Tauri WebView 全流程、原生文件选择器、Finder/Dock真实交互**：浏览器mock不替代它们。没有擅自开启辅助功能或录屏权限。
- Finder从DMG安装、其他Mac启动/Gatekeeper、Developer ID签名与Apple公证。
- 外置SSD/NAS物理断线、重连及目标文件系统的RENAME_EXCL支持。没有可安全写入的授权测试目录，未触碰未知卷。
- npm audit未在本轮重新执行，不沿用历史0漏洞结论。
- 镜头、图像修订、真实AI生成、MCP及后台生成任务恢复属于后续阶段。

当前容量和安全限制以 PROJECT_STATUS.md / ARCHITECTURE.md 为准。下方为历史记录，不应把旧安装包哈希用于0.2.0。

## 2026-11-10 · 左上角 Logo 补丁

- 使用用户提供的 SVG，原稿保留在项目根目录；界面资源位于 `src/assets/luma-logo.svg`，图形内容与原稿去除首尾空白后完全一致。
- 前端 TypeScript/Vite 构建通过，33 模块；输出独立 SVG 文件，编译后的界面引用该文件，没有放宽 CSP 或改用 data URL。
- 原稿金色 `#ffbd29` 与侧栏背景 `#17181c` 的计算对比度为 10.61:1；使用等比适配，不修改图形。仅为资源与颜色校验，未进行屏幕截图视觉验收。
- macOS app/DMG 已重新构建成功；隔离 HOME 的真实应用启动冒烟及 DMG 完整性校验通过。
- 更新后的 DMG SHA-256：`de04ff39b5cf03c463a7e2662f48d717e12e1d86075d838f2ff2352e786ab030`。
- 本次未修改 Rust 业务代码，未重新运行 Rust 测试；Phase 1 的 11/11 记录见下方。
- Dock/安装包图标没有替换。真实 GUI 显示、Finder 安装及签名公证的未验证状态不变；该次补丁未单独提交，后续统一纳入0.2.0阶段提交。

## 2026-11-10 · Phase 1 复核与补强

### 环境

- macOS 26.5.2，Darwin arm64 / Apple Silicon。
- Node.js v22.23.4，npm 10.9.9。
- rustc 1.99.1，cargo 1.99.1，stable-aarch64-apple-darwin，rustfmt 已安装。
- Xcode Command Line Tools 位于 `/Library/Developer/CommandLineTools`。
- FFmpeg 8.1 已存在，Phase 1 运行时不依赖它。
- Rust 已安装于用户级 `.cargo/bin`；本终端 PATH 原先不含该目录，测试和打包命令显式补充 PATH，没有重新安装工具链或更改用户 shell。

### 已通过

| 验证 | 实际结果 |
| --- | --- |
| `npm run build` | TypeScript 检查及 Vite 生产构建通过，32 模块 |
| `CARGO_NET_OFFLINE=true npm test` | 锁定依赖，11 passed，0 failed |
| `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | 通过 |
| `CARGO_NET_OFFLINE=true npm run tauri -- build --ci -- --locked` | release 编译通过，生成 app 和 DMG，退出码 0 |
| `npm run test:smoke:macos` | 真实打包应用存活 5 秒；隔离 HOME 中创建 schema 1 数据库，项目数 0；停止测试进程后验证通过 |
| `hdiutil verify` | DMG 校验和 VALID |

Phase 1 提交 `15b3b7c` 对应的安装包（后续 Logo 补丁前，校验值为该次构建记录）：

- `src-tauri/target/release/bundle/macos/LUMA LAB.app`，约 12.12 MiB。
- `src-tauri/target/release/bundle/dmg/LUMA LAB_0.1.0_aarch64.dmg`，约 3.77 MiB。
- DMG SHA-256：`b03dc5a770676a5d9ffb768fc4a4e32b879edf5bf1589b4e3f7e3499ebec0609`。
- `codesign -dv` 实际结果为 `Signature=adhoc`、`TeamIdentifier=not set`，不是 Developer ID 签名，也没有完成 Apple 公证。

11 个 Rust 测试使用真实临时目录、真实项目清单及 SQLite，不是内存假数据：

1. `invalid_settings_and_names_do_not_create_directories`：非法设置和名称无目录、索引副作用。
2. `corrupt_manifest_does_not_erase_cached_project`：损坏清单不删除缓存项目关联。
3. `rejects_duplicate_id_at_live_location`：同 ID 活跃副本被拒绝。
4. `rejects_symlink_escape_and_keeps_offline_index`：外部符号链接解析被拒绝，离线保留索引。
5. `imports_project_on_fresh_local_registry`：新的本地数据库从项目清单恢复身份及设置。
6. `isolated_projects_reopen_and_migrate`：不同父目录独立创建，拒绝同名覆盖、路径穿越及错误迁移 ID，整体移动后恢复解析。
7. `rejects_empty_and_cross_project_paths`：拒绝空串、当前目录、绝对路径、兄弟项目和指向其他项目的符号链接。
8. `nested_projects_require_their_own_id`：外层项目 ID 不能用于解析嵌套项目的素材及清单；内层项目自身 ID 可以正常解析。
9. `relocates_when_old_location_belongs_to_another_project`：原路径已被不同项目占用时，原项目仍可迁移至新根目录。
10. `rejects_invalid_manifests_without_registering_projects`：超大、缺字段、不支持版本及非普通清单被拒绝，不登记新索引。
11. `audit_distinguishes_creation_and_opening`：创建与打开有不同成功审计，错误 ID 校验不写成功记录。

### 执行中发现的问题

- 现有 6 个测试在改动前全部通过；新增测试首先复现 3 个失败：空相对路径被接受、原路径复用导致错误拒绝迁移、创建被记为打开。修复后最终 11/11 通过。
- 首轮临时启动探针在应用运行中用 Python 只读 URI 打开 SQLite 时返回 `unable to open database file`；原因未确认，不认定为应用崩溃。最终保留的 Node 脚本在停止自己的应用进程后使用系统 sqlite3 检查隔离库，实际通过。运行中只读访问不在已通过项中。

### 未验证 / 未执行

- GUI 自动点击及截图：`System Events` 返回辅助功能自动化未启用；未修改系统授权。原生选择器、搜索、重开、Finder 定位的实际窗口交互尚未自动化验收。启动冒烟不等同于 GUI 验收。
- 通过 Finder 从 DMG 安装、双击启动，及其他 Mac 上的 Gatekeeper 行为。
- 开发者签名与 Apple 公证。
- 真实外置 SSD、NAS 的创建、拔盘、断线和重连：未提供安全可写的测试目录；没有写入用途未知的卷。两个本地临时目录不能替代这类测试。
- 本次未重新运行 npm audit；不得将历史审计结果当作本次检查结果。
- 资产、镜头、修订、生成、MCP 与任务恢复属于 Phase 2–7；未连接模型服务，无实际 AI 生成测试。

## 当前已知限制

- 0.1.0 为 Phase 1，不是完整 V1.0。
- 项目封面、重命名、归档、索引移除、进度统计未实现。
- 仅一种标准目录模板；画幅和分辨率独立保存。
- 创建中断可能留下部分目录，程序保留并报错，不自动清理。清单完整时可重新打开。
- 15 秒轮询及窗口焦点刷新用于离线检测，底层 macOS 挂载调用仍可能超时；磁盘命令运行于 blocking worker，不同步阻塞窗口主线程。
- 同 ID 的整体副本与原位置同时在线时拒绝导入；不会把副本自动转为新项目。
- 本地索引与项目清单仅为 Phase 1 元数据；项目工作库和可恢复快照在 Phase 2 实现。
- 路径校验是应用服务边界，不是完整操作系统沙箱；不承诺防住不可信本机进程并发替换文件路径，后续写入服务须单独处理。

## 历史记录 · 2026-11-09

原底座曾记录前端构建通过、Rust 6/6、cargo fmt 及官方 npm registry audit 0 vulnerabilities。首轮迁移测试曾因 `/var` 与 `/private/var` 别名比较失败，统一规范化后通过。上述为历史记录，本次执行结果以上方 2026-11-10 部分为准。

# LUMA LAB

**Asset-Driven AI Creative Workspace** · 资产驱动式 AI 影视创作与精准修订工作台

> Every revision starts from the right assets.

[下载 macOS 安装包（Apple Silicon）](https://github.com/tencydev/luma-lab/releases/download/v0.2.0/LUMA-LAB_0.2.0_aarch64.dmg) · [界面截图与功能](docs/SHOWCASE.md) · [版本说明](https://github.com/tencydev/luma-lab/releases/tag/v0.2.0)

LUMA LAB 是一个面向 macOS 的桌面创作工作台。当前开发版本基于 **0.2.0**，包含项目管理、权威资产库、镜头编辑基础、只读 MCP 查询和人物替换计划服务。开发进度见 [V1 功能矩阵](V1_FEATURE_MATRIX.md)。品牌名称与 Logo 在 `src/brand.ts` 中配置。

[![LUMA LAB 项目中心截图，点击查看完整界面展示](docs/screenshots/project-center.png)](docs/SHOWCASE.md)

## 当前可用

- 真实项目创建/重开、原生目录选择、SQLite 索引、多项目隔离、离线保留、重新定位及 Finder 定位。
- PNG/JPEG 复制导入、流式 SHA-256、真实缩略图、资产分类、搜索与分页。
- 草稿 → 审核 → 批准 → 锁定，显式属性级权威绑定；新版本不覆盖原文件、历史或自动替换权威版本。
- 版本选择、原文件校验、锁定保护、导入去重、独立项目资产工作库。
- 可迁移元数据快照、新本机索引/项目移动后的恢复及文件哈希验证。

项目、资产和镜头基础管理不需要 AI API 凭据。当前工作区已实现镜头底图、手动区域、明确版本资产/PNG 蒙版绑定、另存与审核采用，以及共用 Rust `get_shot_reference_bundle` 服务；已有 Rust 和隔离 IPC 回归，不等于真实 Tauri GUI 全流程验收。另有独立只读 stdio MCP 服务 `luma-mcp`，三个工具的本地子进程协议测试已通过；[手动配置与限制](docs/MCP.md)。**Codex/Claude Code 真实连接与 Tauri 原生 MCP 整合尚未验证。** 已增加共用 Rust/Tauri 的[人物替换计划预览、保存与确认服务](docs/REVISION_PLANS.md)：预览未保存，保存后为 DRAFT，显式复核确认后为 CONFIRMED；支持取消、重开和迁移恢复，未向 MCP 暴露。真实人工审核 UI、人员认证、图像修订、真实 AI 生成与后台任务仍未实现；不以后端确认测试或资产管理冒充真人审批、任务执行或生成能力。

## 开发环境

macOS Apple Silicon、Node.js 22、Rust stable、Xcode Command Line Tools。图片处理使用 macOS 自带 `sips`，不要求安装 FFmpeg/Python。

```sh
export PATH="$HOME/.cargo/bin:$PATH"  # rustup 已安装但 cargo 不在 PATH 时
npm ci
npm run tauri dev
```

构建桌面应用及安装包：

```sh
npm run tauri -- build --ci -- --locked
```

输出：

```text
src-tauri/target/release/bundle/macos/LUMA LAB.app
src-tauri/target/release/bundle/dmg/LUMA LAB_0.2.0_aarch64.dmg
```

打包应用不要求最终用户安装 Node/Rust。开发构建仅 ad-hoc 签名，尚未 Developer ID 签名/Apple 公证，Finder 安装和其他 Mac 的 Gatekeeper 仍待人工验收。

## 验证

```sh
npm run build
npm test
npm run test:ui
npm run test:smoke:macos  # 先构建 app；隔离 HOME 的原生启动检查
```

依赖已缓存时可设置 `CARGO_NET_OFFLINE=true`。浏览器测试使用本机 Google Chrome，或由 `CHROME_PATH` 指定可执行文件；它使用独立测试 IPC 夹具，不替代真实 Tauri 交互测试。正式界面不包含测试数据。

## 文档

- [完整产品任务书](docs/REQUIREMENTS.md)
- [Phase 1–7 计划](docs/PLAN.md)
- [当前检查点](docs/PROJECT_STATUS.md)
- [架构、数据模型与恢复协议](docs/ARCHITECTURE.md)
- [金色品牌与界面规范](docs/DESIGN.md)
- [操作手册](docs/USAGE.md)
- [真实测试与未验证项](docs/TEST_STATUS.md)
- [下一阶段](docs/NEXT_TASK.md)

当前仅单客户端，不承诺 NAS 多人共享编辑。物理 SSD/NAS 断线尚未验收；不操作未知外置卷。项目中心封面、重命名、归档、索引移除及进度统计仍是后续收尾项。

import { useEffect, useRef, useState, type FormEvent } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { displayPath } from "./paths";
import { brand } from "./brand";
import { AssetLibrary } from "./AssetLibrary";
import { ShotWorkspace } from "./ShotWorkspace";
import { ConnectionBadge, Dialog, Icon } from "./ui";
import type { Project, Settings } from "./types";
import "./style.css";

const initial: Settings = {
  project_type: "film",
  aspect_ratio: "16:9",
  fps: 24,
  width: 1920,
  height: 1080,
  template: "standard",
};
const projectTypes: Record<string, string> = {
  film: "电影",
  advertisement: "广告",
  short: "短片",
  other: "其他",
};

function App() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [active, setActive] = useState<Project>();
  const [workspaceTab, setWorkspaceTab] = useState<
    "overview" | "assets" | "shots"
  >("overview");
  const [shotDirty, setShotDirty] = useState(false);
  const [shotFocus, setShotFocus] = useState<{
    id: string;
    version?: number;
  }>();
  const [assetFocus, setAssetFocus] = useState<string>();
  function navigate(tab: "overview" | "assets" | "shots") {
    if (
      workspaceTab === "shots" &&
      shotDirty &&
      !window.confirm("镜头区域或绑定尚未保存。放弃本地修改并离开？")
    )
      return false;
    setWorkspaceTab(tab);
    return true;
  }
  const [search, setSearch] = useState("");
  const [filter, setFilter] = useState("all");
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [parent, setParent] = useState("");
  const [settings, setSettings] = useState<Settings>(initial);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const refreshing = useRef<Promise<Project[]> | null>(null);

  async function refresh(force = false) {
    if (force && refreshing.current) await refreshing.current.catch(() => {});
    const pending = refreshing.current ?? invoke<Project[]>("list_projects");
    refreshing.current = pending;
    try {
      const items = await pending;
      setProjects(items);
      setActive((current) =>
        current
          ? items.find((project) => project.project_id === current.project_id)
          : undefined,
      );
    } finally {
      if (refreshing.current === pending) refreshing.current = null;
    }
  }
  async function action(work: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    void action(() => refresh());
  }, []);
  useEffect(() => {
    const check = () => {
      void refresh().catch((e) => setError(String(e)));
    };
    window.addEventListener("focus", check);
    const timer = window.setInterval(check, 15000);
    return () => {
      window.removeEventListener("focus", check);
      window.clearInterval(timer);
    };
  }, []);

  async function openProject(project?: Project, relocate = false) {
    const root =
      project?.available && !relocate
        ? project.root
        : await open({
            directory: true,
            multiple: false,
            title: project ? "重新定位项目根目录" : "打开 LUMA 项目根目录",
          });
    if (typeof root !== "string") return;
    const selected = await invoke<Project>("open_project", {
      root,
      expectedId: project?.project_id ?? null,
    });
    await refresh(true);
    setActive(selected);
    setAssetFocus(undefined);
    setShotFocus(undefined);
    setWorkspaceTab("overview");
  }
  async function create(event: FormEvent) {
    event.preventDefault();
    await action(async () => {
      const project = await invoke<Project>("create_project", {
        parent,
        name,
        settings,
      });
      await refresh(true);
      setActive(project);
      setAssetFocus(undefined);
      setShotFocus(undefined);
      setWorkspaceTab("overview");
      setCreating(false);
      setName("");
    });
  }
  const visible = projects.filter(
    (project) =>
      `${project.name} ${project.root} ${displayPath(project.root)}`
        .toLowerCase()
        .includes(search.toLowerCase()) &&
      (filter === "all" || project.available === (filter === "online")),
  );

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">
          <img
            className="brand-logo"
            src={brand.logoUrl}
            alt=""
            width={32}
            height={44}
          />
          <div>
            <strong>{brand.name}</strong>
            <span>资产驱动式创作工作台</span>
          </div>
        </div>
        <div className="nav-label">工作空间</div>
        <nav aria-label="主导航">
          <button
            className={!active ? "nav selected" : "nav"}
            aria-current={!active ? "page" : undefined}
            onClick={() => {
              if (navigate("overview")) setActive(undefined);
            }}
          >
            <Icon name="grid" />
            项目中心<span className="nav-count">{projects.length}</span>
          </button>
          {active && (
            <section className="project-navigation" aria-label="当前项目">
              <div className="current-project">
                <span className="project-initial">
                  {Array.from(active.name)[0]}
                </span>
                <div>
                  <span className="current-project-label">当前项目</span>
                  <strong title={active.name}>{active.name}</strong>
                  <small>
                    {projectTypes[active.settings.project_type]} ·{" "}
                    {active.settings.aspect_ratio}
                  </small>
                </div>
              </div>
              <div
                className="project-tools"
                role="group"
                aria-label="资产与创作"
              >
                <div className="nav-label">资产与创作</div>
                <button
                  className={workspaceTab === "assets" ? "nav selected" : "nav"}
                  aria-current={workspaceTab === "assets" ? "page" : undefined}
                  onClick={() => {
                    if (navigate("assets")) setAssetFocus(undefined);
                  }}
                >
                  <Icon name="layers" />
                  权威资产库
                </button>
                <button
                  className={workspaceTab === "shots" ? "nav selected" : "nav"}
                  aria-current={workspaceTab === "shots" ? "page" : undefined}
                  onClick={() => navigate("shots")}
                >
                  <Icon name="film" />
                  镜头与分镜
                </button>
              </div>
              <div
                className="project-settings"
                role="group"
                aria-label="项目管理"
              >
                <div className="nav-label">项目管理</div>
                <button
                  className={
                    workspaceTab === "overview"
                      ? "nav nav-secondary selected"
                      : "nav nav-secondary"
                  }
                  aria-current={
                    workspaceTab === "overview" ? "page" : undefined
                  }
                  onClick={() => navigate("overview")}
                >
                  <Icon name="folder" />
                  项目总览
                </button>
              </div>
            </section>
          )}
        </nav>
        <div className="sidebar-note">
          <Icon name="shield" size={20} />
          <strong>创意向前，原始素材不变。</strong>
          <p>
            项目独立存储。每一次修订，
            <br />
            都从正确的资产开始。
          </p>
        </div>
        <footer>
          <span className="status-dot" />
          本地优先<span>{brand.version}</span>
        </footer>
      </aside>
      <main>
        <header className="topbar">
          <div className="breadcrumb">
            <Icon name="folder" size={16} />
            <span>工作空间</span>
            <span className="separator">/</span>
            <strong>{active ? active.name : "项目中心"}</strong>
          </div>
          <div className="topbar-actions">
            <span className="local">
              <span className="status-dot" />
              本地工作空间
            </span>
            <button
              className="icon-button"
              disabled={busy}
              aria-label="刷新项目"
              title="刷新项目"
              onClick={() => void action(() => refresh(true))}
            >
              <Icon name="refresh" />
            </button>
          </div>
        </header>
        {error && !creating && (
          <div role="alert" className="error">
            <span>{error}</span>
            <button
              className="icon-button"
              aria-label="关闭错误提示"
              onClick={() => setError("")}
            >
              <Icon name="close" />
            </button>
          </div>
        )}
        <section className="heading">
          <div>
            <div className="eyebrow">
              {active
                ? workspaceTab === "assets"
                  ? "权威资产"
                  : workspaceTab === "shots"
                    ? "镜头创作"
                    : "项目工作空间"
                : "创作工作空间"}
            </div>
            <h1>
              {active
                ? workspaceTab === "assets"
                  ? "权威资产库"
                  : workspaceTab === "shots"
                    ? "镜头与分镜"
                    : active.name
                : "项目中心"}
              <span className="heading-dot">.</span>
            </h1>
            <p>
              {active
                ? workspaceTab === "assets"
                  ? "从正确的参考开始，让每个版本有据可循。"
                  : workspaceTab === "shots"
                    ? "为每一帧确认构图、对象区域与确定版本的参考。"
                    : "独立的创作空间，清晰的资产与版本归属。"
                : "把灵感变成项目，让每一份创作都有迹可循。"}
            </p>
          </div>
          <div className="actions">
            {!active && (
              <>
                <button
                  disabled={busy}
                  onClick={() => void action(() => openProject())}
                >
                  <Icon name="folder" />
                  打开项目
                </button>
                <button
                  className="primary"
                  disabled={busy}
                  onClick={() => {
                    setError("");
                    setCreating(true);
                  }}
                >
                  <Icon name="plus" />
                  新建项目
                </button>
              </>
            )}
          </div>
        </section>
        {active ? (
          workspaceTab === "assets" ? (
            <AssetLibrary
              key={active.project_id}
              project={active}
              initialAssetId={assetFocus}
              onOpenShot={(id, version) => {
                setShotFocus({ id, version });
                navigate("shots");
              }}
            />
          ) : workspaceTab === "shots" ? (
            <ShotWorkspace
              key={active.project_id}
              project={active}
              initialShotId={shotFocus?.id}
              initialVersion={shotFocus?.version}
              onDirtyChange={setShotDirty}
              onOpenAsset={(assetId, shotId, version) => {
                if (navigate("assets")) {
                  setAssetFocus(assetId);
                  if (shotId) setShotFocus({ id: shotId, version });
                }
              }}
            />
          ) : (
            <>
              <section className="workspace-banner">
                <div>
                  <div className="eyebrow">创作基础</div>
                  <h2>每一个项目，都有自己的创作秩序。</h2>
                  <p>
                    项目目录、身份与设置已保存。建立人物与场景参考，明确每一份权威来源。
                  </p>
                  <button
                    className="text-button"
                    onClick={() => {
                      if (navigate("assets")) setAssetFocus(undefined);
                    }}
                  >
                    进入权威资产库
                    <Icon name="arrow" size={16} />
                  </button>
                </div>
                <ConnectionBadge available={active.available} />
              </section>
              <section className="details">
                <div className="panel-heading">
                  <div>
                    <h2>
                      <Icon name="folder" />
                      项目资料
                    </h2>
                    <p>真实的项目设置与当前存储位置</p>
                  </div>
                  <span className="subtle-tag">项目资料</span>
                </div>
                <dl className="project-details">
                  <dt>项目 ID</dt>
                  <dd className="mono">{active.project_id}</dd>
                  <dt>存储位置</dt>
                  <dd className="mono">{displayPath(active.root)}</dd>
                  <dt>项目类型</dt>
                  <dd>{projectTypes[active.settings.project_type]}</dd>
                  <dt>画面规格</dt>
                  <dd>
                    {active.settings.width} × {active.settings.height}
                    <span className="detail-divider">/</span>
                    {active.settings.aspect_ratio}
                    <span className="detail-divider">/</span>
                    {active.settings.fps} fps
                  </dd>
                  <dt>目录模板</dt>
                  <dd>标准影视项目</dd>
                </dl>
                <div className="panel-footer">
                  <p>
                    <Icon name="shield" size={15} />
                    离线保留索引，整体迁移后可重新定位。
                  </p>
                  <div className="actions">
                    <button
                      disabled={busy}
                      onClick={() =>
                        void action(() => openProject(active, true))
                      }
                    >
                      <Icon name="link" />
                      重新定位
                    </button>
                    <button
                      disabled={busy || !active.available}
                      onClick={() =>
                        void action(async () => {
                          await invoke("reveal_project", {
                            projectId: active.project_id,
                          });
                        })
                      }
                    >
                      <Icon name="folder" />在 Finder 中显示
                    </button>
                  </div>
                </div>
              </section>
            </>
          )
        ) : (
          <>
            <section className="welcome-panel">
              <div>
                <div className="eyebrow">EVERY REVISION. THE RIGHT ASSETS.</div>
                <h2>
                  让想象自由，
                  <br />
                  让创作有据可循<span>。</span>
                </h2>
                <p>
                  为你的下一部作品，建立独立、可迁移的创作空间。
                  <br />
                  本地磁盘、移动 SSD 或已挂载的 NAS，由你选择。
                </p>
                <span className="welcome-footnote">
                  <Icon name="shield" size={15} />
                  本地优先 · 项目隔离 · 原始素材保护
                </span>
              </div>
              <div className="welcome-art" aria-hidden="true">
                <div className="art-frame frame-back" />
                <div className="art-frame frame-front">
                  <img src={brand.logoUrl} alt="" />
                  <span>FROM THE RIGHT ASSETS</span>
                </div>
                <span className="art-caption">LUMA LAB / CREATIVE STUDIO</span>
              </div>
            </section>
            <section className="project-library">
              <div className="section-toolbar">
                <div className="section-title">
                  <h2>我的项目</h2>
                  <span>
                    {visible.length} / {projects.length}
                  </span>
                </div>
                <div className="filters">
                  <div className="search-field">
                    <Icon name="search" size={16} />
                    <input
                      aria-label="搜索项目"
                      placeholder="搜索项目名称或位置"
                      value={search}
                      onChange={(event) => setSearch(event.target.value)}
                    />
                  </div>
                  <select
                    aria-label="按存储状态筛选"
                    value={filter}
                    onChange={(event) => setFilter(event.target.value)}
                  >
                    <option value="all">全部状态</option>
                    <option value="online">存储已连接</option>
                    <option value="offline">存储离线</option>
                  </select>
                </div>
              </div>
              {visible.length === 0 ? (
                <div className="empty">
                  <div className="empty-icon">
                    <Icon name="folder" size={30} />
                  </div>
                  <h2>
                    {projects.length
                      ? "没有找到匹配的项目"
                      : "你的下一部作品，从这里开始"}
                  </h2>
                  <p>
                    {projects.length
                      ? "试试其他关键词，或调整存储状态筛选。"
                      : "创建一个项目，为人物、场景与每一轮修订建立清晰的归属。"}
                  </p>
                  {projects.length ? (
                    <button
                      onClick={() => {
                        setSearch("");
                        setFilter("all");
                      }}
                    >
                      清除筛选
                    </button>
                  ) : (
                    <button
                      className="primary"
                      disabled={busy}
                      onClick={() => {
                        setError("");
                        setCreating(true);
                      }}
                    >
                      <Icon name="plus" />
                      创建第一个项目
                    </button>
                  )}
                </div>
              ) : (
                <div className="grid">
                  {visible.map((project) => (
                    <article className="project-card" key={project.project_id}>
                      <div className="project-art">
                        <span className="project-code">
                          {project.project_id.slice(0, 8).toUpperCase()}
                        </span>
                        <ConnectionBadge available={project.available} />
                        <span className="cover-initial">
                          {Array.from(project.name).slice(0, 2).join("")}
                        </span>
                        <div className="cover-footer">
                          <Icon name="film" size={16} />
                          <span>
                            {projectTypes[project.settings.project_type]} /{" "}
                            {project.settings.aspect_ratio}
                          </span>
                        </div>
                      </div>
                      <div className="card-content">
                        <h3 title={project.name}>{project.name}</h3>
                        <p className="path" title={displayPath(project.root)}>
                          {displayPath(project.root)}
                        </p>
                        <div className="meta">
                          {project.settings.width} × {project.settings.height}
                          <span>·</span>
                          {project.settings.fps} fps
                        </div>
                        <div className="card-bottom">
                          <small>
                            最近打开{" "}
                            {new Date(project.last_opened).toLocaleDateString(
                              "zh-CN",
                            )}
                          </small>
                          <button
                            className="text-button"
                            disabled={busy}
                            onClick={() => {
                              if (project.available)
                                void action(() => openProject(project));
                              else {
                                setActive(project);
                                setAssetFocus(undefined);
                                setShotFocus(undefined);
                                setWorkspaceTab("overview");
                              }
                            }}
                          >
                            {project.available ? "进入项目" : "查看缓存"}
                            <Icon name="arrow" size={16} />
                          </button>
                        </div>
                      </div>
                    </article>
                  ))}
                </div>
              )}
            </section>
            <div className="workspace-footer">
              <span>
                <Icon name="shield" size={14} />
                项目清单随目录迁移，本机索引保留项目关联。
              </span>
              <span>资产驱动式创作工作台</span>
            </div>
          </>
        )}
      </main>
      {creating && (
        <Dialog
          titleId="create-project-title"
          busy={busy}
          onDismiss={() => setCreating(false)}
        >
          <form onSubmit={(event) => void create(event)}>
            <div className="dialog-heading">
              <div>
                <div className="eyebrow">A NEW CREATIVE SPACE</div>
                <h2 id="create-project-title">建立创作空间</h2>
                <p>从一个独立的项目目录开始。</p>
              </div>
              <button
                type="button"
                className="icon-button"
                disabled={busy}
                aria-label="关闭新建项目"
                onClick={() => setCreating(false)}
              >
                <Icon name="close" />
              </button>
            </div>
            <label>
              项目名称
              <input
                autoFocus
                required
                maxLength={80}
                value={name}
                onChange={(event) => setName(event.target.value)}
                placeholder="为你的下一部作品命名"
              />
            </label>
            <label>
              存储位置
              <div className="path-picker">
                <input
                  readOnly
                  required
                  value={displayPath(parent)}
                  placeholder="选择项目父目录"
                />
                <button
                  type="button"
                  disabled={busy}
                  onClick={() =>
                    void action(async () => {
                      const selected = await open({
                        directory: true,
                        multiple: false,
                        title: "选择项目存储位置",
                      });
                      if (typeof selected === "string") setParent(selected);
                    })
                  }
                >
                  <Icon name="folder" />
                  选择文件夹
                </button>
              </div>
            </label>
            <p className="field-hint">
              将在所选位置创建独立文件夹，不合并或覆盖已有项目。
            </p>
            <div className="fields">
              <label>
                项目类型
                <select
                  value={settings.project_type}
                  onChange={(event) =>
                    setSettings({
                      ...settings,
                      project_type: event.target.value,
                    })
                  }
                >
                  {Object.entries(projectTypes).map(([value, label]) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                画幅
                <select
                  value={settings.aspect_ratio}
                  onChange={(event) =>
                    setSettings({
                      ...settings,
                      aspect_ratio: event.target.value,
                    })
                  }
                >
                  {["16:9", "9:16", "1:1", "2.39:1", "custom"].map((value) => (
                    <option key={value}>{value}</option>
                  ))}
                </select>
              </label>
              <label>
                帧率
                <input
                  required
                  type="number"
                  min="1"
                  max="240"
                  step="0.001"
                  value={settings.fps}
                  onChange={(event) =>
                    setSettings({
                      ...settings,
                      fps: Number(event.target.value),
                    })
                  }
                />
              </label>
              <label>
                项目模板
                <select value="standard" disabled>
                  <option value="standard">标准影视项目</option>
                </select>
              </label>
              <label>
                宽度 / px
                <input
                  required
                  type="number"
                  min="1"
                  max="16384"
                  value={settings.width}
                  onChange={(event) =>
                    setSettings({
                      ...settings,
                      width: Number(event.target.value),
                    })
                  }
                />
              </label>
              <label>
                高度 / px
                <input
                  required
                  type="number"
                  min="1"
                  max="16384"
                  value={settings.height}
                  onChange={(event) =>
                    setSettings({
                      ...settings,
                      height: Number(event.target.value),
                    })
                  }
                />
              </label>
            </div>
            {error && (
              <p role="alert" className="form-error">
                {error}
              </p>
            )}
            <div className="actions form-actions">
              <button
                type="button"
                disabled={busy}
                onClick={() => setCreating(false)}
              >
                取消
              </button>
              <button
                className="primary"
                disabled={busy || !parent || !name.trim()}
              >
                <Icon name="plus" />
                {busy ? "正在创建…" : "创建项目"}
              </button>
            </div>
          </form>
        </Dialog>
      )}
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);

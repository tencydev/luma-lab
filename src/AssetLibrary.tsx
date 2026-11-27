import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { displayPath } from "./paths";
import { Dialog, Icon } from "./ui";
import { AssetShotReferences } from "./AssetShotReferences";
import type { Project } from "./types";
import "./assets.css";

export type AssetVersion = {
  version: number;
  relative_path: string;
  thumbnail_path: string;
  checksum: string;
  status: string;
  created_at: string;
  width: number;
  height: number;
  byte_size: number;
};
export type Asset = {
  asset_id: string;
  project_id: string;
  asset_type: string;
  name: string;
  description: string;
  created_at: string;
  updated_at: string;
  versions: AssetVersion[];
  canonical_bindings: { attribute: string; version: number }[];
};
type AssetPage = { items: Asset[]; total: number };
const assetTypes: Record<string, string> = {
  Character: "人物",
  Costume: "服装",
  Prop: "道具",
  Location: "场景",
  Environment: "环境",
  Reference: "参考素材",
  ShotImage: "镜头图片",
  Keyframe: "关键帧",
  Mask: "区域遮罩",
};
const statuses: Record<string, string> = {
  DRAFT: "草稿",
  REVIEW: "待审核",
  APPROVED: "已批准",
  LOCKED: "已锁定",
  ARCHIVED: "已归档",
};
const attributes: Record<string, string> = {
  identity: "人物身份",
  face: "面部特征",
  hair: "发型",
  costume: "服装",
  shape: "道具形态",
  architecture: "场景建筑",
  environment: "环境空间",
  reference: "通用参考",
};
const pageSize = 24;
function latest(asset: Asset) {
  return Math.max(...asset.versions.map((version) => version.version));
}
function versionName(version: number) {
  return `V${String(version).padStart(3, "0")}`;
}
function Status({ status }: { status: string }) {
  return (
    <span className={`asset-status status-${status.toLowerCase()}`}>
      {status === "LOCKED" && <Icon name="shield" size={11} />}
      {status === "APPROVED" && <Icon name="check" size={11} />}
      {statuses[status] ?? status}
    </span>
  );
}

function Preview({
  projectId,
  asset,
  version,
  available,
}: {
  projectId: string;
  asset: Asset;
  version: number;
  available: boolean;
}) {
  const [url, setUrl] = useState("");
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let current = true;
    setUrl("");
    setFailed(false);
    if (available)
      void invoke<string>("asset_preview", {
        projectId,
        assetId: asset.asset_id,
        version,
      })
        .then((value) => {
          if (current) {
            if (!value.startsWith("data:image/jpeg;base64,"))
              throw new Error("无效的缩略图格式");
            setUrl(value);
          }
        })
        .catch(() => {
          if (current) setFailed(true);
        });
    return () => {
      current = false;
    };
  }, [projectId, asset.asset_id, version, available]);
  return url ? (
    <img
      src={url}
      alt={`${asset.name} ${versionName(version)}`}
      onError={() => {
        setUrl("");
        setFailed(true);
      }}
    />
  ) : (
    <div className="preview-placeholder">
      <Icon name="image" size={28} />
      <span>
        {!available ? "存储离线" : failed ? "预览暂不可用" : "正在读取预览…"}
      </span>
    </div>
  );
}

export function AssetLibrary({
  project,
  initialAssetId,
  onOpenShot,
}: {
  project: Project;
  initialAssetId?: string;
  onOpenShot?: (id: string, version?: number) => void;
}) {
  const [page, setPage] = useState<AssetPage>({ items: [], total: 0 });
  const [search, setSearch] = useState("");
  const [query, setQuery] = useState("");
  const [assetType, setAssetType] = useState("");
  const [offset, setOffset] = useState(0);
  const [selected, setSelected] = useState<Asset>();
  const [version, setVersion] = useState(1);
  const [attribute, setAttribute] = useState("identity");
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [importing, setImporting] = useState(false);
  const [newVersion, setNewVersion] = useState<Asset>();
  const [source, setSource] = useState("");
  const [name, setName] = useState("");
  const [type, setType] = useState("Character");
  const [description, setDescription] = useState("");
  const request = useRef(0);
  const detailRequest = useRef(0);

  useEffect(() => {
    const timer = setTimeout(() => {
      setQuery(search);
      setOffset(0);
    }, 250);
    return () => clearTimeout(timer);
  }, [search]);
  async function load() {
    const current = ++request.current;
    setLoading(true);
    try {
      const result = await invoke<AssetPage>("list_assets", {
        projectId: project.project_id,
        offset,
        limit: pageSize,
        query: query || null,
        assetType: assetType || null,
      });
      if (current === request.current) setPage(result);
    } catch (e) {
      if (current === request.current) setError(String(e));
    } finally {
      if (current === request.current) setLoading(false);
    }
  }
  useEffect(() => {
    void load();
    return () => {
      request.current++;
    };
  }, [project.available, query, offset, assetType]);
  async function action(work: () => Promise<void>) {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await work();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  useEffect(() => {
    if (initialAssetId) void select({ asset_id: initialAssetId });
  }, [initialAssetId]);
  async function select(asset: Pick<Asset, "asset_id">) {
    const current = ++detailRequest.current;
    setBusy(true);
    setError("");
    try {
      const detail = await invoke<Asset>("get_asset", {
        projectId: project.project_id,
        assetId: asset.asset_id,
      });
      if (current !== detailRequest.current) return;
      setSelected(detail);
      setVersion(latest(detail));
      setAttribute(
        (
          {
            Character: "identity",
            Costume: "costume",
            Prop: "shape",
            Location: "architecture",
            Environment: "environment",
          } as Record<string, string>
        )[detail.asset_type] ?? "reference",
      );
      setNotice("");
    } catch (e) {
      if (current === detailRequest.current) setError(String(e));
    } finally {
      if (current === detailRequest.current) setBusy(false);
    }
  }
  function beginImport(asset?: Asset) {
    setNewVersion(asset);
    setSource("");
    setName(asset?.name ?? "");
    setType(asset?.asset_type ?? "Character");
    setDescription(asset?.description ?? "");
    setError("");
    setImporting(true);
  }
  async function pick() {
    const path = await open({
      multiple: false,
      directory: false,
      title: "选择要复制导入的图片",
      filters: [{ name: "图片", extensions: ["png", "jpg", "jpeg"] }],
    });
    if (typeof path === "string") {
      setSource(path);
      if (!newVersion)
        setName(
          path
            .split(/[\\/]/)
            .pop()!
            .replace(/\.[^.]+$/, ""),
        );
    }
  }
  async function importImage(event: FormEvent) {
    event.preventDefault();
    await action(async () => {
      const result = await invoke<Asset>("import_asset", {
        projectId: project.project_id,
        source,
        name,
        assetType: type,
        description,
        assetId: newVersion?.asset_id ?? null,
      });
      detailRequest.current++;
      setSelected(result);
      setVersion(latest(result));
      setImporting(false);
      setNotice("图片已复制导入并创建草稿版本。原始文件与已有权威绑定未改变。");
      await load();
    });
  }
  async function setStatus(status: string) {
    if (!selected) return;
    await action(async () => {
      const result = await invoke<Asset>("set_asset_status", {
        projectId: project.project_id,
        assetId: selected.asset_id,
        version,
        status,
      });
      setSelected(result);
      setNotice(`此版本已设为“${statuses[status]}”。`);
      await load();
    });
  }
  const currentVersion = selected?.versions.find(
    (item) => item.version === version,
  );

  return (
    <section className="asset-workspace">
      <div className="asset-principle">
        <Icon name="shield" />
        <span>
          <strong>草稿不是权威资产。</strong>{" "}
          先审核，再批准，最后明确设置权威来源。新版本不会覆盖历史或自动替换权威绑定。
        </span>
      </div>
      <div className="section-toolbar">
        <div className="section-title">
          <h2>项目资产</h2>
          <span>{page.total} 项</span>
          {loading && <small className="muted">正在读取…</small>}
        </div>
        <div className="actions">
          <button disabled={busy || loading} onClick={() => void load()}>
            <Icon name="refresh" size={15} />
            刷新
          </button>
          <button
            className="primary"
            disabled={busy || !project.available}
            onClick={() => beginImport()}
          >
            <Icon name="plus" />
            导入资产
          </button>
        </div>
      </div>
      <div className="asset-filters">
        <div className="search-field">
          <Icon name="search" size={16} />
          <input
            aria-label="搜索资产"
            value={search}
            placeholder="搜索名称或描述"
            onChange={(event) => setSearch(event.target.value)}
          />
        </div>
        <select
          aria-label="按资产类型筛选"
          value={assetType}
          onChange={(event) => {
            setAssetType(event.target.value);
            setOffset(0);
          }}
        >
          <option value="">全部类型</option>
          {Object.entries(assetTypes).map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
        <span className="muted">PNG / JPEG · 复制导入</span>
      </div>
      {error && !importing && (
        <div role="alert" className="error">
          <span>{error}</span>
          <button
            className="icon-button"
            aria-label="关闭资产错误"
            onClick={() => setError("")}
          >
            <Icon name="close" />
          </button>
        </div>
      )}
      {notice && (
        <div role="status" className="notice">
          <Icon name="check" size={16} />
          {notice}
        </div>
      )}
      {!project.available && (
        <div className="error">
          <Icon name="link" />
          <span>
            项目存储已离线。资产索引保留，请返回项目总览重新定位或连接磁盘后刷新。
          </span>
        </div>
      )}
      <div
        className={selected ? "asset-layout with-inspector" : "asset-layout"}
      >
        <div className="asset-results">
          {page.items.length ? (
            <div className="asset-grid">
              {page.items.map((asset) => {
                const top = asset.versions.find(
                  (item) => item.version === latest(asset),
                );
                return (
                  <button
                    className={
                      selected?.asset_id === asset.asset_id
                        ? "asset-card active"
                        : "asset-card"
                    }
                    key={asset.asset_id}
                    disabled={busy}
                    onClick={() => void select(asset)}
                  >
                    <div className="asset-image">
                      <Preview
                        projectId={project.project_id}
                        asset={asset}
                        version={latest(asset)}
                        available={project.available}
                      />
                      {top && <Status status={top.status} />}
                    </div>
                    <div className="asset-card-info">
                      <div>
                        <h3 title={asset.name}>{asset.name}</h3>
                        <span>
                          {assetTypes[asset.asset_type]} ·{" "}
                          {asset.versions.length} 个版本
                        </span>
                      </div>
                      <span className="version-chip">
                        {versionName(latest(asset))}
                      </span>
                    </div>
                    {asset.canonical_bindings.length > 0 && (
                      <span className="canonical-label">
                        <Icon name="shield" size={12} />
                        含已确认权威版本
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          ) : (
            <div className="empty asset-empty">
              <div className="empty-icon">
                <Icon name="layers" size={28} />
              </div>
              <h2>
                {search || assetType
                  ? "没有匹配的资产"
                  : "先为人物与场景，建立可靠的参考"}
              </h2>
              <p>
                {search || assetType
                  ? "调整关键词或资产类型后重试。"
                  : "复制导入你的图片，审核并锁定具体版本。素材归属始终清晰。"}
              </p>
              {!search && !assetType && (
                <button
                  className="primary"
                  disabled={busy || !project.available}
                  onClick={() => beginImport()}
                >
                  <Icon name="plus" />
                  导入第一份资产
                </button>
              )}
            </div>
          )}
          {page.total > pageSize && (
            <div className="pagination">
              <span>
                {offset + 1}–{Math.min(offset + pageSize, page.total)} /{" "}
                {page.total}
              </span>
              <div className="actions">
                <button
                  disabled={offset === 0 || loading}
                  onClick={() => setOffset(Math.max(0, offset - pageSize))}
                >
                  上一页
                </button>
                <button
                  disabled={offset + pageSize >= page.total || loading}
                  onClick={() => setOffset(offset + pageSize)}
                >
                  下一页
                </button>
              </div>
            </div>
          )}
        </div>
        {selected && currentVersion && (
          <section className="asset-inspector" aria-label="资产详情">
            <div className="inspector-heading">
              <div>
                <div className="eyebrow">ASSET INSPECTOR</div>
                <h2>{selected.name}</h2>
              </div>
              <button
                className="icon-button"
                aria-label="关闭资产详情"
                disabled={busy}
                onClick={() => {
                  detailRequest.current++;
                  setSelected(undefined);
                }}
              >
                <Icon name="close" />
              </button>
            </div>
            <div className="inspector-preview">
              <Preview
                projectId={project.project_id}
                asset={selected}
                version={version}
                available={project.available}
              />
            </div>
            <div className="inspector-content">
              <div className="version-toolbar">
                <select
                  aria-label="查看资产版本"
                  disabled={busy}
                  value={version}
                  onChange={(event) => {
                    setVersion(Number(event.target.value));
                    setNotice("");
                  }}
                >
                  {[...selected.versions]
                    .sort((a, b) => b.version - a.version)
                    .map((item) => (
                      <option key={item.version} value={item.version}>
                        {versionName(item.version)} · {statuses[item.status]}
                      </option>
                    ))}
                </select>
                <Status status={currentVersion.status} />
              </div>
              <p className="asset-description">
                {selected.description || "尚未填写资产描述。"}
              </p>
              <dl className="asset-facts">
                <dt>资产类型</dt>
                <dd>{assetTypes[selected.asset_type]}</dd>
                <dt>尺寸</dt>
                <dd>
                  {currentVersion.width} × {currentVersion.height}
                </dd>
                <dt>文件大小</dt>
                <dd>{(currentVersion.byte_size / 1024).toFixed(1)} KB</dd>
                <dt>SHA-256</dt>
                <dd className="mono" title={currentVersion.checksum}>
                  {currentVersion.checksum.slice(0, 18)}…
                </dd>
                <dt>相对路径</dt>
                <dd className="mono">
                  {displayPath(currentVersion.relative_path)}
                </dd>
                <dt>资产 ID</dt>
                <dd className="mono">{selected.asset_id}</dd>
              </dl>
              <div className="review-actions">
                {currentVersion.status === "DRAFT" && (
                  <button
                    className="primary"
                    disabled={busy || !project.available}
                    onClick={() => void setStatus("REVIEW")}
                  >
                    提交审核
                  </button>
                )}
                {currentVersion.status === "REVIEW" && (
                  <>
                    <button
                      className="primary"
                      disabled={busy || !project.available}
                      onClick={() => void setStatus("APPROVED")}
                    >
                      <Icon name="check" size={15} />
                      批准此版本
                    </button>
                    <button
                      disabled={busy || !project.available}
                      onClick={() => void setStatus("DRAFT")}
                    >
                      驳回为草稿
                    </button>
                  </>
                )}
                {currentVersion.status === "APPROVED" && (
                  <button
                    className="primary"
                    disabled={busy || !project.available}
                    onClick={() => void setStatus("LOCKED")}
                  >
                    <Icon name="shield" size={15} />
                    锁定此版本
                  </button>
                )}
                {currentVersion.status === "LOCKED" && (
                  <p className="field-hint">
                    此版本已锁定，不能直接修改。需要变化时导入新版本。
                  </p>
                )}
                {["DRAFT", "REVIEW", "APPROVED"].includes(
                  currentVersion.status,
                ) && (
                  <button
                    disabled={
                      busy ||
                      !project.available ||
                      selected.canonical_bindings.some(
                        (binding) => binding.version === version,
                      )
                    }
                    title={
                      selected.canonical_bindings.some(
                        (binding) => binding.version === version,
                      )
                        ? "权威版本不能直接归档"
                        : undefined
                    }
                    onClick={() => void setStatus("ARCHIVED")}
                  >
                    归档此版本
                  </button>
                )}
              </div>
              <div className="canonical-controls">
                <h3>
                  <Icon name="shield" size={15} />
                  权威来源
                </h3>
                {selected.canonical_bindings.length ? (
                  <ul>
                    {selected.canonical_bindings.map((binding) => (
                      <li key={binding.attribute}>
                        <span>
                          {attributes[binding.attribute] ?? binding.attribute}
                        </span>
                        <strong>{versionName(binding.version)}</strong>
                      </li>
                    ))}
                  </ul>
                ) : (
                  <p className="field-hint">
                    尚未设置权威版本，不会自动采用草稿。
                  </p>
                )}
                <select
                  aria-label="权威属性"
                  disabled={busy}
                  value={attribute}
                  onChange={(event) => setAttribute(event.target.value)}
                >
                  {Object.entries(attributes).map(([value, label]) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                </select>
                <button
                  disabled={
                    busy ||
                    !project.available ||
                    !["APPROVED", "LOCKED"].includes(currentVersion.status)
                  }
                  onClick={() =>
                    void action(async () => {
                      const result = await invoke<Asset>(
                        "set_canonical_asset",
                        {
                          projectId: project.project_id,
                          assetId: selected.asset_id,
                          version,
                          attribute,
                        },
                      );
                      setSelected(result);
                      setNotice(
                        `已将 ${versionName(version)} 设为“${attributes[attribute]}”权威来源。`,
                      );
                      await load();
                    })
                  }
                >
                  将当前版本设为权威
                </button>
              </div>
              <AssetShotReferences
                projectId={project.project_id}
                assetId={selected.asset_id}
                version={version}
                onOpenShot={onOpenShot}
              />
              <div className="inspector-file-actions">
                <button
                  disabled={busy || !project.available}
                  onClick={() => beginImport(selected)}
                >
                  <Icon name="plus" size={15} />
                  导入新版本
                </button>
                <button
                  disabled={busy || !project.available}
                  onClick={() =>
                    void action(async () => {
                      await invoke("resolve_asset", {
                        projectId: project.project_id,
                        assetId: selected.asset_id,
                        version,
                      });
                      setNotice(
                        `${versionName(version)} 文件 SHA-256 校验通过。`,
                      );
                    })
                  }
                >
                  <Icon name="check" size={15} />
                  校验原文件
                </button>
                <button
                  disabled={busy || !project.available}
                  onClick={() =>
                    void action(async () => {
                      await invoke("reveal_asset", {
                        projectId: project.project_id,
                        assetId: selected.asset_id,
                        version,
                      });
                    })
                  }
                >
                  <Icon name="folder" size={15} />
                  Finder 定位
                </button>
              </div>
            </div>
          </section>
        )}
      </div>
      {importing && (
        <Dialog
          titleId="import-asset-title"
          busy={busy}
          onDismiss={() => setImporting(false)}
        >
          <form onSubmit={(event) => void importImage(event)}>
            <div className="dialog-heading">
              <div>
                <div className="eyebrow">BUILD YOUR SOURCE OF TRUTH</div>
                <h2 id="import-asset-title">
                  {newVersion ? "导入资产新版本" : "导入项目资产"}
                </h2>
                <p>复制到当前项目，原始文件保持不变。新版本从草稿开始。</p>
              </div>
              <button
                className="icon-button"
                type="button"
                aria-label="关闭导入"
                disabled={busy}
                onClick={() => setImporting(false)}
              >
                <Icon name="close" />
              </button>
            </div>
            <label>
              源图片
              <div className="path-picker">
                <input
                  readOnly
                  value={displayPath(source)}
                  placeholder="选择 PNG 或 JPEG 图片"
                />
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => void action(pick)}
                >
                  <Icon name="image" />
                  选择图片
                </button>
              </div>
            </label>
            <div className="fields">
              <label>
                资产名称
                <input
                  required
                  maxLength={80}
                  disabled={!!newVersion}
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                />
              </label>
              <label>
                资产分类
                <select
                  value={type}
                  disabled={!!newVersion}
                  onChange={(event) => setType(event.target.value)}
                >
                  {Object.entries(assetTypes).map(([value, label]) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <label>
              描述
              <textarea
                maxLength={2000}
                disabled={!!newVersion}
                value={description}
                onChange={(event) => setDescription(event.target.value)}
                placeholder="记录人物、服装或场景的关键设定"
              />
            </label>
            <p className="field-hint">
              <Icon name="shield" size={13} />
              {newVersion
                ? "已有版本与权威绑定将保留；不会自动采用新版本。"
                : "导入不等于批准。通过审核后才能明确设为权威。"}
            </p>
            {error && (
              <p role="alert" className="form-error">
                {error}
              </p>
            )}
            <div className="actions form-actions">
              <button
                type="button"
                disabled={busy}
                onClick={() => setImporting(false)}
              >
                取消
              </button>
              <button
                className="primary"
                disabled={busy || !source || !name.trim()}
              >
                {busy
                  ? "正在校验并导入…"
                  : newVersion
                    ? "创建草稿新版本"
                    : "复制导入为草稿"}
              </button>
            </div>
          </form>
        </Dialog>
      )}
    </section>
  );
}

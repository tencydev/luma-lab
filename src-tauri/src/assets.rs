use crate::storage::{Project, Settings, Storage};
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    process::Command,
    time::Duration,
};
use uuid::Uuid;

#[cfg(test)]
#[path = "assets_tests.rs"]
mod tests;

type Result<T> = std::result::Result<T, String>;
const MAX_FILE: u64 = 256 * 1024 * 1024;
const MAX_SNAPSHOT: u64 = 16 * 1024 * 1024;
const SNAPSHOTS: &str = ".lumalab/metadata/assets";
const ATTRIBUTES: &[&str] = &[
    "identity",
    "face",
    "hair",
    "costume",
    "shape",
    "architecture",
    "environment",
    "reference",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetVersion {
    pub version: u32,
    pub relative_path: String,
    pub thumbnail_path: String,
    pub checksum: String,
    pub thumbnail_checksum: String,
    pub status: String,
    pub created_at: String,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonicalBinding {
    pub attribute: String,
    pub version: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub asset_id: String,
    pub project_id: String,
    pub asset_type: String,
    pub name: String,
    pub description: String,
    pub created_at: String,
    pub updated_at: String,
    pub versions: Vec<AssetVersion>,
    pub canonical_bindings: Vec<CanonicalBinding>,
}
#[derive(Serialize)]
pub struct AssetPage {
    pub items: Vec<Asset>,
    pub total: usize,
}
#[derive(Serialize)]
pub struct ResolvedAsset {
    pub path: String,
    pub checksum: String,
    pub status: String,
    pub version: u32,
}
#[derive(Clone, Serialize, Deserialize)]
struct Audit {
    id: i64,
    operation: String,
    asset_id: Option<String>,
    version: Option<u32>,
    created_at: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    schema_version: u32,
    project_id: String,
    revision: u64,
    settings: Settings,
    assets: Vec<Asset>,
    audit: Vec<Audit>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    shots: Vec<crate::shots::Shot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    revision_plans: Vec<crate::revisions::RevisionPlan>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    checksum: String,
    payload: Snapshot,
}

fn error(value: impl std::fmt::Display) -> String {
    value.to_string()
}
pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
pub(crate) fn uuid(value: &str) -> Result<()> {
    Uuid::parse_str(value)
        .map(|_| ())
        .map_err(|_| "资产或项目 ID 无效".into())
}
fn category(value: &str) -> Result<&'static str> {
    match value {
        "Character" => Ok("Characters"),
        "Costume" => Ok("Costumes"),
        "Prop" => Ok("Props"),
        "Location" => Ok("Locations"),
        "Environment" => Ok("Environments"),
        "Reference" => Ok("References"),
        "ShotImage" => Ok("ShotImages"),
        "Keyframe" => Ok("Keyframes"),
        "Mask" => Ok("Masks"),
        _ => Err("不支持的资产分类".into()),
    }
}
fn relative(value: &str) -> Result<&Path> {
    let path = Path::new(value);
    if value.is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err("资产路径必须是严格项目相对路径".into());
    }
    Ok(path)
}
pub(crate) fn directory(root: &Path, value: &str, create: bool) -> Result<PathBuf> {
    let mut current = root.to_path_buf();
    for part in relative(value)?.components() {
        current.push(part);
        if create && !current.exists() {
            match fs::create_dir(&current) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(error(e)),
            }
        }
        let meta = fs::symlink_metadata(&current).map_err(error)?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err("资产路径中禁止符号链接或非目录组件".into());
        }
        if !fs::canonicalize(&current).map_err(error)?.starts_with(root) {
            return Err("资产路径逃出项目根目录".into());
        }
        // Stop at the boundary itself, before any child directory or staging file is created.
        match fs::symlink_metadata(current.join(".lumalab/project.json")) {
            Ok(_) => return Err("资产路径属于嵌套项目，禁止跨项目读取或写入".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(error(e)),
        }
    }
    Ok(current)
}
pub(crate) fn file(root: &Path, value: &str) -> Result<PathBuf> {
    let path = relative(value)?;
    let parent = path
        .parent()
        .and_then(Path::to_str)
        .ok_or("资产文件路径无效")?;
    let target = directory(root, parent, false)?.join(path.file_name().ok_or("资产文件名称无效")?);
    if !fs::symlink_metadata(&target).map_err(error)?.is_file() {
        return Err("资产文件必须是普通文件".into());
    }
    Ok(target)
}
pub(crate) fn hash(path: &Path, maximum: u64) -> Result<(String, u64)> {
    let mut input = fs::File::open(path).map_err(error)?;
    if !input.metadata().map_err(error)?.is_file() {
        return Err("只接受普通文件".into());
    }
    let mut hasher = Sha256::new();
    let mut size = 0;
    let mut buffer = [0; 65536];
    loop {
        let count = input.read(&mut buffer).map_err(error)?;
        if count == 0 {
            break;
        }
        size += count as u64;
        if size > maximum {
            return Err("文件超过允许大小".into());
        }
        hasher.update(&buffer[..count]);
    }
    Ok((format!("{:x}", hasher.finalize()), size))
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn publish(source: &Path, target: &Path) -> Result<()> {
    // macOS RENAME_EXCL provides atomic no-clobber publication, including snapshots.
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let from = std::ffi::CString::new(source.as_os_str().as_bytes()).map_err(error)?;
        let to = std::ffi::CString::new(target.as_os_str().as_bytes()).map_err(error)?;
        if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
            return Err(error(std::io::Error::last_os_error()));
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        fs::hard_link(source, target).map_err(error)?;
        fs::remove_file(source).map_err(error)?;
    }
    fs::File::open(target.parent().ok_or("目标目录无效")?)
        .map_err(error)?
        .sync_all()
        .map_err(error)
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(error)?;
    output.write_all(bytes).map_err(error)?;
    output.sync_all().map_err(error)
}
fn validate_asset(asset: &Asset, project_id: &str) -> Result<()> {
    uuid(&asset.asset_id)?;
    if asset.project_id != project_id
        || asset.name.trim().is_empty()
        || asset.name.len() > 240
        || asset.description.len() > 4096
        || asset.versions.is_empty()
        || asset.versions.len() > 100
    {
        return Err("资产快照身份或字段无效".into());
    }
    let prefix = format!(
        "02_Assets/{}/{}/",
        category(&asset.asset_type)?,
        asset.asset_id
    );
    let chinese_prefix = crate::layout::path(&prefix, true);
    for (index, version) in asset.versions.iter().enumerate() {
        if version.version != index as u32 + 1
            || !["DRAFT", "REVIEW", "APPROVED", "LOCKED", "ARCHIVED"]
                .contains(&version.status.as_str())
            || version.width == 0
            || version.height == 0
            || u64::from(version.width) * u64::from(version.height) > 100_000_000
            || version.byte_size == 0
            || version.byte_size > MAX_FILE
        {
            return Err("资产版本快照无效".into());
        }
        for value in [&version.relative_path, &version.thumbnail_path] {
            let path = relative(value)?;
            let parent = path.parent().ok_or("资产路径没有父目录")?;
            let parts: Vec<_> = parent.iter().filter_map(|part| part.to_str()).collect();
            let shot_path = parts.len() == 4
                && ["04_Shots", "04_镜头"].contains(&parts[0])
                && crate::shots::validate_code(parts[1]).is_ok()
                && parts[3] == asset.asset_id
                && ((asset.asset_type == "ShotImage"
                    && parts[2] == if parts[0] == "04_镜头" { "图片" } else { "Images" })
                    || (asset.asset_type == "Mask"
                        && parts[2] == if parts[0] == "04_镜头" { "遮罩" } else { "Masks" }));
            if (parent != Path::new(prefix.trim_end_matches('/'))
                && parent != Path::new(chinese_prefix.trim_end_matches('/'))
                && !shot_path)
                || !path
                    .file_name()
                    .and_then(|part| part.to_str())
                    .is_some_and(|part| {
                        part.starts_with(&format!("V{:03}-", version.version))
                            || part.starts_with(&format!("版本{:03}-", version.version))
                    })
            {
                return Err("快照资产路径与所属资产不匹配".into());
            }
        }
        for value in [&version.checksum, &version.thumbnail_checksum] {
            if value.len() != 64 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("快照哈希无效".into());
            }
        }
    }
    for binding in &asset.canonical_bindings {
        if !ATTRIBUTES.contains(&binding.attribute.as_str())
            || !asset.versions.iter().any(|version| {
                version.version == binding.version
                    && ["APPROVED", "LOCKED"].contains(&version.status.as_str())
            })
        {
            return Err("快照权威绑定无效".into());
        }
    }
    Ok(())
}
pub(crate) fn asset_row(row: &rusqlite::Row<'_>, project_id: &str) -> rusqlite::Result<Asset> {
    Ok(Asset {
        asset_id: row.get(0)?,
        project_id: project_id.into(),
        asset_type: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        versions: vec![],
        canonical_bindings: vec![],
    })
}
pub(crate) fn load_asset_children(db: &Connection, mut asset: Asset) -> Result<Asset> {
    let mut versions = db.prepare("SELECT version,relative_path,thumbnail_path,checksum,thumbnail_checksum,status,created_at,width,height,byte_size FROM asset_versions WHERE project_id=?1 AND asset_id=?2 ORDER BY version").map_err(error)?;
    asset.versions = versions
        .query_map(params![asset.project_id, asset.asset_id], |r| {
            Ok(AssetVersion {
                version: r.get(0)?,
                relative_path: r.get(1)?,
                thumbnail_path: r.get(2)?,
                checksum: r.get(3)?,
                thumbnail_checksum: r.get(4)?,
                status: r.get(5)?,
                created_at: r.get(6)?,
                width: r.get(7)?,
                height: r.get(8)?,
                byte_size: r.get(9)?,
            })
        })
        .map_err(error)?
        .collect::<std::result::Result<_, _>>()
        .map_err(error)?;
    let mut bindings = db.prepare("SELECT attribute,version FROM canonical_bindings WHERE project_id=?1 AND asset_id=?2 ORDER BY attribute").map_err(error)?;
    asset.canonical_bindings = bindings
        .query_map(params![asset.project_id, asset.asset_id], |row| {
            Ok(CanonicalBinding {
                attribute: row.get(0)?,
                version: row.get(1)?,
            })
        })
        .map_err(error)?
        .collect::<std::result::Result<_, _>>()
        .map_err(error)?;
    Ok(asset)
}
fn all_assets(db: &Connection, project_id: &str) -> Result<Vec<Asset>> {
    let mut query = db.prepare("SELECT asset_id,asset_type,name,description,created_at,updated_at FROM assets WHERE project_id=?1 ORDER BY created_at DESC,asset_id").map_err(error)?;
    let assets = query
        .query_map([project_id], |row| asset_row(row, project_id))
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?;
    assets
        .into_iter()
        .map(|asset| load_asset_children(db, asset))
        .collect()
}
fn audit_rows(db: &Connection, project_id: &str) -> Result<Vec<Audit>> {
    let mut query=db.prepare("SELECT id,operation,asset_id,version,created_at FROM audit_logs WHERE project_id=?1 ORDER BY id").map_err(error)?;
    let rows = query
        .query_map([project_id], |row| {
            Ok(Audit {
                id: row.get(0)?,
                operation: row.get(1)?,
                asset_id: row.get(2)?,
                version: row.get(3)?,
                created_at: row.get(4)?,
            })
        })
        .map_err(error)?
        .collect::<std::result::Result<_, _>>()
        .map_err(error)?;
    Ok(rows)
}
fn insert_asset(db: &Connection, asset: &Asset) -> Result<()> {
    db.execute(
        "INSERT INTO assets VALUES(?1,?2,?3,?4,?5,?6,?7)",
        params![
            asset.project_id,
            asset.asset_id,
            asset.asset_type,
            asset.name,
            asset.description,
            asset.created_at,
            asset.updated_at
        ],
    )
    .map_err(error)?;
    for v in &asset.versions {
        db.execute(
            "INSERT INTO asset_versions VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                asset.project_id,
                asset.asset_id,
                v.version,
                v.relative_path,
                v.thumbnail_path,
                v.checksum,
                v.thumbnail_checksum,
                v.status,
                v.created_at,
                v.width,
                v.height,
                v.byte_size
            ],
        )
        .map_err(error)?;
    }
    for b in &asset.canonical_bindings {
        db.execute(
            "INSERT INTO canonical_bindings VALUES(?1,?2,?3,?4)",
            params![asset.project_id, asset.asset_id, b.attribute, b.version],
        )
        .map_err(error)?;
    }
    Ok(())
}

impl Storage {
    pub(crate) fn asset_connection(&self, project_id: &str) -> Result<(Project, Connection)> {
        uuid(project_id)?;
        let project = self.get(project_id)?;
        let local = fs::canonicalize(self.local_directory()).map_err(error)?;
        let directory = directory(&local, "project-workspaces", true)?;
        let path = directory.join(format!("{project_id}.sqlite3"));
        match fs::symlink_metadata(&path) {
            Ok(metadata) if !metadata.is_file() => {
                return Err("项目工作库不能是符号链接或非普通文件".into())
            }
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(error(e)),
        }
        let mut db = Connection::open(path).map_err(error)?;
        db.create_scalar_function(
            "luma_lower",
            1,
            rusqlite::functions::FunctionFlags::SQLITE_UTF8
                | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
            |context| Ok(context.get::<String>(0)?.to_lowercase()),
        )
        .map_err(error)?;
        db.busy_timeout(Duration::from_secs(10)).map_err(error)?;
        db.execute_batch(include_str!("assets_schema.sql"))
            .map_err(error)?;
        let schema: u32 = db
            .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
                row.get(0)
            })
            .map_err(error)?;
        if schema > 3 {
            return Err("项目工作库版本高于当前应用，拒绝写入".into());
        }
        if schema < 2 {
            db.execute_batch(include_str!("shots_schema.sql"))
                .map_err(error)?;
        }
        if schema < 3 {
            db.execute_batch(include_str!("revisions_schema.sql"))
                .map_err(error)?;
        }
        let transaction = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        transaction
            .execute(
                "INSERT OR IGNORE INTO project_meta VALUES(?1,0)",
                [project_id],
            )
            .map_err(error)?;
        transaction
            .execute(
                "INSERT OR REPLACE INTO project_settings VALUES(?1,?2)",
                params![
                    project_id,
                    serde_json::to_string(&project.manifest.settings).map_err(error)?
                ],
            )
            .map_err(error)?;
        transaction
            .execute(
                "INSERT OR REPLACE INTO storage_locations VALUES(?1,?2)",
                params![project_id, project.root],
            )
            .map_err(error)?;
        if project.available {
            self.sync_assets(&transaction, &project)?;
        }
        transaction.commit().map_err(error)?;
        Ok((project, db))
    }
    fn sync_assets(&self, db: &Connection, project: &Project) -> Result<()> {
        let root = fs::canonicalize(&project.root).map_err(error)?;
        let metadata = directory(&root, ".lumalab/metadata", false)?;
        let location = metadata.join("assets");
        let revision: u64 = db
            .query_row(
                "SELECT revision FROM project_meta WHERE project_id=?1",
                [&project.manifest.project_id],
                |r| r.get(0),
            )
            .map_err(error)?;
        if !location.exists() {
            if revision > 0 {
                return Err("项目资产快照缺失，保留本机工作库；请恢复完整项目目录".into());
            }
            return Ok(());
        }
        let location = directory(&root, SNAPSHOTS, false)?;
        let mut snapshots = Vec::new();
        for item in fs::read_dir(location).map_err(error)? {
            let entry = item.map_err(error)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("snapshot-") && name.ends_with(".json") {
                snapshots.push((name, entry.path()));
            }
            if snapshots.len() > 10000 {
                return Err("快照数量超过当前版本限制，请先备份并管理历史快照".into());
            }
        }
        snapshots.sort_by(|a, b| a.0.cmp(&b.0));
        let Some((name, path)) = snapshots.last() else {
            if revision > 0 {
                return Err("资产快照缺失，拒绝回退到空数据".into());
            }
            return Ok(());
        };
        let meta = fs::symlink_metadata(path).map_err(error)?;
        if !meta.is_file() || meta.len() > MAX_SNAPSHOT {
            return Err("资产快照必须是有界普通文件".into());
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .map_err(error)?
            .take(MAX_SNAPSHOT + 1)
            .read_to_end(&mut bytes)
            .map_err(error)?;
        if bytes.len() as u64 > MAX_SNAPSHOT {
            return Err("资产快照过大".into());
        }
        let envelope: Envelope = serde_json::from_slice(&bytes).map_err(error)?;
        let snapshot = envelope.payload;
        if envelope.checksum != digest(&serde_json::to_vec(&snapshot).map_err(error)?)
            || ![1, 2, 3].contains(&snapshot.schema_version)
            || (snapshot.schema_version == 1 && !snapshot.shots.is_empty())
            || (snapshot.schema_version < 3 && !snapshot.revision_plans.is_empty())
            || snapshot.project_id != project.manifest.project_id
            || !name.starts_with(&format!("snapshot-{:020}-", snapshot.revision))
            || snapshot.assets.len() > 10000
            || snapshot.audit.len() > 100000
        {
            return Err("资产快照校验失败或项目身份不符，拒绝恢复".into());
        }
        if snapshot.revision < revision {
            return Err("项目快照落后于本机工作库，拒绝静默回滚".into());
        }
        if snapshot.schema_version < 3 && db.query_row(
            "SELECT EXISTS(SELECT 1 FROM revision_plans WHERE project_id=?1)",
            [&snapshot.project_id], |row| row.get::<_, bool>(0),
        ).map_err(error)? {
            return Err("旧格式快照缺少已保存修订计划，拒绝清空本机计划".into());
        }
        if snapshot.revision == revision {
            return Ok(());
        }
        for asset in &snapshot.assets {
            validate_asset(asset, &snapshot.project_id)?;
            for version in &asset.versions {
                self.verify_version(project, version)?;
            }
        }
        crate::shots::validate_shots(&snapshot.shots, &snapshot.project_id, &snapshot.assets)?;
        crate::shots::verify_snapshot_frames(project, &snapshot.shots, &snapshot.assets)?;
        crate::revisions::validate_plans(&snapshot.revision_plans, &snapshot.project_id, &snapshot.shots, &snapshot.assets)?;
        crate::revisions::clear_plans(db, &snapshot.project_id)?;
        crate::shots::clear_shots(db, &snapshot.project_id)?;
        db.execute(
            "DELETE FROM canonical_bindings WHERE project_id=?1",
            [&snapshot.project_id],
        )
        .map_err(error)?;
        db.execute(
            "DELETE FROM asset_versions WHERE project_id=?1",
            [&snapshot.project_id],
        )
        .map_err(error)?;
        db.execute(
            "DELETE FROM assets WHERE project_id=?1",
            [&snapshot.project_id],
        )
        .map_err(error)?;
        db.execute(
            "DELETE FROM audit_logs WHERE project_id=?1",
            [&snapshot.project_id],
        )
        .map_err(error)?;
        for asset in &snapshot.assets {
            insert_asset(db, asset)?;
        }
        crate::shots::insert_shots(db, &snapshot.shots)?;
        crate::revisions::insert_plans(db, &snapshot.revision_plans)?;
        for row in snapshot.audit {
            db.execute(
                "INSERT INTO audit_logs VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    row.id,
                    snapshot.project_id,
                    row.operation,
                    row.asset_id,
                    row.version,
                    row.created_at
                ],
            )
            .map_err(error)?;
        }
        db.execute(
            "UPDATE project_meta SET revision=?2 WHERE project_id=?1",
            params![snapshot.project_id, snapshot.revision],
        )
        .map_err(error)?;
        Ok(())
    }
    fn snapshot_assets(&self, db: &Connection, project: &Project) -> Result<()> {
        let project_id = &project.manifest.project_id;
        let revision: u64 = db
            .query_row(
                "SELECT revision+1 FROM project_meta WHERE project_id=?1",
                [project_id],
                |row| row.get(0),
            )
            .map_err(error)?;
        let payload = Snapshot {
            schema_version: 3,
            project_id: project_id.clone(),
            revision,
            settings: project.manifest.settings.clone(),
            assets: all_assets(db, project_id)?,
            audit: audit_rows(db, project_id)?,
            shots: crate::shots::all_shots(db, project_id)?,
            revision_plans: crate::revisions::all_plans(db, project_id)?,
        };
        crate::revisions::validate_plans(&payload.revision_plans, project_id, &payload.shots, &payload.assets)?;
        if payload.assets.len() > 10000 || payload.audit.len() > 100000 || payload.revision_plans.len() > 1000 {
            return Err("资产或审计记录超过当前快照容量，操作未提交".into());
        }
        let checksum = digest(&serde_json::to_vec(&payload).map_err(error)?);
        let bytes = serde_json::to_vec(&Envelope { checksum, payload }).map_err(error)?;
        if bytes.len() as u64 > MAX_SNAPSHOT {
            return Err("资产元数据超过16MiB快照限制，操作未提交".into());
        }
        let root = fs::canonicalize(&project.root).map_err(error)?;
        let destination = directory(&root, SNAPSHOTS, true)?;
        let mut count = 0;
        for entry in fs::read_dir(&destination).map_err(error)? {
            let name = entry.map_err(error)?.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("snapshot-") && name.ends_with(".json") {
                count += 1;
            }
        }
        if count >= 10000 {
            return Err("已达到10000份快照上限；请先备份并管理历史快照".into());
        }
        let nonce = Uuid::new_v4();
        let temporary = destination.join(format!(".{nonce}.tmp"));
        let target = destination.join(format!("snapshot-{revision:020}-{nonce}.json"));
        write_new(&temporary, &bytes)?;
        // Recheck the registered project's identity and directory boundary before publication.
        self.resolve(project_id, SNAPSHOTS)?;
        directory(&root, SNAPSHOTS, false)?;
        publish(&temporary, &target)?;
        db.execute(
            "UPDATE project_meta SET revision=?2 WHERE project_id=?1",
            params![project_id, revision],
        )
        .map_err(error)?;
        Ok(())
    }
    pub(crate) fn mutate_asset<T>(
        &self,
        project_id: &str,
        work: impl FnOnce(&Connection, &Project) -> Result<T>,
    ) -> Result<T> {
        let (project, mut db) = self.asset_connection(project_id)?;
        if !project.available {
            return Err("项目存储离线，资产索引已保留".into());
        }
        let transaction = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(error)?;
        self.sync_assets(&transaction, &project)?;
        let result = work(&transaction, &project)?;
        self.snapshot_assets(&transaction, &project)?;
        transaction
            .commit()
            .map_err(|e| format!("快照已持久化，但本机索引提交失败；下次打开将恢复：{e}"))?;
        Ok(result)
    }
    pub fn list_assets(
        &self,
        project_id: &str,
        offset: usize,
        limit: usize,
        query: &str,
        asset_type: &str,
    ) -> Result<AssetPage> {
        if limit == 0 || limit > 100 || query.len() > 240 {
            return Err("资产分页或搜索参数无效（每页1–100）".into());
        }
        if !asset_type.is_empty() {
            category(asset_type)?;
        }
        let offset = i64::try_from(offset).map_err(|_| "分页偏移过大")?;
        let (_, mut db) = self.asset_connection(project_id)?;
        let read = db.transaction().map_err(error)?;
        let query = query.to_lowercase();
        let total: usize = read.query_row(
            "SELECT COUNT(*) FROM assets WHERE project_id=?1 AND (?2='' OR asset_type=?2) AND instr(luma_lower(name || ' ' || description),?3)>0",
            params![project_id, asset_type, query], |row| row.get(0),
        ).map_err(error)?;
        let mut statement = read.prepare(
            "SELECT asset_id,asset_type,name,description,created_at,updated_at FROM assets WHERE project_id=?1 AND (?2='' OR asset_type=?2) AND instr(luma_lower(name || ' ' || description),?3)>0 ORDER BY created_at DESC,asset_id LIMIT ?4 OFFSET ?5",
        ).map_err(error)?;
        let assets = statement
            .query_map(
                params![project_id, asset_type, query, limit as i64, offset],
                |row| asset_row(row, project_id),
            )
            .map_err(error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(error)?;
        let items = assets
            .into_iter()
            .map(|asset| load_asset_children(&read, asset))
            .collect::<Result<Vec<_>>>()?;
        Ok(AssetPage { items, total })
    }
    pub fn get_asset(&self, project_id: &str, asset_id: &str) -> Result<Asset> {
        uuid(asset_id)?;
        let (_, mut db) = self.asset_connection(project_id)?;
        let read = db.transaction().map_err(error)?;
        asset_by_id(&read, project_id, asset_id)
    }
    pub fn import_asset(
        &self,
        project_id: &str,
        source: &Path,
        name: &str,
        asset_type: &str,
        description: &str,
        asset_id: Option<&str>,
    ) -> Result<Asset> {
        self.mutate_asset(project_id, |db, project| {
            self.import_asset_in(
                db,
                project,
                source,
                name,
                asset_type,
                description,
                asset_id,
                None,
            )
        })
    }
    pub(crate) fn import_asset_in(
        &self,
        db: &Connection,
        project: &Project,
        source: &Path,
        name: &str,
        asset_type: &str,
        description: &str,
        asset_id: Option<&str>,
        shot_directory: Option<&str>,
    ) -> Result<Asset> {
        let project_id = &project.manifest.project_id;
        if name.trim().is_empty()
            || name.len() > 240
            || name.chars().any(char::is_control)
            || description.len() > 4096
        {
            return Err("资产名称或说明无效".into());
        }
        let category = category(asset_type)?;
        let extension = source
            .extension()
            .and_then(|part| part.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let extension = match extension.as_str() {
            "png" => "png",
            "jpg" | "jpeg" => "jpg",
            _ => return Err("当前支持PNG和JPEG图片".into()),
        };
        if !fs::symlink_metadata(source).map_err(error)?.is_file() {
            return Err("导入来源必须是普通图片文件，不能是符号链接".into());
        }
        let existing = asset_id
            .map(|id| {
                uuid(id)?;
                asset_by_id(db, project_id, id)
            })
            .transpose()?;
        if existing
            .as_ref()
            .is_some_and(|asset| asset.asset_type != asset_type)
        {
            return Err("新版本分类必须与原资产一致".into());
        }
        let id = existing
            .as_ref()
            .map(|asset| asset.asset_id.clone())
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let version = existing
            .as_ref()
            .map(|asset| asset.versions.len() as u32 + 1)
            .unwrap_or(1);
        if version > 100 {
            return Err("当前每项资产最多100个版本".into());
        }
        let root = fs::canonicalize(&project.root).map_err(error)?;
        let relative_dir = shot_directory
            .map(|path| format!("{path}/{id}"))
            .unwrap_or_else(|| format!("02_Assets/{category}/{id}"));
        let relative_dir = crate::layout::path(&relative_dir, project.manifest.chinese_paths);
        let destination = directory(&root, &relative_dir, true)?;
        let nonce = Uuid::new_v4();
        let temporary = destination.join(format!(".{nonce}.source.{extension}"));
        let thumbnail_temp = destination.join(format!(".{nonce}.thumb.jpg"));
        let result = (|| {
            let mut input = fs::File::open(source).map_err(error)?;
            let initial = input.metadata().map_err(error)?;
            if !initial.is_file() || initial.len() == 0 || initial.len() > MAX_FILE {
                return Err("来源必须为不超过256MiB的普通图片".into());
            }
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .map_err(error)?;
            let mut hasher = Sha256::new();
            let mut size = 0;
            let mut buffer = [0; 65536];
            loop {
                let count = input.read(&mut buffer).map_err(error)?;
                if count == 0 {
                    break;
                }
                size += count as u64;
                if size > MAX_FILE {
                    return Err("图片超过256MiB".into());
                }
                output.write_all(&buffer[..count]).map_err(error)?;
                hasher.update(&buffer[..count]);
            }
            output.sync_all().map_err(error)?;
            let checksum = format!("{:x}", hasher.finalize());
            let after = input.metadata().map_err(error)?;
            if after.len() != initial.len()
                || after.modified().ok() != initial.modified().ok()
                || size != initial.len()
                || hash(&temporary, MAX_FILE)?.0 != checksum
            {
                return Err("导入过程中来源发生变化或复制校验失败".into());
            }
            let duplicate: Option<String> = db
                .query_row(
                    "SELECT asset_id FROM asset_versions WHERE project_id=?1 AND checksum=?2",
                    params![project_id, checksum],
                    |row| row.get(0),
                )
                .optional()
                .map_err(error)?;
            if let Some(existing) = duplicate {
                return Err(format!(
                    "此图片已导入，已有资产 ID：{existing}；没有创建重复版本"
                ));
            }
            let metadata = Command::new("/usr/bin/sips")
                .args(["-g", "pixelWidth", "-g", "pixelHeight", "-g", "format"])
                .arg(&temporary)
                .output()
                .map_err(error)?;
            if !metadata.status.success() {
                return Err("无法解码图片".into());
            }
            let text = String::from_utf8_lossy(&metadata.stdout);
            let format = text
                .lines()
                .find_map(|line| line.trim().strip_prefix("format:"))
                .map(str::trim);
            if format != Some(if extension == "png" { "png" } else { "jpeg" }) {
                return Err("文件真实格式必须与PNG/JPEG扩展名一致".into());
            }
            let dimension = |key: &str| {
                text.lines()
                    .find_map(|line| line.trim().strip_prefix(key)?.trim().parse::<u32>().ok())
                    .ok_or("无法读取图片尺寸")
            };
            let width = dimension("pixelWidth:")?;
            let height = dimension("pixelHeight:")?;
            if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 100_000_000 {
                return Err("图片尺寸无效或超过一亿像素限制".into());
            }
            let converted = Command::new("/usr/bin/sips")
                .args(["-s", "format", "jpeg", "-Z", "320"])
                .arg(&temporary)
                .arg("--out")
                .arg(&thumbnail_temp)
                .output()
                .map_err(error)?;
            if !converted.status.success() {
                return Err("真实图片解码或缩略图生成失败".into());
            }
            fs::File::open(&thumbnail_temp)
                .map_err(error)?
                .sync_all()
                .map_err(error)?;
            let (thumbnail_checksum, _) = hash(&thumbnail_temp, 512 * 1024)?;
            let (filename, thumbname) = if project.manifest.chinese_paths {
                (format!("版本{version:03}-{nonce}.{extension}"), format!("版本{version:03}-{nonce}.缩略图.jpg"))
            } else {
                (format!("V{version:03}-{nonce}.{extension}"), format!("V{version:03}-{nonce}.thumb.jpg"))
            };
            directory(&root, &relative_dir, false)?;
            self.resolve(project_id, &relative_dir)?;
            publish(&temporary, &destination.join(&filename))?;
            publish(&thumbnail_temp, &destination.join(&thumbname))?;
            let timestamp = now();
            let v = AssetVersion {
                version,
                relative_path: format!("{relative_dir}/{filename}"),
                thumbnail_path: format!("{relative_dir}/{thumbname}"),
                checksum,
                thumbnail_checksum,
                status: "DRAFT".into(),
                created_at: timestamp.clone(),
                width,
                height,
                byte_size: size,
            };
            if existing.is_none() {
                db.execute(
                    "INSERT INTO assets VALUES(?1,?2,?3,?4,?5,?6,?6)",
                    params![project_id, id, asset_type, name, description, timestamp],
                )
                .map_err(error)?;
            }
            db.execute(
                "INSERT INTO asset_versions VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![
                    project_id,
                    id,
                    v.version,
                    v.relative_path,
                    v.thumbnail_path,
                    v.checksum,
                    v.thumbnail_checksum,
                    v.status,
                    v.created_at,
                    v.width,
                    v.height,
                    v.byte_size
                ],
            )
            .map_err(error)?;
            db.execute(
                "UPDATE assets SET updated_at=?3 WHERE project_id=?1 AND asset_id=?2",
                params![project_id, id, timestamp],
            )
            .map_err(error)?;
            audit(db, project_id, "import_asset", &id, version)?;
            asset_by_id(db, project_id, &id)
        })();
        // Only remove our own unpublished staging files; published files are never removed.
        for path in [&temporary, &thumbnail_temp] {
            if path.exists() {
                let _ = fs::remove_file(path);
            }
        }
        result
    }
    pub fn set_asset_status(
        &self,
        project_id: &str,
        asset_id: &str,
        version: u32,
        status: &str,
    ) -> Result<Asset> {
        self.mutate_asset(project_id, |db, project| {
            let asset = asset_by_id(db, project_id, asset_id)?;
            let current = asset.versions.iter().find(|v| v.version == version).ok_or("资产版本不存在")?;
            let allowed = matches!(
                (current.status.as_str(), status),
                ("DRAFT", "REVIEW") | ("REVIEW", "APPROVED") | ("REVIEW", "DRAFT")
                    | ("APPROVED", "LOCKED") | ("DRAFT" | "REVIEW" | "APPROVED", "ARCHIVED")
            );
            if !allowed {
                return Err("不允许此状态变更；锁定版本不可直接修改，审核须逐步进行".into());
            }
            // Archival/rejection also require intact files; status changes cannot hide damage.
            self.verify_version(project, current)?;
            db.execute("UPDATE asset_versions SET status=?4 WHERE project_id=?1 AND asset_id=?2 AND version=?3", params![project_id, asset_id, version, status]).map_err(error)?;
            db.execute("UPDATE assets SET updated_at=?3 WHERE project_id=?1 AND asset_id=?2", params![project_id, asset_id, now()]).map_err(error)?;
            audit(db, project_id, &format!("status:{}->{status}", current.status), asset_id, version)?;
            asset_by_id(db, project_id, asset_id)
        })
    }
    pub fn set_canonical_asset(
        &self,
        project_id: &str,
        asset_id: &str,
        version: u32,
        attribute: &str,
    ) -> Result<Asset> {
        if !ATTRIBUTES.contains(&attribute) {
            return Err("权威属性无效".into());
        }
        self.mutate_asset(project_id, |db, project| {
            let asset = asset_by_id(db, project_id, asset_id)?;
            let selected = asset.versions.iter().find(|v| v.version == version).ok_or("资产版本不存在")?;
            if !["APPROVED", "LOCKED"].contains(&selected.status.as_str()) {
                return Err("只有已批准或锁定版本可以显式设为权威来源".into());
            }
            self.verify_version(project, selected)?;
            db.execute("INSERT INTO canonical_bindings VALUES(?1,?2,?3,?4) ON CONFLICT(project_id,asset_id,attribute) DO UPDATE SET version=excluded.version", params![project_id, asset_id, attribute, version]).map_err(error)?;
            audit(db, project_id, &format!("canonical:{attribute}"), asset_id, version)?;
            asset_by_id(db, project_id, asset_id)
        })
    }
    pub(crate) fn verify_version(
        &self,
        project: &Project,
        version: &AssetVersion,
    ) -> Result<(PathBuf, PathBuf)> {
        if !project.available {
            return Err("项目存储离线，资产索引已保留".into());
        }
        let root = fs::canonicalize(&project.root).map_err(error)?;
        let source = file(&root, &version.relative_path)?;
        let thumbnail = file(&root, &version.thumbnail_path)?;
        self.resolve(&project.manifest.project_id, &version.relative_path)?;
        self.resolve(&project.manifest.project_id, &version.thumbnail_path)?;
        let (checksum, size) = hash(&source, MAX_FILE)?;
        if checksum != version.checksum
            || size != version.byte_size
            || hash(&thumbnail, 512 * 1024)?.0 != version.thumbnail_checksum
        {
            return Err("资产或缩略图完整性校验失败；未更改索引或历史版本".into());
        }
        Ok((source, thumbnail))
    }
    pub fn resolve_asset(
        &self,
        project_id: &str,
        asset_id: &str,
        version: u32,
    ) -> Result<ResolvedAsset> {
        let (project, mut db) = self.asset_connection(project_id)?;
        let read = db.transaction().map_err(error)?;
        let asset = asset_by_id(&read, project_id, asset_id)?;
        let selected = asset
            .versions
            .iter()
            .find(|v| v.version == version)
            .ok_or("资产版本不存在")?;
        let (target, _) = self.verify_version(&project, selected)?;
        Ok(ResolvedAsset {
            path: target.to_string_lossy().into(),
            checksum: selected.checksum.clone(),
            status: selected.status.clone(),
            version,
        })
    }
    pub fn asset_preview(&self, project_id: &str, asset_id: &str, version: u32) -> Result<String> {
        let (project, mut db) = self.asset_connection(project_id)?;
        let read = db.transaction().map_err(error)?;
        let asset = asset_by_id(&read, project_id, asset_id)?;
        let selected = asset
            .versions
            .iter()
            .find(|v| v.version == version)
            .ok_or("资产版本不存在")?;
        let (_, thumbnail) = self.verify_version(&project, selected)?;
        let mut bytes = Vec::new();
        fs::File::open(thumbnail)
            .map_err(error)?
            .take(512 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(error)?;
        if bytes.len() > 512 * 1024 || digest(&bytes) != selected.thumbnail_checksum {
            return Err("缩略图过大或读取时发生变化".into());
        }
        Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)))
    }
}
pub(crate) fn asset_by_id(db: &Connection, project_id: &str, asset_id: &str) -> Result<Asset> {
    uuid(asset_id)?;
    let asset = db.query_row(
        "SELECT asset_id,asset_type,name,description,created_at,updated_at FROM assets WHERE project_id=?1 AND asset_id=?2",
        params![project_id, asset_id], |row| asset_row(row, project_id),
    ).optional().map_err(error)?.ok_or("资产不存在或不属于当前项目")?;
    load_asset_children(db, asset)
}
pub(crate) fn audit(
    db: &Connection,
    project_id: &str,
    operation: &str,
    asset_id: &str,
    version: u32,
) -> Result<()> {
    db.execute("INSERT INTO audit_logs(project_id,operation,asset_id,version,created_at) VALUES(?1,?2,?3,?4,?5)",params![project_id,operation,asset_id,version,now()]).map_err(error)?;
    Ok(())
}

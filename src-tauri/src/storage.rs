use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, String>;
const DIRECTORIES: &[&str] = &[
    ".lumalab/metadata",
    ".lumalab/checkpoints",
    ".lumalab/logs",
    ".lumalab/backups",
    "00_Project",
    "01_Visual_Bible",
    "02_Assets/Characters",
    "02_Assets/Costumes",
    "02_Assets/Props",
    "02_Assets/Locations",
    "02_Assets/References",
    "03_Storyboards",
    "04_Shots",
    "05_Animatic",
    "06_Audio",
    "07_Editing",
    "08_Delivery",
    "09_Archive",
];
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub project_type: String,
    pub aspect_ratio: String,
    pub fps: f64,
    pub width: u32,
    pub height: u32,
    pub template: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    #[serde(default)]
    pub chinese_paths: bool,
    pub project_id: String,
    pub name: String,
    pub created_at: String,
    pub settings: Settings,
}
#[derive(Debug, Serialize)]
pub struct Project {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub root: String,
    pub available: bool,
    pub last_opened: String,
}
#[derive(Clone)]
pub struct Storage {
    database: PathBuf,
}
impl Storage {
    pub(crate) fn local_directory(&self) -> &Path {
        self.database
            .parent()
            .expect("workspace database has a parent")
    }
    pub fn new(directory: &Path) -> Result<Self> {
        fs::create_dir_all(directory).map_err(err)?;
        let service = Self {
            database: directory.join("workspace.sqlite3"),
        };
        let db = service.connect()?;
        db.execute_batch(include_str!("schema.sql")).map_err(err)?;
        Ok(service)
    }
    fn connect(&self) -> Result<Connection> {
        let db = Connection::open(&self.database).map_err(err)?;
        db.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(err)?;
        db.execute_batch("PRAGMA foreign_keys=ON;").map_err(err)?;
        Ok(db)
    }
    pub fn create(&self, parent: &Path, name: &str, settings: Settings) -> Result<Project> {
        validate_name(name)?;
        validate_settings(&settings)?;
        let parent = fs::canonicalize(parent).map_err(err)?;
        if !parent.is_dir() {
            return Err("请选择现有文件夹".into());
        }
        let root = parent.join(name);
        // create_dir reserves a new directory and never merges into existing user material.
        fs::create_dir(&root).map_err(err)?;
        let manifest = Manifest {
            schema_version: 1,
            chinese_paths: true,
            project_id: Uuid::new_v4().to_string(),
            name: name.into(),
            created_at: now(),
            settings,
        };
        for directory in DIRECTORIES {
            fs::create_dir_all(root.join(crate::layout::path(directory, manifest.chinese_paths)))
                .map_err(err)?;
        }
        let file = root.join(".lumalab/project.json");
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(file)
            .map_err(err)?;
        use std::io::Write;
        output
            .write_all(&serde_json::to_vec_pretty(&manifest).map_err(err)?)
            .map_err(err)?;
        output.sync_all().map_err(err)?;
        self.register(&root, None, "create_project")
    }
    pub fn open(&self, root: &Path, expected_id: Option<&str>) -> Result<Project> {
        self.register(root, expected_id, "open_project")
    }
    fn register(&self, root: &Path, expected_id: Option<&str>, operation: &str) -> Result<Project> {
        let root = fs::canonicalize(root).map_err(err)?;
        let manifest = read_manifest(&root)?;
        if expected_id.is_some_and(|id| id != manifest.project_id) {
            return Err("所选目录的项目 ID 不匹配".into());
        }
        let mut db = self.connect()?;
        let transaction = db.transaction().map_err(err)?;
        let previous: Option<String> = transaction
            .query_row(
                "SELECT root FROM projects WHERE project_id=?1",
                [&manifest.project_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(err)?;
        if let Some(previous) = previous {
            if Path::new(&previous) != root
                && read_manifest(Path::new(&previous))
                    .is_ok_and(|current| current.project_id == manifest.project_id)
            {
                return Err(
                    "同一项目 ID 在原位置仍可访问，请先完成整体迁移。副本不能作为独立项目打开"
                        .into(),
                );
            }
        }
        let opened = now();
        transaction.execute("INSERT INTO projects(project_id, name, root, manifest, last_opened) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(project_id) DO UPDATE SET name=excluded.name, root=excluded.root, manifest=excluded.manifest,last_opened=excluded.last_opened",
            params![manifest.project_id, manifest.name, root.to_string_lossy(), serde_json::to_string(&manifest).map_err(err)?, opened]).map_err(err)?;
        transaction
            .execute(
                "INSERT INTO audit_logs(project_id,operation,created_at) VALUES(?1,?2,?3)",
                params![manifest.project_id, operation, opened],
            )
            .map_err(err)?;
        transaction.commit().map_err(err)?;
        Ok(Project {
            manifest,
            root: root.to_string_lossy().into(),
            available: true,
            last_opened: opened,
        })
    }
    pub fn list(&self) -> Result<Vec<Project>> {
        let db = self.connect()?;
        let mut query = db
            .prepare("SELECT manifest,root,last_opened FROM projects ORDER BY last_opened DESC")
            .map_err(err)?;
        let rows = query
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(err)?;
        rows.map(|row| {
            let (json, root, last_opened) = row.map_err(err)?;
            let manifest: Manifest = serde_json::from_str(&json).map_err(err)?;
            let available = read_manifest(Path::new(&root))
                .is_ok_and(|current| current.project_id == manifest.project_id);
            Ok(Project {
                manifest,
                root,
                last_opened,
                available,
            })
        })
        .collect()
    }
    pub fn get(&self, id: &str) -> Result<Project> {
        self.list()?
            .into_iter()
            .find(|p| p.manifest.project_id == id)
            .ok_or("项目未登记".into())
    }
    pub fn resolve(&self, id: &str, relative: &str) -> Result<PathBuf> {
        let project = self.get(id)?;
        if !project.available {
            return Err("存储未连接或项目标识已变化，项目关联已保留".into());
        }
        let relative = Path::new(relative);
        if relative.as_os_str().is_empty()
            || relative.is_absolute()
            || relative
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err("项目相对路径无效".into());
        }
        let root = fs::canonicalize(project.root).map_err(err)?;
        let target = fs::canonicalize(root.join(relative)).map_err(err)?;
        if !target.starts_with(&root) {
            return Err("路径超出当前项目".into());
        }
        for ancestor in target.ancestors().take_while(|path| *path != root) {
            if read_manifest(ancestor).is_ok() {
                return Err("路径属于另一个项目，请使用该项目的 ID".into());
            }
        }
        Ok(target)
    }
}
use rusqlite::OptionalExtension;
fn read_manifest(root: &Path) -> Result<Manifest> {
    let path = root.join(".lumalab/project.json");
    let metadata = fs::symlink_metadata(&path).map_err(err)?;
    if !metadata.is_file() {
        return Err("项目清单必须是普通文件".into());
    }
    if metadata.len() > 65536 {
        return Err("项目清单过大".into());
    }
    let canonical_root = fs::canonicalize(root).map_err(err)?;
    if !fs::canonicalize(&path)
        .map_err(err)?
        .starts_with(canonical_root)
    {
        return Err("项目清单不能引用外部文件".into());
    }
    use std::io::Read;
    let mut contents = Vec::new();
    fs::File::open(path)
        .map_err(err)?
        .take(65537)
        .read_to_end(&mut contents)
        .map_err(err)?;
    if contents.len() > 65536 {
        return Err("项目清单过大".into());
    }
    let manifest: Manifest = serde_json::from_slice(&contents).map_err(err)?;
    if manifest.schema_version != 1 || Uuid::parse_str(&manifest.project_id).is_err() {
        return Err("项目格式不受支持".into());
    }
    validate_name(&manifest.name)?;
    validate_settings(&manifest.settings)?;
    Ok(manifest)
}
fn validate_settings(settings: &Settings) -> Result<()> {
    if !settings.fps.is_finite()
        || settings.fps <= 0.0
        || settings.fps > 240.0
        || settings.width == 0
        || settings.height == 0
        || settings.width > 16384
        || settings.height > 16384
        || !["film", "advertisement", "short", "other"].contains(&settings.project_type.as_str())
        || !["16:9", "9:16", "1:1", "2.39:1", "custom"].contains(&settings.aspect_ratio.as_str())
        || settings.template != "standard"
    {
        return Err("项目设置无效".into());
    }
    Ok(())
}
fn validate_name(name: &str) -> Result<()> {
    if name.trim().is_empty()
        || name != name.trim()
        || name.len() > 120
        || name == "."
        || name == ".."
        || name
            .chars()
            .any(|c| c == '/' || c == '\\' || c == ':' || c.is_control())
    {
        return Err("名称须为 1–120 字节且不能包含路径分隔符、控制字符或首尾空格".into());
    }
    Ok(())
}
fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}
fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> Settings {
        Settings {
            project_type: "film".into(),
            aspect_ratio: "16:9".into(),
            fps: 24.0,
            width: 1920,
            height: 1080,
            template: "standard".into(),
        }
    }
    #[test]
    fn isolated_projects_reopen_and_migrate() {
        let local = tempfile::tempdir().unwrap();
        let disk_a = tempfile::tempdir().unwrap();
        let disk_b = tempfile::tempdir().unwrap();
        let service = Storage::new(local.path()).unwrap();
        let a = service.create(disk_a.path(), "Film A", settings()).unwrap();
        let b = service.create(disk_b.path(), "Film B", settings()).unwrap();
        assert_ne!(a.manifest.project_id, b.manifest.project_id);
        assert!(service.create(disk_a.path(), "Film A", settings()).is_err());
        assert!(service
            .create(disk_a.path(), "../escape", settings())
            .is_err());
        let service = Storage::new(local.path()).unwrap();
        assert_eq!(service.list().unwrap().len(), 2);
        assert!(service
            .resolve(&a.manifest.project_id, "../Film B")
            .is_err());
        let moved = disk_b.path().join("Migrated A");
        fs::rename(&a.root, &moved).unwrap();
        assert!(!service.get(&a.manifest.project_id).unwrap().available);
        assert!(service.open(&moved, Some(&b.manifest.project_id)).is_err());
        service.open(&moved, Some(&a.manifest.project_id)).unwrap();
        assert_eq!(
            service
                .resolve(&a.manifest.project_id, "02_资产库/人物")
                .unwrap(),
            fs::canonicalize(moved.join("02_资产库/人物")).unwrap()
        );
        assert_eq!(service.list().unwrap().len(), 2);
    }
    #[test]
    fn rejects_symlink_escape_and_keeps_offline_index() {
        let local = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        let service = Storage::new(local.path()).unwrap();
        let a = service.create(disk.path(), "A", settings()).unwrap();
        std::os::unix::fs::symlink(external.path(), Path::new(&a.root).join("escape")).unwrap();
        assert!(service.resolve(&a.manifest.project_id, "escape").is_err());
        fs::rename(&a.root, disk.path().join("offline")).unwrap();
        assert!(!service.list().unwrap()[0].available);
        assert!(service
            .resolve(&a.manifest.project_id, "00_项目资料")
            .is_err());
        assert_eq!(service.list().unwrap().len(), 1);
    }
    #[test]
    fn imports_project_on_fresh_local_registry() {
        let registry_a = tempfile::tempdir().unwrap();
        let registry_b = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let original = Storage::new(registry_a.path())
            .unwrap()
            .create(disk.path(), "Portable", settings())
            .unwrap();
        let fresh = Storage::new(registry_b.path()).unwrap();
        let reopened = fresh.open(Path::new(&original.root), None).unwrap();
        assert_eq!(reopened.manifest.project_id, original.manifest.project_id);
        assert_eq!(reopened.manifest.settings.width, 1920);
        assert_eq!(fresh.list().unwrap().len(), 1);
    }
    #[test]
    fn invalid_settings_and_names_do_not_create_directories() {
        let local = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let service = Storage::new(local.path()).unwrap();
        let mut invalid = settings();
        invalid.fps = f64::NAN;
        assert!(service.create(disk.path(), "Invalid", invalid).is_err());
        for name in ["", ".", "..", "a/b", "a\\b", " a", "a:"] {
            assert!(service.create(disk.path(), name, settings()).is_err());
        }
        assert_eq!(fs::read_dir(disk.path()).unwrap().count(), 0);
        assert!(service.list().unwrap().is_empty());
    }
    #[test]
    fn corrupt_manifest_does_not_erase_cached_project() {
        let local = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let service = Storage::new(local.path()).unwrap();
        let project = service.create(disk.path(), "A", settings()).unwrap();
        fs::write(
            Path::new(&project.root).join(".lumalab/project.json"),
            b"broken",
        )
        .unwrap();
        assert!(service.open(Path::new(&project.root), None).is_err());
        let projects = service.list().unwrap();
        assert_eq!(projects.len(), 1);
        assert!(!projects[0].available);
        assert_eq!(projects[0].manifest.project_id, project.manifest.project_id);
    }
    #[test]
    fn rejects_empty_and_cross_project_paths() {
        let local = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let service = Storage::new(local.path()).unwrap();
        let a = service.create(disk.path(), "A", settings()).unwrap();
        let b = service.create(disk.path(), "B", settings()).unwrap();
        for relative in ["", ".", "../B", &b.root] {
            assert!(service.resolve(&a.manifest.project_id, relative).is_err());
        }
        std::os::unix::fs::symlink(&b.root, Path::new(&a.root).join("other_project")).unwrap();
        assert!(service
            .resolve(
                &a.manifest.project_id,
                "other_project/.lumalab/project.json"
            )
            .is_err());
    }
    #[test]
    fn nested_projects_require_their_own_id() {
        let local = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let service = Storage::new(local.path()).unwrap();
        let outer = service.create(disk.path(), "Outer", settings()).unwrap();
        let inner = service
            .create(Path::new(&outer.root), "Inner", settings())
            .unwrap();
        assert!(service
            .resolve(&outer.manifest.project_id, "Inner/00_项目资料")
            .is_err());
        assert!(service
            .resolve(&outer.manifest.project_id, "Inner/.lumalab/project.json")
            .is_err());
        assert!(service
            .resolve(&inner.manifest.project_id, "00_项目资料")
            .is_ok());
    }
    #[test]
    fn relocates_when_old_location_belongs_to_another_project() {
        let local = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let service = Storage::new(local.path()).unwrap();
        let a = service.create(disk.path(), "A", settings()).unwrap();
        let b = service.create(disk.path(), "B", settings()).unwrap();
        let moved = disk.path().join("Moved A");
        fs::rename(&a.root, &moved).unwrap();
        fs::rename(&b.root, &a.root).unwrap();
        let reopened = service.open(&moved, Some(&a.manifest.project_id)).unwrap();
        assert_eq!(reopened.manifest.project_id, a.manifest.project_id);
        assert_eq!(service.list().unwrap().len(), 2);
        assert!(!service.get(&b.manifest.project_id).unwrap().available);
    }
    #[test]
    fn rejects_invalid_manifests_without_registering_projects() {
        let local = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let registry = tempfile::tempdir().unwrap();
        let original = Storage::new(local.path())
            .unwrap()
            .create(disk.path(), "A", settings())
            .unwrap();
        let service = Storage::new(registry.path()).unwrap();
        let root = Path::new(&original.root);
        let path = root.join(".lumalab/project.json");
        let bytes = fs::read(&path).unwrap();
        for contents in [vec![b' '; 65537], b"{}".to_vec()] {
            fs::write(&path, contents).unwrap();
            assert!(service.open(root, None).is_err());
        }
        let mut manifest: Manifest = serde_json::from_slice(&bytes).unwrap();
        manifest.schema_version = 2;
        fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        assert!(service.open(root, None).is_err());
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("/dev/null", &path).unwrap();
        assert!(service.open(root, None).is_err());
        assert!(service.list().unwrap().is_empty());
    }
    #[test]
    fn audit_distinguishes_creation_and_opening() {
        let local = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let service = Storage::new(local.path()).unwrap();
        let project = service.create(disk.path(), "A", settings()).unwrap();
        assert!(service
            .open(Path::new(&project.root), Some(&Uuid::new_v4().to_string()))
            .is_err());
        service.open(Path::new(&project.root), None).unwrap();
        let db = service.connect().unwrap();
        let mut query = db
            .prepare("SELECT operation FROM audit_logs WHERE project_id=?1 ORDER BY id")
            .unwrap();
        let operations: Vec<String> = query
            .query_map([&project.manifest.project_id], |row| row.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(operations, ["create_project", "open_project"]);
    }
    #[test]
    fn rejects_duplicate_id_at_live_location() {
        let local = tempfile::tempdir().unwrap();
        let disk = tempfile::tempdir().unwrap();
        let service = Storage::new(local.path()).unwrap();
        let a = service.create(disk.path(), "A", settings()).unwrap();
        let copy = disk.path().join("copy");
        fs::create_dir_all(copy.join(".lumalab")).unwrap();
        fs::copy(
            Path::new(&a.root).join(".lumalab/project.json"),
            copy.join(".lumalab/project.json"),
        )
        .unwrap();
        assert!(service.open(&copy, None).is_err());
        assert_eq!(service.list().unwrap().len(), 1);
    }
}

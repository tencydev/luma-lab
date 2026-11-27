use crate::assets::{
    self, asset_by_id, audit, directory, file, load_asset_children, now, uuid, Asset, AssetPage,
};
use crate::storage::{Project, Storage};
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    io::Read,
    path::Path,
    process::Command,
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, String>;
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub attribute: String,
    pub asset_id: String,
    pub asset_version: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Mask {
    pub asset_id: String,
    pub asset_version: u32,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ShotObject {
    pub object_id: String,
    pub name: String,
    pub role: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub z_index: i32,
    pub bindings: Vec<Binding>,
    pub mask: Option<Mask>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShotVersion {
    pub version: u32,
    pub base_asset_id: String,
    pub base_asset_version: u32,
    pub width: u32,
    pub height: u32,
    pub camera_note: String,
    pub status: String,
    pub created_at: String,
    pub objects: Vec<ShotObject>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub project_id: String,
    pub shot_id: String,
    pub code: String,
    pub title: String,
    pub current_version: Option<u32>,
    pub base_asset_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub versions: Vec<ShotVersion>,
}
#[derive(Debug, Serialize)]
pub struct ShotReferenceFile {
    pub asset_id: String,
    pub asset_version: u32,
    pub asset_type: String,
    pub name: String,
    pub status: String,
    pub relative_path: String,
    pub path: String,
    pub checksum: String,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
}
#[derive(Debug, Serialize)]
pub struct ShotReferenceBundle {
    pub schema_version: u32,
    pub project_id: String,
    pub project_name: String,
    pub project_revision: u64,
    pub shot_id: String,
    pub code: String,
    pub title: String,
    pub reference_policy: &'static str,
    pub source: ShotVersion,
    pub files: Vec<ShotReferenceFile>,
}
#[derive(Serialize)]
pub struct ShotSummary {
    pub shot_id: String,
    pub code: String,
    pub title: String,
    pub current_version: Option<u32>,
    pub latest_version: Option<u32>,
    pub version_count: u32,
    pub display_version: Option<u32>,
    pub base_asset_id: Option<String>,
    pub base_asset_version: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub status: Option<String>,
}
#[derive(Serialize)]
pub struct ShotPage {
    pub items: Vec<ShotSummary>,
    pub total: usize,
}
#[derive(Serialize)]
pub struct ShotReference {
    pub shot_id: String,
    pub code: String,
    pub title: String,
    pub shot_versions: Vec<u32>,
}
#[derive(Serialize)]
pub struct ReferencePage {
    pub items: Vec<ShotReference>,
    pub total: usize,
}

pub(crate) fn validate_code(code: &str) -> Result<()> {
    if !(4..=6).contains(&code.len())
        || !code.starts_with('S')
        || !code.as_bytes()[1..].iter().all(u8::is_ascii_digit)
    {
        return Err("镜头短码须为 S 加3–5位数字，例如 S012".into());
    }
    Ok(())
}
fn text(value: &str, maximum: usize) -> Result<()> {
    if value.trim().is_empty() || value.len() > maximum || value.chars().any(char::is_control) {
        return Err("名称为空、过长或包含控制字符".into());
    }
    Ok(())
}
fn compatible(attribute: &str, kind: &str) -> bool {
    match attribute {
        "identity" | "face" | "hair" => kind == "Character",
        "costume" => kind == "Costume",
        "shape" => kind == "Prop",
        "architecture" => kind == "Location",
        "environment" => ["Location", "Environment"].contains(&kind),
        "reference" => !["Mask", "ShotImage"].contains(&kind),
        _ => false,
    }
}
fn asset_version<'a>(
    assets: &'a HashMap<&str, &Asset>,
    id: &str,
    version: u32,
) -> Result<(&'a Asset, &'a assets::AssetVersion)> {
    let asset = *assets.get(id).ok_or("镜头引用资产不存在或不属于当前项目")?;
    let selected = asset
        .versions
        .iter()
        .find(|v| v.version == version)
        .ok_or("镜头引用资产版本不存在")?;
    Ok((asset, selected))
}
fn validate_version(shot: &Shot, v: &ShotVersion, assets: &HashMap<&str, &Asset>) -> Result<()> {
    if v.version == 0
        || v.version > 100
        || v.camera_note.len() > 4096
        || v.objects.len() > 32
        || !["DRAFT", "REVIEW", "APPROVED", "LOCKED", "ARCHIVED"].contains(&v.status.as_str())
    {
        return Err("镜头版本字段或数量无效".into());
    }
    let (base, image) = asset_version(assets, &v.base_asset_id, v.base_asset_version)?;
    if base.asset_type != "ShotImage"
        || shot.base_asset_id.as_deref() != Some(&v.base_asset_id)
        || image.width != v.width
        || image.height != v.height
        || image.status == "ARCHIVED"
    {
        return Err("镜头底图类型、尺寸或所属关系无效".into());
    }
    let mut ids = HashSet::new();
    for object in &v.objects {
        uuid(&object.object_id)?;
        text(&object.name, 120)?;
        if !ids.insert(&object.object_id)
            || !["character", "background", "prop", "other"].contains(&object.role.as_str())
            || object.bindings.len() > 8
            || object.z_index.abs_diff(0) > 1000
            || ![object.x, object.y, object.width, object.height]
                .iter()
                .all(|x| x.is_finite())
            || object.x < 0.0
            || object.y < 0.0
            || object.width <= 0.0
            || object.height <= 0.0
            || object.x + object.width > 1.000000001
            || object.y + object.height > 1.000000001
        {
            return Err("对象区域、角色或数量无效；区域使用0–1归一化坐标".into());
        }
        let mut attributes = HashSet::new();
        for binding in &object.bindings {
            let (asset, selected) =
                asset_version(assets, &binding.asset_id, binding.asset_version)?;
            if !attributes.insert(&binding.attribute)
                || !compatible(&binding.attribute, &asset.asset_type)
                || !["APPROVED", "LOCKED"].contains(&selected.status.as_str())
            {
                return Err("对象绑定须为同项目、正确类型、已批准的具体资产版本".into());
            }
        }
        if let Some(mask) = &object.mask {
            let (asset, selected) = asset_version(assets, &mask.asset_id, mask.asset_version)?;
            if asset.asset_type != "Mask"
                || !selected.relative_path.ends_with(".png")
                || !["APPROVED", "LOCKED"].contains(&selected.status.as_str())
                || selected.width != v.width
                || selected.height != v.height
            {
                return Err("遮罩须为已批准PNG，尺寸必须与整张底图一致".into());
            }
        }
    }
    Ok(())
}
pub(crate) fn validate_shots(shots: &[Shot], project_id: &str, assets: &[Asset]) -> Result<()> {
    if shots.len() > 1000 {
        return Err("当前每项目最多1000个镜头".into());
    }
    let map: HashMap<_, _> = assets.iter().map(|a| (a.asset_id.as_str(), a)).collect();
    let mut ids = HashSet::new();
    let mut codes = HashSet::new();
    let mut bases = HashSet::new();
    for shot in shots {
        uuid(&shot.shot_id)?;
        validate_code(&shot.code)?;
        text(&shot.title, 240)?;
        if shot.project_id != project_id
            || !ids.insert(&shot.shot_id)
            || !codes.insert(&shot.code)
            || shot.versions.len() > 100
        {
            return Err("快照镜头身份、短码或数量无效".into());
        }
        if let Some(base) = &shot.base_asset_id {
            if !bases.insert(base) || shot.versions.is_empty() {
                return Err("镜头底图身份重复或缺少版本".into());
            }
        } else if !shot.versions.is_empty() {
            return Err("镜头缺少底图资产身份".into());
        }
        for (index, v) in shot.versions.iter().enumerate() {
            if v.version != index as u32 + 1 {
                return Err("镜头版本必须连续".into());
            }
            validate_version(shot, v, &map)?;
        }
        if shot.current_version.is_some_and(|current| {
            !shot.versions.iter().any(|v| {
                v.version == current && ["APPROVED", "LOCKED"].contains(&v.status.as_str())
            })
        }) {
            return Err("当前采用版本必须已批准或锁定".into());
        }
    }
    Ok(())
}
pub(crate) fn clear_shots(db: &Connection, project_id: &str) -> Result<()> {
    db.execute(
        "UPDATE shots SET current_version=NULL WHERE project_id=?1",
        [project_id],
    )
    .map_err(error)?;
    for table in [
        "masks",
        "shot_asset_bindings",
        "shot_objects",
        "shot_versions",
        "shots",
    ] {
        db.execute(
            &format!("DELETE FROM {table} WHERE project_id=?1"),
            [project_id],
        )
        .map_err(error)?;
    }
    Ok(())
}
fn insert_version(db: &Connection, shot: &Shot, v: &ShotVersion) -> Result<()> {
    db.execute(
        "INSERT INTO shot_versions VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        params![
            shot.project_id,
            shot.shot_id,
            v.version,
            v.base_asset_id,
            v.base_asset_version,
            v.camera_note,
            v.status,
            v.created_at
        ],
    )
    .map_err(error)?;
    for o in &v.objects {
        db.execute(
            "INSERT INTO shot_objects VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                shot.project_id,
                shot.shot_id,
                v.version,
                o.object_id,
                o.name,
                o.role,
                o.x,
                o.y,
                o.width,
                o.height,
                o.z_index
            ],
        )
        .map_err(error)?;
        for b in &o.bindings {
            db.execute(
                "INSERT INTO shot_asset_bindings VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![
                    shot.project_id,
                    shot.shot_id,
                    v.version,
                    o.object_id,
                    b.attribute,
                    b.asset_id,
                    b.asset_version
                ],
            )
            .map_err(error)?;
        }
        if let Some(m) = &o.mask {
            db.execute(
                "INSERT INTO masks VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    shot.project_id,
                    shot.shot_id,
                    v.version,
                    o.object_id,
                    m.asset_id,
                    m.asset_version
                ],
            )
            .map_err(error)?;
        }
    }
    Ok(())
}
pub(crate) fn insert_shots(db: &Connection, shots: &[Shot]) -> Result<()> {
    for shot in shots {
        db.execute(
            "INSERT INTO shots VALUES(?1,?2,?3,?4,NULL,?5,?6,?7)",
            params![
                shot.project_id,
                shot.shot_id,
                shot.code,
                shot.title,
                shot.base_asset_id,
                shot.created_at,
                shot.updated_at
            ],
        )
        .map_err(error)?;
        for v in &shot.versions {
            insert_version(db, shot, v)?;
        }
        db.execute(
            "UPDATE shots SET current_version=?3 WHERE project_id=?1 AND shot_id=?2",
            params![shot.project_id, shot.shot_id, shot.current_version],
        )
        .map_err(error)?;
    }
    Ok(())
}
fn get_shot_in(db: &Connection, project_id: &str, shot_id: &str) -> Result<Shot> {
    uuid(shot_id)?;
    let mut shot = db.query_row("SELECT code,title,current_version,base_asset_id,created_at,updated_at FROM shots WHERE project_id=?1 AND shot_id=?2", params![project_id,shot_id], |r| Ok(Shot { project_id:project_id.into(),shot_id:shot_id.into(),code:r.get(0)?,title:r.get(1)?,current_version:r.get(2)?,base_asset_id:r.get(3)?,created_at:r.get(4)?,updated_at:r.get(5)?,versions:vec![] })).optional().map_err(error)?.ok_or("镜头不存在或不属于当前项目")?;
    let mut stmt = db.prepare("SELECT v.version,v.base_asset_id,v.base_asset_version,a.width,a.height,v.camera_note,v.status,v.created_at FROM shot_versions v JOIN asset_versions a ON a.project_id=v.project_id AND a.asset_id=v.base_asset_id AND a.version=v.base_asset_version WHERE v.project_id=?1 AND v.shot_id=?2 ORDER BY v.version").map_err(error)?;
    let versions = stmt
        .query_map(params![project_id, shot_id], |r| {
            Ok(ShotVersion {
                version: r.get(0)?,
                base_asset_id: r.get(1)?,
                base_asset_version: r.get(2)?,
                width: r.get(3)?,
                height: r.get(4)?,
                camera_note: r.get(5)?,
                status: r.get(6)?,
                created_at: r.get(7)?,
                objects: vec![],
            })
        })
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?;
    for mut v in versions {
        let mut stmt = db.prepare("SELECT object_id,name,role,x,y,width,height,z_index FROM shot_objects WHERE project_id=?1 AND shot_id=?2 AND shot_version=?3 ORDER BY z_index,object_id").map_err(error)?;
        let objects = stmt
            .query_map(params![project_id, shot_id, v.version], |r| {
                Ok(ShotObject {
                    object_id: r.get(0)?,
                    name: r.get(1)?,
                    role: r.get(2)?,
                    x: r.get(3)?,
                    y: r.get(4)?,
                    width: r.get(5)?,
                    height: r.get(6)?,
                    z_index: r.get(7)?,
                    bindings: vec![],
                    mask: None,
                })
            })
            .map_err(error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(error)?;
        for mut o in objects {
            let mut stmt = db.prepare("SELECT attribute,asset_id,asset_version FROM shot_asset_bindings WHERE project_id=?1 AND shot_id=?2 AND shot_version=?3 AND object_id=?4 ORDER BY attribute").map_err(error)?;
            o.bindings = stmt
                .query_map(params![project_id, shot_id, v.version, o.object_id], |r| {
                    Ok(Binding {
                        attribute: r.get(0)?,
                        asset_id: r.get(1)?,
                        asset_version: r.get(2)?,
                    })
                })
                .map_err(error)?
                .collect::<std::result::Result<_, _>>()
                .map_err(error)?;
            o.mask = db.query_row("SELECT asset_id,asset_version FROM masks WHERE project_id=?1 AND shot_id=?2 AND shot_version=?3 AND object_id=?4", params![project_id,shot_id,v.version,o.object_id], |r| Ok(Mask { asset_id:r.get(0)?,asset_version:r.get(1)? })).optional().map_err(error)?;
            v.objects.push(o);
        }
        shot.versions.push(v);
    }
    Ok(shot)
}
pub(crate) fn all_shots(db: &Connection, project_id: &str) -> Result<Vec<Shot>> {
    let mut stmt = db
        .prepare("SELECT shot_id FROM shots WHERE project_id=?1 ORDER BY code")
        .map_err(error)?;
    let ids = stmt
        .query_map([project_id], |r| r.get::<_, String>(0))
        .map_err(error)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(error)?;
    ids.iter()
        .map(|id| get_shot_in(db, project_id, id))
        .collect()
}
fn references(db: &Connection, project_id: &str, v: &ShotVersion) -> Result<Vec<Asset>> {
    let mut ids = HashSet::from([v.base_asset_id.clone()]);
    for o in &v.objects {
        for b in &o.bindings {
            ids.insert(b.asset_id.clone());
        }
        if let Some(m) = &o.mask {
            ids.insert(m.asset_id.clone());
        }
    }
    ids.iter()
        .map(|id| asset_by_id(db, project_id, id))
        .collect()
}
fn normal_frame(path: &Path, width: u32, height: u32, png_only: bool) -> Result<()> {
    let result = Command::new("/usr/bin/sips")
        .args(["-g", "orientation", "-g", "pixelWidth", "-g", "pixelHeight", "-g", "format"])
        .arg(path)
        .output()
        .map_err(error)?;
    let output = String::from_utf8_lossy(&result.stdout);
    let value = output
        .lines()
        .find_map(|line| line.trim().strip_prefix("orientation:").map(str::trim));
    if !result.status.success() || !matches!(value, Some("<nil>" | "1")) {
        return Err(
            "底图或遮罩带有未标准化的EXIF方向，请先导出方向标准化的PNG/JPEG再导入；原文件未修改"
                .into(),
        );
    }
    let property = |key: &str| output.lines().find_map(|line| line.trim().strip_prefix(key).map(str::trim));
    if property("pixelWidth:").and_then(|x|x.parse::<u32>().ok()) != Some(width)
        || property("pixelHeight:").and_then(|x|x.parse::<u32>().ok()) != Some(height)
        || !matches!(property("format:"), Some("png" | "jpeg"))
        || (png_only && property("format:") != Some("png")) {
        return Err("底图/遮罩真实像素尺寸或格式与登记信息不一致".into());
    }
    Ok(())
}
pub(crate) fn verify_snapshot_frames(project: &Project, shots: &[Shot], assets: &[Asset]) -> Result<()> {
    let root=fs::canonicalize(&project.root).map_err(error)?;
    let map=assets.iter().map(|a|(a.asset_id.as_str(),a)).collect();
    let mut checked=HashSet::new();
    for shot in shots { for v in &shot.versions {
        let mut frames=vec![(v.base_asset_id.as_str(),v.base_asset_version,false)];
        for object in &v.objects { if let Some(mask)=&object.mask { frames.push((&mask.asset_id,mask.asset_version,true)); } }
        for (id,version,png_only) in frames { if checked.insert((id,version)) { let (_,item)=asset_version(&map,id,version)?; normal_frame(&file(&root,&item.relative_path)?,item.width,item.height,png_only)?; } }
    } }
    Ok(())
}
fn page_args(offset: usize, limit: usize, query: &str) -> Result<i64> {
    if limit == 0 || limit > 100 || query.len() > 240 {
        return Err("分页或搜索参数无效".into());
    }
    i64::try_from(offset).map_err(error)
}
impl Storage {
    fn verify_shot_version(
        &self,
        db: &Connection,
        project: &Project,
        shot: &Shot,
        v: &ShotVersion,
    ) -> Result<()> {
        let assets = references(db, &shot.project_id, v)?;
        let map = assets.iter().map(|a| (a.asset_id.as_str(), a)).collect();
        validate_version(shot, v, &map)?;
        let mut checked = HashSet::new();
        let mut verify = |id: &str, version: u32| -> Result<()> {
            if checked.insert((id.to_string(), version)) {
                let (asset, item) = asset_version(&map, id, version)?;
                let (path, _) = self.verify_version(project, item)?;
                if ["ShotImage", "Mask"].contains(&asset.asset_type.as_str()) { normal_frame(&path,item.width,item.height,asset.asset_type=="Mask")?; }
            }
            Ok(())
        };
        verify(&v.base_asset_id, v.base_asset_version)?;
        for o in &v.objects {
            for b in &o.bindings {
                verify(&b.asset_id, b.asset_version)?;
            }
            if let Some(m) = &o.mask {
                verify(&m.asset_id, m.asset_version)?;
            }
        }
        Ok(())
    }
    pub fn create_shot(&self, project_id: &str, code: &str, title: &str) -> Result<Shot> {
        validate_code(code)?;
        text(title, 240)?;
        self.mutate_asset(project_id, |db, project| {
            let count: u32 = db
                .query_row(
                    "SELECT COUNT(*) FROM shots WHERE project_id=?1",
                    [project_id],
                    |r| r.get(0),
                )
                .map_err(error)?;
            if count >= 1000 {
                return Err("当前每项目最多1000镜头".into());
            }
            if db
                .query_row(
                    "SELECT 1 FROM shots WHERE project_id=?1 AND code=?2",
                    params![project_id, code],
                    |_| Ok(()),
                )
                .optional()
                .map_err(error)?
                .is_some()
            {
                return Err("镜头短码已存在".into());
            }
            let root = fs::canonicalize(&project.root).map_err(error)?;
            let parent = directory(
                &root,
                &crate::layout::path("04_Shots", project.manifest.chinese_paths),
                false,
            )?;
            fs::create_dir(parent.join(code))
                .map_err(|e| format!("镜头目录须独占创建，拒绝合并已有目录：{e}"))?;
            for child in [
                "Keyframes",
                "Images",
                "Videos",
                "Masks",
                "Prompts",
                "Revisions",
            ] {
                directory(
                    &root,
                    &crate::layout::path(
                        &format!("04_Shots/{code}/{child}"),
                        project.manifest.chinese_paths,
                    ),
                    true,
                )?;
            }
            let shot = Shot {
                project_id: project_id.into(),
                shot_id: Uuid::new_v4().to_string(),
                code: code.into(),
                title: title.into(),
                current_version: None,
                base_asset_id: None,
                created_at: now(),
                updated_at: now(),
                versions: vec![],
            };
            insert_shots(db, std::slice::from_ref(&shot))?;
            audit(db, project_id, "create_shot", &shot.shot_id, 0)?;
            Ok(shot)
        })
    }
    pub fn get_shot(&self, project_id: &str, shot_id: &str) -> Result<Shot> {
        let (_, mut db) = self.asset_connection(project_id)?;
        let tx = db.transaction().map_err(error)?;
        get_shot_in(&tx, project_id, shot_id)
    }
    pub fn get_shot_reference_bundle(
        &self,
        project_id: &str,
        shot_id: &str,
    ) -> Result<ShotReferenceBundle> {
        let (project, mut db) = self.asset_connection(project_id)?;
        let read = db.transaction().map_err(error)?;
        self.shot_reference_bundle_in(&read, &project, shot_id)
    }
    pub(crate) fn shot_reference_bundle_in(
        &self,
        read: &Connection,
        project: &Project,
        shot_id: &str,
    ) -> Result<ShotReferenceBundle> {
        if !project.available {
            return Err("项目存储离线，不能准备镜头参考包；本机索引已保留".into());
        }
        let project_id = &project.manifest.project_id;
        let shot = get_shot_in(read, project_id, shot_id)?;
        let source = shot
            .current_version
            .and_then(|version| shot.versions.iter().find(|v| v.version == version))
            .filter(|v| ["APPROVED", "LOCKED"].contains(&v.status.as_str()))
            .ok_or("镜头尚无已批准采用版本，请先审核并明确采用；不能自动使用最新草稿")?;
        self.verify_shot_version(read, project, &shot, source)?;
        let assets = references(read, project_id, source)?;
        let map = assets.iter().map(|a| (a.asset_id.as_str(), a)).collect();
        let mut keys = BTreeSet::from([(source.base_asset_id.as_str(), source.base_asset_version)]);
        for object in &source.objects {
            for binding in &object.bindings {
                keys.insert((binding.asset_id.as_str(), binding.asset_version));
            }
            if let Some(mask) = &object.mask {
                keys.insert((mask.asset_id.as_str(), mask.asset_version));
            }
        }
        let mut files = Vec::with_capacity(keys.len());
        for (asset_id, version) in keys {
            let (asset, selected) = asset_version(&map, asset_id, version)?;
            files.push(ShotReferenceFile {
                asset_id: asset_id.into(),
                asset_version: version,
                asset_type: asset.asset_type.clone(),
                name: asset.name.clone(),
                status: selected.status.clone(),
                relative_path: selected.relative_path.clone(),
                path: self
                    .resolve(project_id, &selected.relative_path)?
                    .to_string_lossy()
                    .into(),
                checksum: selected.checksum.clone(),
                width: selected.width,
                height: selected.height,
                byte_size: selected.byte_size,
            });
        }
        // This is a consistent read, not a durable task lock or generation snapshot.
        Ok(ShotReferenceBundle {
            schema_version: 1,
            project_id: project_id.into(),
            project_name: project.manifest.name.clone(),
            project_revision: read
                .query_row(
                    "SELECT revision FROM project_meta WHERE project_id=?1",
                    [project_id],
                    |row| row.get(0),
                )
                .map_err(error)?,
            shot_id: shot.shot_id.clone(),
            code: shot.code.clone(),
            title: shot.title.clone(),
            reference_policy: "pinned_adopted_shot_version",
            source: source.clone(),
            files,
        })
    }
    pub fn list_shots(
        &self,
        project_id: &str,
        offset: usize,
        limit: usize,
        query: &str,
    ) -> Result<ShotPage> {
        let offset = page_args(offset, limit, query)?;
        let (_, mut db) = self.asset_connection(project_id)?;
        let db = db.transaction().map_err(error)?;
        let query = query.to_lowercase();
        let total=db.query_row("SELECT COUNT(*) FROM shots WHERE project_id=?1 AND instr(luma_lower(code || ' ' || title),?2)>0",params![project_id,query],|r|r.get(0)).map_err(error)?;
        let mut stmt=db.prepare("SELECT s.shot_id,s.code,s.title,s.current_version,(SELECT MAX(version) FROM shot_versions WHERE project_id=s.project_id AND shot_id=s.shot_id),(SELECT COUNT(*) FROM shot_versions WHERE project_id=s.project_id AND shot_id=s.shot_id),v.version,v.base_asset_id,v.base_asset_version,a.width,a.height,v.status FROM shots s LEFT JOIN shot_versions v ON v.project_id=s.project_id AND v.shot_id=s.shot_id AND v.version=COALESCE(s.current_version,(SELECT MAX(version) FROM shot_versions WHERE project_id=s.project_id AND shot_id=s.shot_id)) LEFT JOIN asset_versions a ON a.project_id=v.project_id AND a.asset_id=v.base_asset_id AND a.version=v.base_asset_version WHERE s.project_id=?1 AND instr(luma_lower(s.code || ' ' || s.title),?2)>0 ORDER BY s.code LIMIT ?3 OFFSET ?4").map_err(error)?;
        let items = stmt
            .query_map(params![project_id, query, limit as i64, offset], |r| {
                Ok(ShotSummary {
                    shot_id: r.get(0)?,
                    code: r.get(1)?,
                    title: r.get(2)?,
                    current_version: r.get(3)?,
                    latest_version: r.get(4)?,
                    version_count: r.get(5)?,
                    display_version: r.get(6)?,
                    base_asset_id: r.get(7)?,
                    base_asset_version: r.get(8)?,
                    width: r.get(9)?,
                    height: r.get(10)?,
                    status: r.get(11)?,
                })
            })
            .map_err(error)?
            .collect::<std::result::Result<_, _>>()
            .map_err(error)?;
        Ok(ShotPage { items, total })
    }
    pub fn import_shot_image(
        &self,
        project_id: &str,
        shot_id: &str,
        source: &Path,
    ) -> Result<Shot> {
        self.mutate_asset(project_id,|db,project|{
            let mut shot=get_shot_in(db,project_id,shot_id)?;
            if shot.versions.len()>=100 { return Err("镜头最多100个版本".into()); }
            let asset=self.import_asset_in(db,project,source,&format!("{} 底图",shot.code),"ShotImage","镜头底图；不自动成为全局权威",shot.base_asset_id.as_deref(),Some(&format!("04_Shots/{}/Images",shot.code)))?;
            let image=asset.versions.last().ok_or("底图版本缺失")?;
            let root=fs::canonicalize(&project.root).map_err(error)?;
            normal_frame(&file(&root,&image.relative_path)?,image.width,image.height,false)?;
            let v=ShotVersion {version:shot.versions.len() as u32+1,base_asset_id:asset.asset_id.clone(),base_asset_version:image.version,width:image.width,height:image.height,camera_note:String::new(),status:"DRAFT".into(),created_at:now(),objects:vec![]};
            shot.base_asset_id=Some(asset.asset_id);
            db.execute("UPDATE shots SET base_asset_id=?3,updated_at=?4 WHERE project_id=?1 AND shot_id=?2",params![project_id,shot_id,shot.base_asset_id,now()]).map_err(error)?;
            insert_version(db,&shot,&v)?; audit(db,project_id,"import_shot_image",shot_id,v.version)?; get_shot_in(db,project_id,shot_id)
        })
    }
    pub fn import_shot_mask(
        &self,
        project_id: &str,
        shot_id: &str,
        version: u32,
        source: &Path,
    ) -> Result<Asset> {
        if source
            .extension()
            .and_then(|s| s.to_str())
            .is_none_or(|s| !s.eq_ignore_ascii_case("png"))
        {
            return Err("镜头遮罩仅接受PNG".into());
        }
        self.mutate_asset(project_id, |db, project| {
            let shot = get_shot_in(db, project_id, shot_id)?;
            let v = shot
                .versions
                .iter()
                .find(|v| v.version == version)
                .ok_or("镜头版本不存在")?;
            let asset = self.import_asset_in(
                db,
                project,
                source,
                &format!("{} 遮罩", shot.code),
                "Mask",
                "整帧遮罩；需人工审核后绑定",
                None,
                Some(&format!("04_Shots/{}/Masks", shot.code)),
            )?;
            let mask = asset.versions.first().ok_or("遮罩版本缺失")?;
            if mask.width != v.width || mask.height != v.height {
                return Err("遮罩尺寸必须与整张底图一致；未登记资产".into());
            }
            normal_frame(&file(
                &fs::canonicalize(&project.root).map_err(error)?,
                &mask.relative_path,
            )?,mask.width,mask.height,true)?;
            Ok(asset)
        })
    }
    pub fn save_shot_scene(
        &self,
        project_id: &str,
        shot_id: &str,
        source_version: u32,
        camera_note: &str,
        objects: Vec<ShotObject>,
    ) -> Result<Shot> {
        self.mutate_asset(project_id, |db, project| {
            let shot = get_shot_in(db, project_id, shot_id)?;
            let source = shot
                .versions
                .iter()
                .find(|v| v.version == source_version)
                .ok_or("源镜头版本不存在")?;
            if shot.versions.len() >= 100 {
                return Err("镜头最多100个版本".into());
            }
            let v = ShotVersion {
                version: shot.versions.len() as u32 + 1,
                camera_note: camera_note.into(),
                status: "DRAFT".into(),
                created_at: now(),
                objects,
                ..source.clone()
            };
            self.verify_shot_version(db, project, &shot, &v)?;
            for o in &v.objects {
                for b in &o.bindings {
                    let carried = source
                        .objects
                        .iter()
                        .any(|old| old.object_id == o.object_id && old.bindings.contains(b));
                    let asset = asset_by_id(db, project_id, &b.asset_id)?;
                    if !carried
                        && !asset
                            .canonical_bindings
                            .iter()
                            .any(|c| c.attribute == b.attribute && c.version == b.asset_version)
                    {
                        return Err(
                            "新绑定必须选择该属性当前明确设置的权威版本；历史绑定不会自动漂移"
                                .into(),
                        );
                    }
                }
            }
            insert_version(db, &shot, &v)?;
            db.execute(
                "UPDATE shots SET updated_at=?3 WHERE project_id=?1 AND shot_id=?2",
                params![project_id, shot_id, now()],
            )
            .map_err(error)?;
            audit(db, project_id, "save_shot_scene", shot_id, v.version)?;
            get_shot_in(db, project_id, shot_id)
        })
    }
    pub fn set_shot_status(
        &self,
        project_id: &str,
        shot_id: &str,
        version: u32,
        status: &str,
    ) -> Result<Shot> {
        self.mutate_asset(project_id,|db,project|{
            let shot=get_shot_in(db,project_id,shot_id)?; let v=shot.versions.iter().find(|v|v.version==version).ok_or("镜头版本不存在")?;
            if !matches!((v.status.as_str(),status),("DRAFT","REVIEW")|("REVIEW","DRAFT")|("REVIEW","APPROVED")|("APPROVED","LOCKED")|("DRAFT"|"REVIEW"|"APPROVED","ARCHIVED")) { return Err("镜头须逐步审核，已锁定版本不能直接修改".into()); }
            self.verify_shot_version(db,project,&shot,v)?;
            db.execute("UPDATE shot_versions SET status=?4 WHERE project_id=?1 AND shot_id=?2 AND version=?3",params![project_id,shot_id,version,status]).map_err(error)?;
            if status=="APPROVED" { db.execute("UPDATE shots SET current_version=?3 WHERE project_id=?1 AND shot_id=?2",params![project_id,shot_id,version]).map_err(error)?; }
            db.execute("UPDATE shots SET updated_at=?3 WHERE project_id=?1 AND shot_id=?2",params![project_id,shot_id,now()]).map_err(error)?;
            audit(db,project_id,&format!("shot_status:{}->{status}",v.status),shot_id,version)?; get_shot_in(db,project_id,shot_id)
        })
    }
    pub fn adopt_shot_version(
        &self,
        project_id: &str,
        shot_id: &str,
        version: u32,
    ) -> Result<Shot> {
        self.mutate_asset(project_id,|db,project|{
            let shot=get_shot_in(db,project_id,shot_id)?; let v=shot.versions.iter().find(|v|v.version==version).ok_or("镜头版本不存在")?;
            if !["APPROVED","LOCKED"].contains(&v.status.as_str()) { return Err("只能采用已批准或锁定镜头版本".into()); }
            self.verify_shot_version(db,project,&shot,v)?;
            db.execute("UPDATE shots SET current_version=?3,updated_at=?4 WHERE project_id=?1 AND shot_id=?2",params![project_id,shot_id,version,now()]).map_err(error)?;
            audit(db,project_id,"adopt_shot_version",shot_id,version)?; get_shot_in(db,project_id,shot_id)
        })
    }
    pub fn shot_preview(&self, project_id: &str, shot_id: &str, version: u32) -> Result<String> {
        let (project, mut db) = self.asset_connection(project_id)?;
        let tx = db.transaction().map_err(error)?;
        let shot = get_shot_in(&tx, project_id, shot_id)?;
        let v = shot
            .versions
            .iter()
            .find(|v| v.version == version)
            .ok_or("镜头版本不存在")?;
        let asset = asset_by_id(&tx, project_id, &v.base_asset_id)?;
        let image = asset
            .versions
            .iter()
            .find(|a| a.version == v.base_asset_version)
            .ok_or("底图版本不存在")?;
        let (source, _) = self.verify_version(&project, image)?;
        normal_frame(&source,image.width,image.height,false)?;
        self.render_shot_preview(&source,false)
    }
    pub fn shot_mask_preview(&self, project_id: &str, shot_id: &str, version: u32, mask_asset_id: &str, mask_asset_version: u32) -> Result<String> {
        let (project,mut db)=self.asset_connection(project_id)?; let tx=db.transaction().map_err(error)?;
        let shot=get_shot_in(&tx,project_id,shot_id)?; let v=shot.versions.iter().find(|v|v.version==version).ok_or("镜头版本不存在")?;
        let asset=asset_by_id(&tx,project_id,mask_asset_id)?; let mask=asset.versions.iter().find(|v|v.version==mask_asset_version).ok_or("遮罩版本不存在")?;
        if asset.asset_type!="Mask" || !mask.relative_path.ends_with(".png") || !["APPROVED","LOCKED"].contains(&mask.status.as_str()) || mask.width!=v.width || mask.height!=v.height {return Err("遮罩类型、尺寸或审核状态不符".into());}
        let (source,_)=self.verify_version(&project,mask)?; normal_frame(&source,mask.width,mask.height,true)?;
        self.render_shot_preview(&source,true)
    }
    fn render_shot_preview(&self, source: &Path, png: bool) -> Result<String> {
        let maximum=if png {8*1024*1024} else {2*1024*1024};
        let format=if png {"png"} else {"jpeg"};
        let local = fs::canonicalize(self.local_directory()).map_err(error)?;
        let cache = directory(&local, "shot-previews", true)?;
        let path = cache.join(format!("{}.{format}", Uuid::new_v4()));
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(error)?;
        let result = (|| {
            let converted = Command::new("/usr/bin/sips")
                .args(["-s", "format", format, "-Z", "1280"])
                .arg(source)
                .arg("--out")
                .arg(&path)
                .output()
                .map_err(error)?;
            if !converted.status.success() {
                return Err("镜头预览生成失败".into());
            }
            let mut bytes = vec![];
            fs::File::open(&path)
                .map_err(error)?
                .take(maximum + 1)
                .read_to_end(&mut bytes)
                .map_err(error)?;
            if bytes.len() as u64 > maximum {
                return Err("镜头预览超过容量上限（JPEG 2MiB / PNG 8MiB）".into());
            }
            Ok(format!("data:image/{format};base64,{}", STANDARD.encode(bytes)))
        })();
        let _ = fs::remove_file(path);
        result
    }
    pub fn list_binding_assets(
        &self,
        project_id: &str,
        attribute: &str,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<AssetPage> {
        if ![
            "identity",
            "face",
            "hair",
            "costume",
            "shape",
            "architecture",
            "environment",
            "reference",
            "mask",
        ]
        .contains(&attribute)
        {
            return Err("绑定属性无效".into());
        }
        let offset = page_args(offset, limit, query)?;
        let (_, mut db) = self.asset_connection(project_id)?;
        let db = db.transaction().map_err(error)?;
        let query = query.to_lowercase();
        let filter="a.project_id=?1 AND instr(luma_lower(a.name || ' ' || a.description),?2)>0 AND ((?3='mask' AND a.asset_type='Mask' AND EXISTS(SELECT 1 FROM asset_versions v WHERE v.project_id=a.project_id AND v.asset_id=a.asset_id AND v.status IN ('APPROVED','LOCKED') AND v.relative_path LIKE '%.png')) OR (?3<>'mask' AND EXISTS(SELECT 1 FROM canonical_bindings c JOIN asset_versions v ON v.project_id=c.project_id AND v.asset_id=c.asset_id AND v.version=c.version WHERE c.project_id=a.project_id AND c.asset_id=a.asset_id AND c.attribute=?3 AND v.status IN ('APPROVED','LOCKED')) AND ((?3 IN ('identity','face','hair') AND a.asset_type='Character') OR (?3='costume' AND a.asset_type='Costume') OR (?3='shape' AND a.asset_type='Prop') OR (?3='architecture' AND a.asset_type='Location') OR (?3='environment' AND a.asset_type IN ('Location','Environment')) OR (?3='reference' AND a.asset_type NOT IN ('Mask','ShotImage')))))";
        let total = db
            .query_row(
                &format!("SELECT COUNT(*) FROM assets a WHERE {filter}"),
                params![project_id, query, attribute],
                |r| r.get(0),
            )
            .map_err(error)?;
        let mut stmt=db.prepare(&format!("SELECT a.asset_id,a.asset_type,a.name,a.description,a.created_at,a.updated_at FROM assets a WHERE {filter} ORDER BY a.created_at DESC,a.asset_id LIMIT ?4 OFFSET ?5")).map_err(error)?;
        let assets = stmt
            .query_map(
                params![project_id, query, attribute, limit as i64, offset],
                |r| assets::asset_row(r, project_id),
            )
            .map_err(error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(error)?;
        Ok(AssetPage {
            items: assets
                .into_iter()
                .map(|a| load_asset_children(&db, a))
                .collect::<Result<_>>()?,
            total,
        })
    }
    pub fn get_asset_shots(
        &self,
        project_id: &str,
        asset_id: &str,
        asset_version: Option<u32>,
        offset: usize,
        limit: usize,
    ) -> Result<ReferencePage> {
        let offset = page_args(offset, limit, "")?;
        let (_, mut db) = self.asset_connection(project_id)?;
        let db = db.transaction().map_err(error)?;
        let asset = asset_by_id(&db, project_id, asset_id)?;
        if asset_version.is_some_and(|version| !asset.versions.iter().any(|v| v.version == version))
        {
            return Err("资产版本不存在".into());
        }
        let sql="SELECT shot_id,shot_version FROM shot_asset_bindings WHERE project_id=?1 AND asset_id=?2 AND (?3 IS NULL OR asset_version=?3) UNION SELECT shot_id,shot_version FROM masks WHERE project_id=?1 AND asset_id=?2 AND (?3 IS NULL OR asset_version=?3) UNION SELECT shot_id,version AS shot_version FROM shot_versions WHERE project_id=?1 AND base_asset_id=?2 AND (?3 IS NULL OR base_asset_version=?3)";
        let total = db
            .query_row(
                &format!("SELECT COUNT(DISTINCT shot_id) FROM ({sql})"),
                params![project_id, asset_id, asset_version],
                |r| r.get(0),
            )
            .map_err(error)?;
        let mut stmt=db.prepare(&format!("SELECT s.shot_id,s.code,s.title FROM shots s WHERE s.project_id=?1 AND s.shot_id IN(SELECT shot_id FROM ({sql})) ORDER BY s.code LIMIT ?4 OFFSET ?5")).map_err(error)?;
        let mut items = stmt
            .query_map(
                params![project_id, asset_id, asset_version, limit as i64, offset],
                |r| {
                    Ok(ShotReference {
                        shot_id: r.get(0)?,
                        code: r.get(1)?,
                        title: r.get(2)?,
                        shot_versions: vec![],
                    })
                },
            )
            .map_err(error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(error)?;
        for item in &mut items {
            let mut stmt = db
                .prepare(&format!(
                    "SELECT shot_version FROM ({sql}) WHERE shot_id=?4 ORDER BY shot_version"
                ))
                .map_err(error)?;
            item.shot_versions = stmt
                .query_map(
                    params![project_id, asset_id, asset_version, item.shot_id],
                    |r| r.get(0),
                )
                .map_err(error)?
                .collect::<std::result::Result<_, _>>()
                .map_err(error)?;
        }
        Ok(ReferencePage { items, total })
    }
}

#[cfg(test)]
#[path = "shots_tests.rs"]
mod tests;

use super::{
    validate_request, CharacterAttribute, PreparedRevisionPlan, RevisionOperation,
    RevisionPlanRequest,
};
use crate::{
    assets::{audit, now, uuid, Asset},
    shots::{Shot, ShotReferenceFile, ShotVersion},
    Storage,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

type Result<T> = std::result::Result<T, String>;
fn error(value: impl std::fmt::Display) -> String {
    value.to_string()
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RevisionPlanStatus {
    Draft,
    Confirmed,
    Cancelled,
}
impl RevisionPlanStatus {
    fn name(self) -> &'static str {
        match self {
            Self::Draft => "DRAFT",
            Self::Confirmed => "CONFIRMED",
            Self::Cancelled => "CANCELLED",
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RevisionPlanInput {
    pub asset_id: String,
    pub asset_version: u32,
    pub relative_path: String,
    pub checksum: String,
    pub width: u32,
    pub height: u32,
    pub byte_size: u64,
}
impl From<&ShotReferenceFile> for RevisionPlanInput {
    fn from(file: &ShotReferenceFile) -> Self {
        Self {
            asset_id: file.asset_id.clone(),
            asset_version: file.asset_version,
            relative_path: file.relative_path.clone(),
            checksum: file.checksum.clone(),
            width: file.width,
            height: file.height,
            byte_size: file.byte_size,
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionPlan {
    pub plan_id: String,
    pub request: RevisionPlanRequest,
    pub status: RevisionPlanStatus,
    pub input_digest: String,
    pub inputs: Vec<RevisionPlanInput>,
    pub created_at: String,
    pub confirmed_at: Option<String>,
    pub confirmed_by: Option<String>,
    pub cancelled_at: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionPlanConfirmation {
    pub project_id: String,
    pub plan_id: String,
    pub expected_digest: String,
    pub confirmed_by: String,
}
#[derive(Serialize)]
pub struct RevisionPlanPage {
    pub items: Vec<RevisionPlan>,
    pub total: usize,
}

fn digest(
    request: &RevisionPlanRequest,
    source: &ShotVersion,
    inputs: &[RevisionPlanInput],
) -> Result<String> {
    let payload = json!({"policy_version":1,"request":request,"base_asset_id":source.base_asset_id,
        "base_asset_version":source.base_asset_version,"width":source.width,"height":source.height,
        "camera_note":source.camera_note,"objects":source.objects,"inputs":inputs});
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&payload).map_err(error)?)
    ))
}
fn frozen_inputs(preview: &PreparedRevisionPlan) -> Vec<RevisionPlanInput> {
    let mut files = BTreeMap::new();
    for file in preview
        .source
        .files
        .iter()
        .chain(std::iter::once(&preview.replacement))
    {
        files.insert(
            (file.asset_id.clone(), file.asset_version),
            RevisionPlanInput::from(file),
        );
    }
    files.into_values().collect()
}
fn valid_reviewer(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 120 && !value.chars().any(char::is_control)
}
fn decode<T: DeserializeOwned>(value: String) -> rusqlite::Result<T> {
    serde_json::from_value(serde_json::Value::String(value)).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}
fn get_plan(db: &Connection, project_id: &str, plan_id: &str) -> Result<Option<RevisionPlan>> {
    uuid(plan_id)?;
    let plan = db
        .query_row(
            "SELECT * FROM revision_plans WHERE project_id=?1 AND plan_id=?2",
            params![project_id, plan_id],
            |r| {
                Ok(RevisionPlan {
                    plan_id: r.get("plan_id")?,
                    request: RevisionPlanRequest {
                        project_id: project_id.into(),
                        shot_id: r.get("shot_id")?,
                        source_version: r.get("source_version")?,
                        operation: decode::<RevisionOperation>(r.get("operation")?)?,
                        target_object_id: r.get("target_object_id")?,
                        replacement_asset_id: r.get("replacement_asset_id")?,
                        replacement_asset_version: r.get("replacement_asset_version")?,
                        allowed_changes: vec![],
                        instruction: r.get("instruction")?,
                    },
                    status: decode(r.get("status")?)?,
                    input_digest: r.get("input_digest")?,
                    inputs: vec![],
                    created_at: r.get("created_at")?,
                    confirmed_at: r.get("confirmed_at")?,
                    confirmed_by: r.get("confirmed_by")?,
                    cancelled_at: r.get("cancelled_at")?,
                })
            },
        )
        .optional()
        .map_err(error)?;
    let Some(mut plan) = plan else {
        return Ok(None);
    };
    let mut stmt = db.prepare("SELECT attribute FROM revision_plan_attributes WHERE project_id=?1 AND plan_id=?2 ORDER BY attribute").map_err(error)?;
    plan.request.allowed_changes = stmt
        .query_map(params![project_id, plan_id], |r| {
            decode::<CharacterAttribute>(r.get(0)?)
        })
        .map_err(error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(error)?;
    let mut stmt = db.prepare("SELECT asset_id,asset_version,relative_path,checksum,width,height,byte_size FROM revision_plan_inputs WHERE project_id=?1 AND plan_id=?2 ORDER BY asset_id,asset_version").map_err(error)?;
    plan.inputs = stmt
        .query_map(params![project_id, plan_id], |r| {
            Ok(RevisionPlanInput {
                asset_id: r.get(0)?,
                asset_version: r.get(1)?,
                relative_path: r.get(2)?,
                checksum: r.get(3)?,
                width: r.get(4)?,
                height: r.get(5)?,
                byte_size: r.get(6)?,
            })
        })
        .map_err(error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(error)?;
    Ok(Some(plan))
}
pub(crate) fn all_plans(db: &Connection, project_id: &str) -> Result<Vec<RevisionPlan>> {
    let mut stmt = db
        .prepare(
            "SELECT plan_id FROM revision_plans WHERE project_id=?1 ORDER BY created_at,plan_id",
        )
        .map_err(error)?;
    let ids = stmt
        .query_map([project_id], |r| r.get::<_, String>(0))
        .map_err(error)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(error)?;
    ids.iter()
        .map(|id| get_plan(db, project_id, id)?.ok_or("修订计划不存在".into()))
        .collect()
}
pub(crate) fn insert_plans(db: &Connection, plans: &[RevisionPlan]) -> Result<()> {
    for plan in plans {
        let r = &plan.request;
        db.execute("INSERT INTO revision_plans(project_id,plan_id,shot_id,source_version,target_object_id,operation,replacement_asset_id,replacement_asset_version,instruction,status,input_digest,created_at,confirmed_at,confirmed_by,cancelled_at) VALUES(?1,?2,?3,?4,?5,'replace_character',?6,?7,?8,?9,?10,?11,?12,?13,?14)", params![r.project_id,plan.plan_id,r.shot_id,r.source_version,r.target_object_id,r.replacement_asset_id,r.replacement_asset_version,r.instruction,plan.status.name(),plan.input_digest,plan.created_at,plan.confirmed_at,plan.confirmed_by,plan.cancelled_at]).map_err(error)?;
        for attribute in &r.allowed_changes {
            db.execute(
                "INSERT INTO revision_plan_attributes VALUES(?1,?2,?3)",
                params![r.project_id, plan.plan_id, attribute.name()],
            )
            .map_err(error)?;
        }
        for input in &plan.inputs {
            db.execute(
                "INSERT INTO revision_plan_inputs VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![
                    r.project_id,
                    plan.plan_id,
                    input.asset_id,
                    input.asset_version,
                    input.relative_path,
                    input.checksum,
                    input.width,
                    input.height,
                    input.byte_size
                ],
            )
            .map_err(error)?;
        }
    }
    Ok(())
}
pub(crate) fn clear_plans(db: &Connection, project_id: &str) -> Result<()> {
    for table in [
        "revision_plan_inputs",
        "revision_plan_attributes",
        "revision_plans",
    ] {
        db.execute(
            &format!("DELETE FROM {table} WHERE project_id=?1"),
            [project_id],
        )
        .map_err(error)?;
    }
    Ok(())
}
pub(crate) fn validate_plans(
    plans: &[RevisionPlan],
    project_id: &str,
    shots: &[Shot],
    assets: &[Asset],
) -> Result<()> {
    if plans.len() > 1000 {
        return Err("每项目最多1000份修订计划".into());
    }
    let assets_by_id: BTreeMap<_, _> = assets
        .iter()
        .filter(|asset| asset.project_id == project_id)
        .map(|asset| (asset.asset_id.as_str(), asset))
        .collect();
    let mut ids = BTreeSet::new();
    for plan in plans {
        uuid(&plan.plan_id)?;
        let r = &plan.request;
        let changes = validate_request(r)?;
        let names: Vec<_> = r.allowed_changes.iter().map(|a| a.name()).collect();
        if r.project_id != project_id
            || !ids.insert(&plan.plan_id)
            || names != changes.iter().copied().collect::<Vec<_>>()
        {
            return Err("修订计划项目、ID或属性顺序无效".into());
        }
        let source = shots
            .iter()
            .find(|s| s.project_id == project_id && s.shot_id == r.shot_id)
            .and_then(|s| s.versions.iter().find(|v| v.version == r.source_version))
            .ok_or("计划源镜头版本不存在")?;
        let target = source
            .objects
            .iter()
            .find(|o| o.object_id == r.target_object_id)
            .ok_or("计划目标对象不存在")?;
        if target.role != "character"
            || target.mask.is_none()
            || !target.bindings.iter().any(|b| b.attribute == "identity")
        {
            return Err("计划目标必须为有身份绑定和蒙版的人物".into());
        }
        let replacement = assets_by_id
            .get(r.replacement_asset_id.as_str())
            .ok_or("计划替换资产不存在")?;
        let version = replacement
            .versions
            .iter()
            .find(|v| v.version == r.replacement_asset_version)
            .ok_or("计划替换资产版本不存在")?;
        let allowed_status = |status: &str| {
            ["APPROVED", "LOCKED"].contains(&status)
                || (plan.status == RevisionPlanStatus::Cancelled && status == "ARCHIVED")
        };
        if replacement.asset_type != "Character"
            || !allowed_status(&version.status)
            || !allowed_status(&source.status)
        {
            return Err("计划引用状态或类型无效".into());
        }
        if changes.iter().all(|attribute| {
            target.bindings.iter().any(|b| {
                b.attribute == *attribute
                    && b.asset_id == r.replacement_asset_id
                    && b.asset_version == r.replacement_asset_version
            })
        }) {
            return Err("计划不能是空操作".into());
        }
        let mut keys = BTreeSet::from([
            (source.base_asset_id.as_str(), source.base_asset_version),
            (r.replacement_asset_id.as_str(), r.replacement_asset_version),
        ]);
        for object in &source.objects {
            for b in &object.bindings {
                keys.insert((&b.asset_id, b.asset_version));
            }
            if let Some(mask) = &object.mask {
                keys.insert((&mask.asset_id, mask.asset_version));
            }
        }
        let mut expected = Vec::new();
        for (id, number) in keys {
            let item = assets_by_id
                .get(id)
                .and_then(|a| a.versions.iter().find(|v| v.version == number))
                .ok_or("计划输入文件版本不存在")?;
            expected.push(RevisionPlanInput {
                asset_id: id.into(),
                asset_version: number,
                relative_path: item.relative_path.clone(),
                checksum: item.checksum.clone(),
                width: item.width,
                height: item.height,
                byte_size: item.byte_size,
            });
        }
        if plan.inputs != expected || digest(r, source, &expected)? != plan.input_digest {
            return Err("计划输入指纹或文件引用不匹配".into());
        }
        chrono::DateTime::parse_from_rfc3339(&plan.created_at).map_err(error)?;
        for date in [&plan.confirmed_at, &plan.cancelled_at]
            .into_iter()
            .flatten()
        {
            chrono::DateTime::parse_from_rfc3339(date).map_err(error)?;
        }
        let confirmed =
            plan.confirmed_at.is_some() && plan.confirmed_by.as_deref().is_some_and(valid_reviewer);
        if plan.confirmed_at.is_some() != plan.confirmed_by.is_some()
            || (plan.confirmed_by.is_some() && !confirmed)
            || match plan.status {
                RevisionPlanStatus::Draft => confirmed || plan.cancelled_at.is_some(),
                RevisionPlanStatus::Confirmed => !confirmed || plan.cancelled_at.is_some(),
                RevisionPlanStatus::Cancelled => plan.cancelled_at.is_none(),
            }
        {
            return Err("计划确认/取消状态记录无效".into());
        }
    }
    Ok(())
}

impl Storage {
    pub fn create_revision_plan(
        &self,
        plan_id: &str,
        mut request: RevisionPlanRequest,
    ) -> Result<RevisionPlan> {
        uuid(plan_id)?;
        validate_request(&request)?;
        request
            .allowed_changes
            .sort_by_key(|attribute| attribute.name());
        let project_id = request.project_id.clone();
        self.mutate_asset(&project_id, |db, project| {
            if get_plan(db, &project_id, plan_id)?.is_some() {
                return Err("计划 ID 已存在；重试请读取原计划，不能覆盖或重复创建".into());
            }
            let count: usize = db
                .query_row(
                    "SELECT COUNT(*) FROM revision_plans WHERE project_id=?1",
                    [&project_id],
                    |r| r.get(0),
                )
                .map_err(error)?;
            if count >= 1000 {
                return Err("每项目最多1000份修订计划".into());
            }
            let preview = self.prepare_revision_plan_in(db, project, request)?;
            let inputs = frozen_inputs(&preview);
            let plan = RevisionPlan {
                plan_id: plan_id.into(),
                input_digest: digest(&preview.request, &preview.source.source, &inputs)?,
                request: preview.request,
                inputs,
                status: RevisionPlanStatus::Draft,
                created_at: now(),
                confirmed_at: None,
                confirmed_by: None,
                cancelled_at: None,
            };
            insert_plans(db, std::slice::from_ref(&plan))?;
            audit(
                db,
                &project_id,
                "create_revision_plan",
                plan_id,
                plan.request.source_version,
            )?;
            Ok(plan)
        })
    }
    pub fn get_revision_plan(&self, project_id: &str, plan_id: &str) -> Result<RevisionPlan> {
        let (_, mut db) = self.asset_connection(project_id)?;
        let read = db.transaction().map_err(error)?;
        get_plan(&read, project_id, plan_id)?.ok_or("计划不存在或不属于当前项目".into())
    }
    pub fn list_revision_plans(
        &self,
        project_id: &str,
        offset: usize,
        limit: usize,
    ) -> Result<RevisionPlanPage> {
        if limit == 0 || limit > 100 || offset > i64::MAX as usize {
            return Err("修订计划分页参数无效".into());
        }
        let (_, mut db) = self.asset_connection(project_id)?;
        let read = db.transaction().map_err(error)?;
        let total = read
            .query_row(
                "SELECT COUNT(*) FROM revision_plans WHERE project_id=?1",
                [project_id],
                |r| r.get(0),
            )
            .map_err(error)?;
        let mut stmt=read.prepare("SELECT plan_id FROM revision_plans WHERE project_id=?1 ORDER BY created_at,plan_id LIMIT ?2 OFFSET ?3").map_err(error)?;
        let ids = stmt
            .query_map(params![project_id, limit as i64, offset as i64], |r| {
                r.get::<_, String>(0)
            })
            .map_err(error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(error)?;
        let items = ids
            .iter()
            .map(|id| get_plan(&read, project_id, id)?.ok_or("修订计划不存在".into()))
            .collect::<Result<_>>()?;
        Ok(RevisionPlanPage { items, total })
    }
    pub fn confirm_revision_plan(
        &self,
        confirmation: RevisionPlanConfirmation,
    ) -> Result<RevisionPlan> {
        uuid(&confirmation.plan_id)?;
        if !valid_reviewer(&confirmation.confirmed_by) {
            return Err("确认人须为非空、无控制字符、最多120字节的明确标记".into());
        }
        self.mutate_asset(&confirmation.project_id, |db,project| {
            let plan=get_plan(db,&confirmation.project_id,&confirmation.plan_id)?.ok_or("计划不存在或不属于当前项目")?;
            if plan.status!=RevisionPlanStatus::Draft { return Err("只有待确认草稿计划可以确认，不能重复批准或恢复已取消计划".into()); }
            if confirmation.expected_digest!=plan.input_digest { return Err("待确认计划指纹不匹配，请重新读取计划并人工确认".into()); }
            let preview=self.prepare_revision_plan_in(db,project,plan.request.clone())?;
            let inputs=frozen_inputs(&preview);
            if inputs!=plan.inputs || digest(&preview.request,&preview.source.source,&inputs)?!=plan.input_digest { return Err("计划输入已变化，请创建新计划；没有静默更新旧计划".into()); }
            db.execute("UPDATE revision_plans SET status='CONFIRMED',confirmed_at=?3,confirmed_by=?4 WHERE project_id=?1 AND plan_id=?2",params![confirmation.project_id,confirmation.plan_id,now(),confirmation.confirmed_by]).map_err(error)?;
            audit(db,&confirmation.project_id,"confirm_revision_plan",&confirmation.plan_id,plan.request.source_version)?;
            get_plan(db,&confirmation.project_id,&confirmation.plan_id)?.ok_or("修订计划不存在".into())
        })
    }
    pub fn cancel_revision_plan(&self, project_id: &str, plan_id: &str) -> Result<RevisionPlan> {
        self.mutate_asset(project_id,|db,_| {
            let plan=get_plan(db,project_id,plan_id)?.ok_or("计划不存在或不属于当前项目")?;
            if plan.status==RevisionPlanStatus::Cancelled { return Err("计划已经取消".into()); }
            db.execute("UPDATE revision_plans SET status='CANCELLED',cancelled_at=?3 WHERE project_id=?1 AND plan_id=?2",params![project_id,plan_id,now()]).map_err(error)?;
            audit(db,project_id,"cancel_revision_plan",plan_id,plan.request.source_version)?;
            get_plan(db,project_id,plan_id)?.ok_or("修订计划不存在".into())
        })
    }
}

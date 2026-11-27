use crate::Project;
use crate::{
    assets::{asset_by_id, uuid},
    shots::{Binding, ShotObject, ShotReferenceBundle, ShotReferenceFile},
    Storage,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

#[path = "revision_store.rs"]
mod store;
use std::collections::BTreeSet;
pub(crate) use store::{all_plans, clear_plans, insert_plans, validate_plans};
pub use store::{
    RevisionPlan, RevisionPlanConfirmation, RevisionPlanInput, RevisionPlanPage, RevisionPlanStatus,
};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RevisionOperation {
    ReplaceCharacter,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterAttribute {
    Identity,
    Face,
    Hair,
}
impl CharacterAttribute {
    fn name(self) -> &'static str {
        match self {
            Self::Identity => "identity",
            Self::Face => "face",
            Self::Hair => "hair",
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionPlanRequest {
    pub project_id: String,
    pub shot_id: String,
    pub source_version: u32,
    pub operation: RevisionOperation,
    pub target_object_id: String,
    pub replacement_asset_id: String,
    pub replacement_asset_version: u32,
    pub allowed_changes: Vec<CharacterAttribute>,
    pub instruction: String,
}
#[derive(Debug, Serialize)]
pub struct PreservationConstraints {
    pub rules: Vec<&'static str>,
    pub other_object_ids: Vec<String>,
    pub target_bindings: Vec<Binding>,
}
#[derive(Debug, Serialize)]
pub struct PreparedRevisionPlan {
    pub schema_version: u32,
    pub status: &'static str,
    pub requires_human_confirmation: bool,
    pub request: RevisionPlanRequest,
    pub source: ShotReferenceBundle,
    pub replacement: ShotReferenceFile,
    pub proposed_target: ShotObject,
    pub preserve: PreservationConstraints,
    pub warnings: Vec<&'static str>,
}

fn validate_request(request: &RevisionPlanRequest) -> Result<BTreeSet<&'static str>> {
    for id in [
        &request.project_id,
        &request.shot_id,
        &request.target_object_id,
        &request.replacement_asset_id,
    ] {
        uuid(id)?;
    }
    if !(1..=100).contains(&request.source_version)
        || !(1..=100).contains(&request.replacement_asset_version)
    {
        return Err("源镜头和替换资产必须指定 1–100 的明确版本".into());
    }
    if request.instruction.trim().is_empty()
        || request.instruction.len() > 4096
        || request
            .instruction
            .chars()
            .any(|c| c.is_control() && !['\n', '\t'].contains(&c))
    {
        return Err("修改意见不能为空、超过 4096 UTF-8 字节或包含无效控制字符".into());
    }
    if !(1..=3).contains(&request.allowed_changes.len()) {
        return Err("人物替换须指定 1–3 个允许改变的属性".into());
    }
    let changes: BTreeSet<_> = request
        .allowed_changes
        .iter()
        .map(|attribute| attribute.name())
        .collect();
    if changes.len() != request.allowed_changes.len() || !changes.contains("identity") {
        return Err(
            "人物替换必须明确允许 identity，属性不得重复；仅支持 identity/face/hair".into(),
        );
    }
    Ok(changes)
}

impl Storage {
    pub fn prepare_revision_plan(
        &self,
        request: RevisionPlanRequest,
    ) -> Result<PreparedRevisionPlan> {
        validate_request(&request)?;
        let (project, mut db) = self.asset_connection(&request.project_id)?;
        let read = db.transaction().map_err(|e| e.to_string())?;
        self.prepare_revision_plan_in(&read, &project, request)
    }
    pub(crate) fn prepare_revision_plan_in(
        &self,
        read: &Connection,
        project: &Project,
        request: RevisionPlanRequest,
    ) -> Result<PreparedRevisionPlan> {
        let changes = validate_request(&request)?;
        if request.project_id != project.manifest.project_id {
            return Err("修订请求与当前项目不匹配".into());
        }
        // Resolve the adopted shot and replacement canonical from the same database snapshot.
        let source = self.shot_reference_bundle_in(read, project, &request.shot_id)?;
        if source.source.version != request.source_version {
            return Err(
                "源镜头版本不再是当前批准采用版本，请重新读取参考包并确认；未自动切换输入".into(),
            );
        }
        let target = source
            .source
            .objects
            .iter()
            .find(|object| object.object_id == request.target_object_id)
            .ok_or("目标对象不存在于指定的采用镜头版本")?;
        if target.role != "character"
            || !target
                .bindings
                .iter()
                .any(|binding| binding.attribute == "identity")
        {
            return Err("目标必须是具有明确身份绑定的人物对象".into());
        }
        if target.mask.is_none() {
            return Err("人物替换须先为目标绑定已批准的整帧 PNG 蒙版；矩形不能冒充像素蒙版".into());
        }
        let asset = asset_by_id(read, &request.project_id, &request.replacement_asset_id)?;
        if asset.asset_type != "Character" {
            return Err("替换来源必须是同项目的 Character 资产".into());
        }
        let selected = asset
            .versions
            .iter()
            .find(|version| version.version == request.replacement_asset_version)
            .ok_or("替换资产具体版本不存在")?;
        if !["APPROVED", "LOCKED"].contains(&selected.status.as_str()) {
            return Err("替换资产版本必须已批准或锁定，不能自动使用草稿".into());
        }
        for attribute in &changes {
            if !asset.canonical_bindings.iter().any(|binding| {
                binding.attribute == *attribute && binding.version == selected.version
            }) {
                return Err(format!(
                    "替换资产 V{:03} 不是 {attribute} 的当前明确权威来源；未自动选择其他版本",
                    selected.version
                ));
            }
        }
        let (path, _) = self.verify_version(project, selected)?;
        let preserved_bindings: Vec<_> = target
            .bindings
            .iter()
            .filter(|binding| !changes.contains(binding.attribute.as_str()))
            .cloned()
            .collect();
        let mut proposed_target = target.clone();
        proposed_target.bindings = preserved_bindings.clone();
        for attribute in &changes {
            proposed_target.bindings.push(Binding {
                attribute: (*attribute).into(),
                asset_id: asset.asset_id.clone(),
                asset_version: selected.version,
            });
        }
        proposed_target
            .bindings
            .sort_by(|a, b| a.attribute.cmp(&b.attribute));
        if proposed_target == *target {
            return Err("所选属性绑定没有变化，不能把空操作作为修订计划".into());
        }
        let preserve = PreservationConstraints {
            rules: vec![
                "composition",
                "camera_view",
                "lighting",
                "background",
                "other_objects",
                "target_pose_position",
                "target_region_and_mask",
                "non_target_pixels",
            ],
            other_object_ids: source
                .source
                .objects
                .iter()
                .filter(|object| object.object_id != target.object_id)
                .map(|object| object.object_id.clone())
                .collect(),
            target_bindings: preserved_bindings,
        };
        let replacement = ShotReferenceFile {
            asset_id: asset.asset_id.clone(),
            asset_version: selected.version,
            asset_type: asset.asset_type.clone(),
            name: asset.name.clone(),
            status: selected.status.clone(),
            relative_path: selected.relative_path.clone(),
            path: path.to_string_lossy().into(),
            checksum: selected.checksum.clone(),
            width: selected.width,
            height: selected.height,
            byte_size: selected.byte_size,
        };
        Ok(PreparedRevisionPlan {
            schema_version: 1,
            status: "PREVIEW_UNSAVED",
            requires_human_confirmation: true,
            request,
            source,
            replacement,
            proposed_target,
            preserve,
            warnings: vec![
                "仅为未保存、未批准的结构化计划预览；未创建生成任务或修改镜头。",
                "修改意见原文保留但未进行自然语言语义解析；请确认其与允许改变的属性一致。",
                "蒙版仅核验具体版本、文件与尺寸，未自动验证黑白/透明区域的语义。",
                "保留项是待执行约束，不是图像结果保证；严格保留非目标像素仍需合成与差异审核。",
                "读时文件校验不是持久化快照或租约，保存与执行前必须再次校验输入。",
            ],
        })
    }
}

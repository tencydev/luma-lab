use luma_core::{
    revisions::{CharacterAttribute, RevisionOperation, RevisionPlanRequest},
    Settings, Storage,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::{tempdir, TempDir};

#[path = "revision_plans/mod.rs"]
mod persisted;

struct Fixture {
    _local: TempDir,
    disk: TempDir,
    workspace: PathBuf,
    storage: Storage,
    project_id: String,
    other_project: String,
    root: PathBuf,
    shot_id: String,
    target_id: String,
    background_id: String,
    other_character_id: String,
    original_asset: String,
    replacement_asset: String,
    costume_asset: String,
    mask_asset: String,
    location_asset: String,
}
fn image(parent: &Path, name: &str) -> PathBuf {
    let path = parent.join(format!("{name}.png"));
    let mut bytes = include_bytes!("../icons/32x32.png").to_vec();
    bytes.extend_from_slice(name.as_bytes());
    fs::write(&path, bytes).unwrap();
    path
}
fn approved(
    storage: &Storage,
    project: &str,
    disk: &Path,
    name: &str,
    kind: &str,
    attributes: &[&str],
) -> String {
    let asset = storage
        .import_asset(project, &image(disk, name), name, kind, "", None)
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        storage
            .set_asset_status(project, &asset.asset_id, 1, status)
            .unwrap();
    }
    for attribute in attributes {
        storage
            .set_canonical_asset(project, &asset.asset_id, 1, attribute)
            .unwrap();
    }
    asset.asset_id
}
fn fixture() -> Fixture {
    let local = tempdir().unwrap();
    let disk = tempdir().unwrap();
    let workspace = fs::canonicalize(local.path()).unwrap();
    let storage = Storage::new(&workspace).unwrap();
    let settings = Settings {
        project_type: "film".into(),
        aspect_ratio: "16:9".into(),
        fps: 24.0,
        width: 1920,
        height: 1080,
        template: "standard".into(),
    };
    let project = storage
        .create(disk.path(), "Film", settings.clone())
        .unwrap();
    let other = storage.create(disk.path(), "Other", settings).unwrap();
    let id = &project.manifest.project_id;
    let original = approved(
        &storage,
        id,
        disk.path(),
        "Original A",
        "Character",
        &["identity", "face", "hair"],
    );
    let replacement = approved(
        &storage,
        id,
        disk.path(),
        "Replacement D",
        "Character",
        &["identity", "face", "hair"],
    );
    let costume = approved(
        &storage,
        id,
        disk.path(),
        "Costume",
        "Costume",
        &["costume"],
    );
    let mask = approved(&storage, id, disk.path(), "Mask", "Mask", &[]);
    let location = approved(
        &storage,
        id,
        disk.path(),
        "Location",
        "Location",
        &["architecture"],
    );
    let shot = storage.create_shot(id, "S012", "Revision source").unwrap();
    storage
        .import_shot_image(id, &shot.shot_id, &image(disk.path(), "base"))
        .unwrap();
    let target_id = uuid::Uuid::new_v4().to_string();
    let background_id = uuid::Uuid::new_v4().to_string();
    let other_character_id = uuid::Uuid::new_v4().to_string();
    let objects = serde_json::from_value(json!([
        {"object_id":target_id,"name":"A","role":"character","x":0.1,"y":0.2,"width":0.3,"height":0.4,"z_index":2,
         "bindings":[{"attribute":"identity","asset_id":original,"asset_version":1},
            {"attribute":"face","asset_id":original,"asset_version":1},
            {"attribute":"hair","asset_id":original,"asset_version":1},
            {"attribute":"costume","asset_id":costume,"asset_version":1}],
         "mask":{"asset_id":mask,"asset_version":1}},
        {"object_id":background_id,"name":"C","role":"background","x":0.0,"y":0.0,"width":1.0,"height":1.0,"z_index":0,
         "bindings":[{"attribute":"architecture","asset_id":location,"asset_version":1}],"mask":null},
        {"object_id":other_character_id,"name":"B","role":"character","x":0.6,"y":0.2,"width":0.3,"height":0.4,"z_index":1,
         "bindings":[{"attribute":"identity","asset_id":original,"asset_version":1}],"mask":null}
    ])).unwrap();
    storage
        .save_shot_scene(id, &shot.shot_id, 1, "Keep camera and lighting", objects)
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        storage
            .set_shot_status(id, &shot.shot_id, 2, status)
            .unwrap();
    }
    storage
        .import_shot_image(id, &shot.shot_id, &image(disk.path(), "new-draft-base"))
        .unwrap();
    Fixture {
        _local: local,
        disk,
        workspace,
        storage,
        project_id: id.clone(),
        other_project: other.manifest.project_id,
        root: project.root.into(),
        shot_id: shot.shot_id,
        target_id,
        background_id,
        other_character_id,
        original_asset: original,
        replacement_asset: replacement,
        costume_asset: costume,
        mask_asset: mask,
        location_asset: location,
    }
}
impl Fixture {
    fn request(&self) -> RevisionPlanRequest {
        RevisionPlanRequest {
            project_id: self.project_id.clone(),
            shot_id: self.shot_id.clone(),
            source_version: 2,
            operation: RevisionOperation::ReplaceCharacter,
            target_object_id: self.target_id.clone(),
            replacement_asset_id: self.replacement_asset.clone(),
            replacement_asset_version: 1,
            allowed_changes: vec![CharacterAttribute::Identity, CharacterAttribute::Face],
            instruction: "将 A 的身份与面部换成 D；发型、服装、其他人物、背景及构图不变。".into(),
        }
    }
    fn counters(&self) -> (u64, u64) {
        let db = rusqlite::Connection::open(
            self.workspace
                .join("project-workspaces")
                .join(format!("{}.sqlite3", self.project_id)),
        )
        .unwrap();
        (
            db.query_row("SELECT revision FROM project_meta", [], |r| r.get(0))
                .unwrap(),
            db.query_row("SELECT COUNT(*) FROM audit_logs", [], |r| r.get(0))
                .unwrap(),
        )
    }
}
fn tree(root: &Path) -> Vec<(PathBuf, String)> {
    let mut result = Vec::new();
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            result.extend(tree(&path));
        } else {
            result.push((
                path.clone(),
                format!("{:x}", Sha256::digest(fs::read(path).unwrap())),
            ));
        }
    }
    result.sort();
    result
}

#[test]
fn preview_prepares_exact_changes_and_preservation_without_saving_or_approving() {
    let f = fixture();
    f.storage
        .set_asset_status(&f.project_id, &f.replacement_asset, 1, "LOCKED")
        .unwrap();
    // New unapproved versions must not replace explicitly selected approved canonical inputs.
    f.storage
        .import_asset(
            &f.project_id,
            &image(f.disk.path(), "D-draft"),
            "D",
            "Character",
            "",
            Some(&f.replacement_asset),
        )
        .unwrap();
    f.storage
        .import_asset(
            &f.project_id,
            &image(f.disk.path(), "A-new"),
            "A",
            "Character",
            "",
            Some(&f.original_asset),
        )
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        f.storage
            .set_asset_status(&f.project_id, &f.original_asset, 2, status)
            .unwrap();
    }
    f.storage
        .set_canonical_asset(&f.project_id, &f.original_asset, 2, "identity")
        .unwrap();
    let before = tree(f.disk.path());
    let counters = f.counters();
    let shot_before =
        serde_json::to_value(f.storage.get_shot(&f.project_id, &f.shot_id).unwrap()).unwrap();
    let prepared = f.storage.prepare_revision_plan(f.request()).unwrap();
    assert_eq!(prepared.schema_version, 1);
    assert_eq!(prepared.status, "PREVIEW_UNSAVED");
    assert!(prepared.requires_human_confirmation);
    assert_eq!(prepared.source.source.version, 2);
    assert_eq!(prepared.source.source.status, "APPROVED");
    assert_eq!(prepared.source.source.base_asset_version, 1);
    assert_eq!(prepared.replacement.asset_id, f.replacement_asset);
    assert_eq!(prepared.replacement.asset_version, 1);
    assert_eq!(prepared.replacement.status, "LOCKED");
    assert_eq!(
        prepared.replacement.checksum,
        format!(
            "{:x}",
            Sha256::digest(fs::read(&prepared.replacement.path).unwrap())
        )
    );
    assert!(Path::new(&prepared.replacement.path).starts_with(&f.root));
    let original = prepared
        .source
        .source
        .objects
        .iter()
        .find(|object| object.object_id == f.target_id)
        .unwrap();
    let mut expected = original.clone();
    for binding in &mut expected.bindings {
        if ["identity", "face"].contains(&binding.attribute.as_str()) {
            binding.asset_id = f.replacement_asset.clone();
        }
    }
    assert_eq!(prepared.proposed_target, expected);
    assert_eq!(
        prepared.proposed_target.mask.as_ref().unwrap().asset_id,
        f.mask_asset
    );
    assert_eq!(
        prepared
            .preserve
            .target_bindings
            .iter()
            .map(|b| (b.attribute.as_str(), b.asset_id.as_str(), b.asset_version))
            .collect::<Vec<_>>(),
        vec![
            ("costume", f.costume_asset.as_str(), 1),
            ("hair", f.original_asset.as_str(), 1)
        ]
    );
    assert_eq!(
        prepared.preserve.other_object_ids,
        vec![f.background_id.clone(), f.other_character_id.clone()]
    );
    assert!(prepared.preserve.rules.contains(&"non_target_pixels"));
    assert_eq!(
        prepared.source.source.camera_note,
        "Keep camera and lighting"
    );
    assert_eq!(prepared.request.instruction, f.request().instruction);
    assert!(prepared
        .warnings
        .iter()
        .any(|warning| warning.contains("未进行自然语言语义解析")));
    assert_eq!(
        serde_json::to_value(&prepared).unwrap(),
        serde_json::to_value(f.storage.prepare_revision_plan(f.request()).unwrap()).unwrap()
    );
    assert_eq!(
        serde_json::to_value(f.storage.get_shot(&f.project_id, &f.shot_id).unwrap()).unwrap(),
        shot_before
    );
    let mut identity_only = f.request();
    identity_only.allowed_changes = vec![CharacterAttribute::Identity];
    identity_only.instruction = "仅替换身份参考；未列属性保持".into();
    let identity_only = f.storage.prepare_revision_plan(identity_only).unwrap();
    assert!(identity_only
        .preserve
        .target_bindings
        .iter()
        .any(|binding| binding.attribute == "face" && binding.asset_id == f.original_asset));
    let mut with_hair = f.request();
    with_hair.allowed_changes.push(CharacterAttribute::Hair);
    with_hair.instruction = "明确替换身份、面部与发型参考；服装保持".into();
    let with_hair = f.storage.prepare_revision_plan(with_hair).unwrap();
    assert_eq!(with_hair.preserve.target_bindings.len(), 1);
    assert_eq!(with_hair.preserve.target_bindings[0].attribute, "costume");
    assert_eq!(tree(f.disk.path()), before);
    assert_eq!(f.counters(), counters);
}

#[test]
fn preview_rejects_stale_sources_and_noncanonical_unapproved_or_foreign_replacements() {
    let f = fixture();
    let before = f.counters();
    for source_version in [0, 1, 3, 101] {
        let mut request = f.request();
        request.source_version = source_version;
        assert!(f.storage.prepare_revision_plan(request).is_err());
    }
    let foreign = approved(
        &f.storage,
        &f.other_project,
        f.disk.path(),
        "Foreign",
        "Character",
        &["identity", "face"],
    );
    for asset_id in [
        foreign,
        f.location_asset.clone(),
        uuid::Uuid::new_v4().to_string(),
    ] {
        let mut request = f.request();
        request.replacement_asset_id = asset_id;
        assert!(f.storage.prepare_revision_plan(request).is_err());
    }
    f.storage
        .import_asset(
            &f.project_id,
            &image(f.disk.path(), "replacement-v2"),
            "D",
            "Character",
            "",
            Some(&f.replacement_asset),
        )
        .unwrap();
    let mut request = f.request();
    request.replacement_asset_version = 2;
    assert!(f
        .storage
        .prepare_revision_plan(request.clone())
        .unwrap_err()
        .contains("已批准"));
    for status in ["REVIEW", "APPROVED"] {
        f.storage
            .set_asset_status(&f.project_id, &f.replacement_asset, 2, status)
            .unwrap();
    }
    assert!(f
        .storage
        .prepare_revision_plan(request.clone())
        .unwrap_err()
        .contains("当前明确权威"));
    f.storage
        .set_canonical_asset(&f.project_id, &f.replacement_asset, 2, "identity")
        .unwrap();
    assert!(f
        .storage
        .prepare_revision_plan(f.request())
        .unwrap_err()
        .contains("当前明确权威"));
    assert!(f
        .storage
        .prepare_revision_plan(request.clone())
        .unwrap_err()
        .contains("face"));
    f.storage
        .set_canonical_asset(&f.project_id, &f.replacement_asset, 2, "face")
        .unwrap();
    assert_eq!(
        f.storage
            .prepare_revision_plan(request)
            .unwrap()
            .replacement
            .asset_version,
        2
    );
    let mut no_version = f.request();
    no_version.replacement_asset_version = 100;
    assert!(f
        .storage
        .prepare_revision_plan(no_version)
        .unwrap_err()
        .contains("不存在"));
    let counters = f.counters();
    assert!(counters.0 > before.0); // Only explicit test setup above wrote canonical/version state.
    f.storage
        .set_shot_status(&f.project_id, &f.shot_id, 3, "REVIEW")
        .unwrap();
    f.storage
        .set_shot_status(&f.project_id, &f.shot_id, 3, "APPROVED")
        .unwrap();
    assert!(f
        .storage
        .prepare_revision_plan(f.request())
        .unwrap_err()
        .contains("源镜头版本"));
}

#[test]
fn preview_requires_identified_character_and_its_own_approved_mask() {
    let f = fixture();
    for target_id in [
        uuid::Uuid::new_v4().to_string(),
        f.background_id.clone(),
        f.other_character_id.clone(),
    ] {
        let mut request = f.request();
        request.target_object_id = target_id;
        assert!(f.storage.prepare_revision_plan(request).is_err());
    }
    let original = f.storage.get_shot(&f.project_id, &f.shot_id).unwrap();
    for mode in ["no-mask", "no-identity", "background"] {
        let mut objects = original.versions[1].objects.clone();
        let target = objects
            .iter_mut()
            .find(|object| object.object_id == f.target_id)
            .unwrap();
        match mode {
            "no-mask" => target.mask = None,
            "no-identity" => target
                .bindings
                .retain(|binding| binding.attribute != "identity"),
            _ => target.role = "background".into(),
        }
        let saved = f
            .storage
            .save_shot_scene(&f.project_id, &f.shot_id, 2, "", objects)
            .unwrap();
        let version = saved.versions.last().unwrap().version;
        for status in ["REVIEW", "APPROVED"] {
            f.storage
                .set_shot_status(&f.project_id, &f.shot_id, version, status)
                .unwrap();
        }
        let mut request = f.request();
        request.source_version = version;
        let error = f.storage.prepare_revision_plan(request).unwrap_err();
        assert!(
            error.contains(if mode == "no-mask" {
                "蒙版"
            } else {
                "身份绑定"
            }),
            "{error}"
        );
    }
    f.storage
        .adopt_shot_version(&f.project_id, &f.shot_id, 2)
        .unwrap();
    let mut request = f.request();
    request.replacement_asset_id = f.original_asset.clone();
    assert!(f
        .storage
        .prepare_revision_plan(request)
        .unwrap_err()
        .contains("空操作"));
}

#[test]
fn preview_request_contract_rejects_unsupported_edits_paths_and_conflicting_fields() {
    let f = fixture();
    let before = tree(f.disk.path());
    let counters = f.counters();
    for (field, value) in [
        ("operation", json!("replace_background")),
        ("allowed_changes", json!(["identity", "costume"])),
        ("allowed_changes", json!(["identity", "identity"])),
        ("allowed_changes", json!(["face"])),
        ("allowed_changes", json!([])),
        ("source_version", json!(-1)),
        ("source_version", json!(null)),
        ("instruction", json!("  \n\t")),
        ("instruction", json!("x".repeat(4097))),
        ("instruction", json!("change\u{0}identity")),
        ("project_id", json!("/etc/passwd")),
        ("shot_id", json!("S012")),
        ("target_object_id", json!("not-a-uuid")),
        ("replacement_asset_id", json!("../asset.png")),
        ("output_path", json!("/tmp/output.png")),
        ("status", json!("APPROVED")),
        ("preserve", json!([])),
    ] {
        let mut value_request = serde_json::to_value(f.request()).unwrap();
        value_request[field] = value;
        if let Ok(request) = serde_json::from_value::<RevisionPlanRequest>(value_request) {
            assert!(
                f.storage.prepare_revision_plan(request).is_err(),
                "accepted invalid {field}"
            );
        }
    }
    assert_eq!(tree(f.disk.path()), before);
    assert_eq!(f.counters(), counters);
}

#[test]
fn preview_verifies_all_source_and_replacement_files_and_keeps_offline_metadata() {
    let f = fixture();
    let preview = f.storage.prepare_revision_plan(f.request()).unwrap();
    let counters = f.counters();
    let source =
        serde_json::to_value(f.storage.get_shot(&f.project_id, &f.shot_id).unwrap()).unwrap();
    let mut paths: Vec<_> = preview
        .source
        .files
        .iter()
        .map(|file| PathBuf::from(&file.path))
        .collect();
    paths.push(PathBuf::from(&preview.replacement.path));
    for asset_id in [&f.original_asset, &f.replacement_asset, &f.mask_asset] {
        let asset = f.storage.get_asset(&f.project_id, asset_id).unwrap();
        paths.push(f.root.join(&asset.versions[0].thumbnail_path));
    }
    for path in paths {
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, b"damaged input").unwrap();
        assert!(f.storage.prepare_revision_plan(f.request()).is_err());
        fs::write(&path, bytes).unwrap();
    }
    let replacement = PathBuf::from(&preview.replacement.path);
    let held = replacement.with_extension("held");
    fs::rename(&replacement, &held).unwrap();
    assert!(f.storage.prepare_revision_plan(f.request()).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.disk.path().join("Replacement D.png"), &replacement).unwrap();
        assert!(f.storage.prepare_revision_plan(f.request()).is_err());
        fs::rename(&replacement, replacement.with_extension("rejected-link")).unwrap();
    }
    fs::rename(&held, &replacement).unwrap();
    f.storage.prepare_revision_plan(f.request()).unwrap();
    fs::rename(&f.root, f.disk.path().join("offline")).unwrap();
    assert!(f
        .storage
        .prepare_revision_plan(f.request())
        .unwrap_err()
        .contains("离线"));
    assert_eq!(
        serde_json::to_value(f.storage.get_shot(&f.project_id, &f.shot_id).unwrap()).unwrap(),
        source
    );
    assert_eq!(f.counters(), counters);
}

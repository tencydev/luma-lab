use super::*;
use luma_core::revisions::{RevisionPlan, RevisionPlanConfirmation, RevisionPlanStatus};

fn create(f: &Fixture) -> RevisionPlan {
    f.storage
        .create_revision_plan(&uuid::Uuid::new_v4().to_string(), f.request())
        .unwrap()
}
fn confirmation(f: &Fixture, plan: &RevisionPlan) -> RevisionPlanConfirmation {
    RevisionPlanConfirmation {
        project_id: f.project_id.clone(),
        plan_id: plan.plan_id.clone(),
        expected_digest: plan.input_digest.clone(),
        confirmed_by: "test-reviewer".into(),
    }
}
fn latest(root: &Path) -> PathBuf {
    let mut files: Vec<_> = fs::read_dir(root.join(".lumalab/metadata/assets"))
        .unwrap()
        .map(|item| item.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("snapshot-")
                && p.extension().is_some_and(|e| e == "json")
        })
        .collect();
    files.sort();
    files.pop().unwrap()
}
fn materials(root: &Path) -> Vec<(PathBuf, String)> {
    tree(root)
        .into_iter()
        .filter(|(p, _)| p.extension().is_some_and(|e| e == "png" || e == "jpg"))
        .collect()
}
// Keep the canonical payload field order used by the real snapshot serializer.
fn payload(raw: &str) -> &str {
    let start = raw.find("\"payload\":").unwrap() + "\"payload\":".len();
    &raw[start..raw.len() - 1]
}
fn envelope(payload: &str) -> String {
    format!(
        "{{\"checksum\":\"{:x}\",\"payload\":{payload}}}",
        Sha256::digest(payload.as_bytes())
    )
}

#[test]
fn plan_save_confirm_reopen_migrate_and_later_asset_writes_preserve_all_relations() {
    let f = fixture();
    let before = materials(f.disk.path());
    let source =
        serde_json::to_value(f.storage.get_shot(&f.project_id, &f.shot_id).unwrap()).unwrap();
    let counters = f.counters();
    let plan = create(&f);
    assert_eq!(plan.status, RevisionPlanStatus::Draft);
    assert!(plan.confirmed_at.is_none());
    assert_eq!(plan.input_digest.len(), 64);
    assert!(plan
        .inputs
        .iter()
        .all(|input| !Path::new(&input.relative_path).is_absolute()));
    assert_eq!(plan.inputs.len(), 6); // Base, original character, costume, mask, location, replacement.
    assert_eq!(
        serde_json::to_value(&plan).unwrap(),
        serde_json::to_value(
            f.storage
                .get_revision_plan(&f.project_id, &plan.plan_id)
                .unwrap()
        )
        .unwrap()
    );
    let list = f.storage.list_revision_plans(&f.project_id, 0, 1).unwrap();
    assert_eq!(list.total, 1);
    assert_eq!(list.items[0].plan_id, plan.plan_id);
    assert_eq!(
        f.storage
            .list_revision_plans(&f.project_id, 1, 1)
            .unwrap()
            .items
            .len(),
        0
    );
    let confirmed = f
        .storage
        .confirm_revision_plan(confirmation(&f, &plan))
        .unwrap();
    assert_eq!(confirmed.status, RevisionPlanStatus::Confirmed);
    assert_eq!(confirmed.input_digest, plan.input_digest);
    assert_eq!(confirmed.confirmed_by.as_deref(), Some("test-reviewer"));
    assert!(confirmed.confirmed_at.is_some());
    assert_eq!(f.counters(), (counters.0 + 2, counters.1 + 2));
    assert_eq!(
        serde_json::to_value(f.storage.get_shot(&f.project_id, &f.shot_id).unwrap()).unwrap(),
        source
    );
    assert_eq!(materials(f.disk.path()), before);
    let reopened = Storage::new(&f.workspace).unwrap();
    assert_eq!(
        serde_json::to_value(
            reopened
                .get_revision_plan(&f.project_id, &plan.plan_id)
                .unwrap()
        )
        .unwrap(),
        serde_json::to_value(&confirmed).unwrap()
    );
    reopened
        .import_asset(
            &f.project_id,
            &image(f.disk.path(), "after-plan"),
            "Extra",
            "Reference",
            "",
            None,
        )
        .unwrap();
    let raw = fs::read_to_string(latest(&f.root)).unwrap();
    let snapshot: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(snapshot["payload"]["schema_version"], 3);
    assert_eq!(
        snapshot["payload"]["revision_plans"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(!raw.contains(f.root.to_str().unwrap()));
    assert!(!raw.contains(f.workspace.to_str().unwrap()));
    let moved = f.disk.path().join("Moved");
    fs::rename(&f.root, &moved).unwrap();
    let moved = fs::canonicalize(moved).unwrap();
    let fresh_dir = tempdir().unwrap();
    let fresh = Storage::new(fresh_dir.path()).unwrap();
    fresh.open(&moved, Some(&f.project_id)).unwrap();
    let restored = fresh
        .get_revision_plan(&f.project_id, &plan.plan_id)
        .unwrap();
    assert_eq!(
        serde_json::to_value(restored).unwrap(),
        serde_json::to_value(&confirmed).unwrap()
    );
    assert_eq!(
        serde_json::to_value(fresh.get_shot(&f.project_id, &f.shot_id).unwrap()).unwrap(),
        source
    );
    let preview = fresh.prepare_revision_plan(confirmed.request).unwrap();
    assert!(Path::new(&preview.replacement.path).starts_with(moved));
}

#[test]
fn confirmation_checks_digest_reviewer_current_canonical_and_adopted_source_without_silent_updates()
{
    let f = fixture();
    let plan = create(&f);
    let counters = f.counters();
    let snapshots = tree(&f.root);
    assert!(f
        .storage
        .create_revision_plan(&plan.plan_id, f.request())
        .is_err());
    for reviewer in ["".into(), "x".repeat(121), "bad\nname".into()] {
        let mut c = confirmation(&f, &plan);
        c.confirmed_by = reviewer;
        assert!(f.storage.confirm_revision_plan(c).is_err());
    }
    let mut c = confirmation(&f, &plan);
    c.expected_digest = "0".repeat(64);
    assert!(f
        .storage
        .confirm_revision_plan(c)
        .unwrap_err()
        .contains("指纹"));
    assert_eq!(tree(&f.root), snapshots);
    assert_eq!(f.counters(), counters);
    f.storage
        .import_asset(
            &f.project_id,
            &image(f.disk.path(), "D-updated"),
            "D",
            "Character",
            "",
            Some(&f.replacement_asset),
        )
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        f.storage
            .set_asset_status(&f.project_id, &f.replacement_asset, 2, status)
            .unwrap();
    }
    f.storage
        .set_canonical_asset(&f.project_id, &f.replacement_asset, 2, "identity")
        .unwrap();
    let counters = f.counters();
    let files = tree(&f.root);
    assert!(f
        .storage
        .confirm_revision_plan(confirmation(&f, &plan))
        .unwrap_err()
        .contains("权威"));
    assert_eq!(f.counters(), counters);
    assert_eq!(tree(&f.root), files);
    let unchanged = f
        .storage
        .get_revision_plan(&f.project_id, &plan.plan_id)
        .unwrap();
    assert_eq!(unchanged.status, RevisionPlanStatus::Draft);
    assert_eq!(unchanged.input_digest, plan.input_digest);
    f.storage
        .set_canonical_asset(&f.project_id, &f.replacement_asset, 1, "identity")
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        f.storage
            .set_shot_status(&f.project_id, &f.shot_id, 3, status)
            .unwrap();
    }
    assert!(f
        .storage
        .confirm_revision_plan(confirmation(&f, &plan))
        .unwrap_err()
        .contains("源镜头版本"));
    f.storage
        .adopt_shot_version(&f.project_id, &f.shot_id, 2)
        .unwrap();
    f.storage
        .confirm_revision_plan(confirmation(&f, &plan))
        .unwrap();
    let counters = f.counters();
    assert!(f
        .storage
        .confirm_revision_plan(confirmation(&f, &plan))
        .is_err());
    assert_eq!(f.counters(), counters);
    let cancelled = f
        .storage
        .cancel_revision_plan(&f.project_id, &plan.plan_id)
        .unwrap();
    assert_eq!(cancelled.status, RevisionPlanStatus::Cancelled);
    assert!(cancelled.cancelled_at.is_some());
    assert!(cancelled.confirmed_at.is_some());
    assert_eq!(cancelled.confirmed_by.as_deref(), Some("test-reviewer"));
    assert!(f
        .storage
        .confirm_revision_plan(confirmation(&f, &plan))
        .is_err());
    assert!(f
        .storage
        .cancel_revision_plan(&f.project_id, &plan.plan_id)
        .is_err());
}

#[test]
fn active_plan_references_protect_versions_and_cancelled_history_recovers_without_current_canonical(
) {
    let f = fixture();
    let plan = create(&f);
    f.storage
        .import_asset(
            &f.project_id,
            &image(f.disk.path(), "D-new"),
            "D",
            "Character",
            "",
            Some(&f.replacement_asset),
        )
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        f.storage
            .set_asset_status(&f.project_id, &f.replacement_asset, 2, status)
            .unwrap();
    }
    for attr in ["identity", "face", "hair"] {
        f.storage
            .set_canonical_asset(&f.project_id, &f.replacement_asset, 2, attr)
            .unwrap();
    }
    assert!(f
        .storage
        .set_asset_status(&f.project_id, &f.replacement_asset, 1, "ARCHIVED")
        .unwrap_err()
        .contains("active revision plan"));
    for status in ["REVIEW", "APPROVED"] {
        f.storage
            .set_shot_status(&f.project_id, &f.shot_id, 3, status)
            .unwrap();
    }
    assert!(f
        .storage
        .set_shot_status(&f.project_id, &f.shot_id, 2, "ARCHIVED")
        .unwrap_err()
        .contains("active revision plan"));
    let cancelled = f
        .storage
        .cancel_revision_plan(&f.project_id, &plan.plan_id)
        .unwrap();
    f.storage
        .set_asset_status(&f.project_id, &f.replacement_asset, 1, "ARCHIVED")
        .unwrap();
    f.storage
        .set_shot_status(&f.project_id, &f.shot_id, 2, "ARCHIVED")
        .unwrap();
    let db = rusqlite::Connection::open(
        f.workspace
            .join("project-workspaces")
            .join(format!("{}.sqlite3", f.project_id)),
    )
    .unwrap();
    db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    assert!(db
        .execute(
            "UPDATE revision_plans SET instruction='overwrite' WHERE plan_id=?1",
            [&plan.plan_id]
        )
        .is_err());
    assert!(db
        .execute(
            "UPDATE revision_plan_inputs SET checksum=?2 WHERE plan_id=?1",
            rusqlite::params![plan.plan_id, "0".repeat(64)]
        )
        .is_err());
    assert!(db.execute("UPDATE revision_plan_attributes SET attribute='hair' WHERE plan_id=?1 AND attribute='face'",[&plan.plan_id]).is_err());
    assert!(db
        .execute(
            "DELETE FROM asset_versions WHERE asset_id=?1 AND version=1",
            [&f.replacement_asset]
        )
        .is_err());
    let fresh_dir = tempdir().unwrap();
    let fresh = Storage::new(fresh_dir.path()).unwrap();
    fresh.open(&f.root, Some(&f.project_id)).unwrap();
    assert_eq!(
        serde_json::to_value(
            fresh
                .get_revision_plan(&f.project_id, &plan.plan_id)
                .unwrap()
        )
        .unwrap(),
        serde_json::to_value(cancelled).unwrap()
    );
}

#[test]
fn failed_file_checks_and_snapshot_publication_roll_back_plan_changes() {
    let f = fixture();
    let plan = create(&f);
    let before = f.counters();
    let files = tree(&f.root);
    let preview = f.storage.prepare_revision_plan(f.request()).unwrap();
    for file in preview
        .source
        .files
        .iter()
        .chain(std::iter::once(&preview.replacement))
    {
        let bytes = fs::read(&file.path).unwrap();
        fs::write(&file.path, b"damaged").unwrap();
        let result = f.storage.confirm_revision_plan(confirmation(&f, &plan));
        fs::write(&file.path, bytes).unwrap();
        assert!(result.is_err());
    }
    assert_eq!(f.counters(), before);
    assert_eq!(tree(&f.root), files);
    assert_eq!(
        f.storage
            .get_revision_plan(&f.project_id, &plan.plan_id)
            .unwrap()
            .status,
        RevisionPlanStatus::Draft
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let snapshots = f.root.join(".lumalab/metadata/assets");
        let permissions = fs::metadata(&snapshots).unwrap().permissions();
        fs::set_permissions(&snapshots, fs::Permissions::from_mode(0o555)).unwrap();
        let new_id = uuid::Uuid::new_v4().to_string();
        let create_result = f.storage.create_revision_plan(&new_id, f.request());
        let confirm_result = f.storage.confirm_revision_plan(confirmation(&f, &plan));
        fs::set_permissions(&snapshots, permissions).unwrap();
        assert!(create_result.is_err());
        assert!(confirm_result.is_err());
        assert!(f.storage.get_revision_plan(&f.project_id, &new_id).is_err());
        assert_eq!(
            f.storage
                .get_revision_plan(&f.project_id, &plan.plan_id)
                .unwrap()
                .status,
            RevisionPlanStatus::Draft
        );
        assert_eq!(f.counters(), before);
        assert_eq!(tree(&f.root), files);
    }
}

#[test]
fn schema_two_upgrade_and_invalid_plan_snapshot_do_not_erase_cached_business_data() {
    let f = fixture();
    let path = latest(&f.root);
    let raw = fs::read_to_string(&path).unwrap();
    let old_payload = payload(&raw).replacen("\"schema_version\":3", "\"schema_version\":2", 1);
    fs::write(&path, envelope(&old_payload)).unwrap();
    let db = rusqlite::Connection::open(
        f.workspace
            .join("project-workspaces")
            .join(format!("{}.sqlite3", f.project_id)),
    )
    .unwrap();
    db.execute_batch("DROP TRIGGER revision_asset_status; DROP TRIGGER revision_source_status; DROP TABLE revision_plan_inputs; DROP TABLE revision_plan_attributes; DROP TABLE revision_plans; DELETE FROM schema_migrations WHERE version=3;").unwrap();
    let fresh_dir = tempdir().unwrap();
    let fresh = Storage::new(fresh_dir.path()).unwrap();
    fresh.open(&f.root, Some(&f.project_id)).unwrap();
    assert_eq!(
        fresh
            .list_revision_plans(&f.project_id, 0, 24)
            .unwrap()
            .total,
        0
    );
    let plan = create(&f); // Existing schema-2 working database is migrated, not replaced.
    assert_eq!(
        db.query_row("SELECT MAX(version) FROM schema_migrations", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        3
    );
    assert_eq!(
        fresh
            .get_revision_plan(&f.project_id, &plan.plan_id)
            .unwrap()
            .input_digest,
        plan.input_digest
    );
    let raw = fs::read_to_string(latest(&f.root)).unwrap();
    let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let old_revision = value["payload"]["revision"].as_u64().unwrap();
    let next = old_revision + 1;
    let bad_payload = payload(&raw)
        .replacen(
            &format!("\"revision\":{old_revision}"),
            &format!("\"revision\":{next}"),
            1,
        )
        .replacen(&plan.input_digest, &"0".repeat(64), 1);
    let bad = f
        .root
        .join(".lumalab/metadata/assets")
        .join(format!("snapshot-{next:020}-{}.json", uuid::Uuid::new_v4()));
    fs::write(&bad, envelope(&bad_payload)).unwrap();
    let counters = f.counters();
    assert!(f
        .storage
        .get_revision_plan(&f.project_id, &plan.plan_id)
        .unwrap_err()
        .contains("指纹"));
    assert_eq!(f.counters(), counters);
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM revision_plans", [], |r| r
            .get::<_, u32>(0))
            .unwrap(),
        1
    );
    let empty_dir = tempdir().unwrap();
    let empty = Storage::new(empty_dir.path()).unwrap();
    empty.open(&f.root, Some(&f.project_id)).unwrap();
    assert!(empty
        .get_revision_plan(&f.project_id, &plan.plan_id)
        .is_err());
    fs::rename(&bad, bad.with_extension("rejected")).unwrap();
    let current_payload = payload(&raw);
    let split = current_payload.rfind(",\"revision_plans\":").unwrap();
    let legacy = format!("{}}}", &current_payload[..split])
        .replacen("\"schema_version\":3", "\"schema_version\":2", 1)
        .replacen(
            &format!("\"revision\":{old_revision}"),
            &format!("\"revision\":{next}"),
            1,
        );
    fs::write(&bad, envelope(&legacy)).unwrap();
    assert!(f
        .storage
        .get_revision_plan(&f.project_id, &plan.plan_id)
        .unwrap_err()
        .contains("旧格式"));
    assert_eq!(f.counters(), counters);
    fs::rename(&bad, bad.with_extension("legacy-rejected")).unwrap();
    assert_eq!(
        f.storage
            .get_revision_plan(&f.project_id, &plan.plan_id)
            .unwrap()
            .input_digest,
        plan.input_digest
    );
}

#[test]
fn plan_ids_projects_pagination_and_offline_metadata_are_isolated() {
    let f = fixture();
    let plan = create(&f);
    let before = f.counters();
    assert!(f
        .storage
        .get_revision_plan(&f.other_project, &plan.plan_id)
        .is_err());
    let mut wrong = confirmation(&f, &plan);
    wrong.project_id = f.other_project.clone();
    assert!(f.storage.confirm_revision_plan(wrong).is_err());
    assert!(f
        .storage
        .cancel_revision_plan(&f.other_project, &plan.plan_id)
        .is_err());
    assert_eq!(
        f.storage
            .list_revision_plans(&f.other_project, 0, 24)
            .unwrap()
            .total,
        0
    );
    assert!(f
        .storage
        .create_revision_plan("../plan", f.request())
        .is_err());
    assert!(f.storage.get_revision_plan(&f.project_id, "bad").is_err());
    assert!(f.storage.list_revision_plans(&f.project_id, 0, 0).is_err());
    assert!(f
        .storage
        .list_revision_plans(&f.project_id, 0, 101)
        .is_err());
    fs::rename(&f.root, f.disk.path().join("offline")).unwrap();
    assert_eq!(
        f.storage
            .get_revision_plan(&f.project_id, &plan.plan_id)
            .unwrap()
            .input_digest,
        plan.input_digest
    );
    assert_eq!(
        f.storage
            .list_revision_plans(&f.project_id, 0, 24)
            .unwrap()
            .total,
        1
    );
    assert!(f
        .storage
        .confirm_revision_plan(confirmation(&f, &plan))
        .is_err());
    assert!(f
        .storage
        .cancel_revision_plan(&f.project_id, &plan.plan_id)
        .is_err());
    assert!(f
        .storage
        .create_revision_plan(&uuid::Uuid::new_v4().to_string(), f.request())
        .is_err());
    assert_eq!(f.counters(), before);
}

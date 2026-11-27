use super::*;
use crate::storage::Settings;
use tempfile::{tempdir, TempDir};
struct Fixture {
    local: TempDir,
    disk: TempDir,
    service: Storage,
    project: Project,
}
fn fixture() -> Fixture {
    let local = tempdir().unwrap();
    let disk = tempdir().unwrap();
    let service = Storage::new(local.path()).unwrap();
    let project = service
        .create(
            disk.path(),
            "Film",
            Settings {
                project_type: "film".into(),
                aspect_ratio: "16:9".into(),
                fps: 24.0,
                width: 1920,
                height: 1080,
                template: "standard".into(),
            },
        )
        .unwrap();
    Fixture {
        local,
        disk,
        service,
        project,
    }
}
fn image(f: &Fixture, name: &str) -> std::path::PathBuf {
    let path = f.disk.path().join(format!("{name}.png"));
    let mut bytes = include_bytes!("../icons/32x32.png").to_vec();
    bytes.extend_from_slice(name.as_bytes());
    fs::write(&path, bytes).unwrap();
    path
}
fn approved(f: &Fixture, name: &str, kind: &str, attribute: Option<&str>) -> Asset {
    let asset = f
        .service
        .import_asset(
            &f.project.manifest.project_id,
            &image(f, name),
            name,
            kind,
            "",
            None,
        )
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        f.service
            .set_asset_status(&asset.project_id, &asset.asset_id, 1, status)
            .unwrap();
    }
    if let Some(attribute) = attribute {
        f.service
            .set_canonical_asset(&asset.project_id, &asset.asset_id, 1, attribute)
            .unwrap();
    }
    f.service
        .get_asset(&asset.project_id, &asset.asset_id)
        .unwrap()
}
fn shot(f: &Fixture, code: &str) -> Shot {
    let id = &f.project.manifest.project_id;
    let shot = f.service.create_shot(id, code, "测试镜头").unwrap();
    f.service
        .import_shot_image(id, &shot.shot_id, &image(f, &format!("{code}-base")))
        .unwrap()
}
fn object(asset: &Asset, attribute: &str) -> ShotObject {
    ShotObject {
        object_id: Uuid::new_v4().to_string(),
        name: "人物 A".into(),
        role: "character".into(),
        x: 0.1,
        y: 0.1,
        width: 0.3,
        height: 0.7,
        z_index: 1,
        bindings: vec![Binding {
            attribute: attribute.into(),
            asset_id: asset.asset_id.clone(),
            asset_version: 1,
        }],
        mask: None,
    }
}
fn review(f: &Fixture, shot: &Shot, version: u32) {
    for status in ["REVIEW", "APPROVED", "LOCKED"] {
        f.service
            .set_shot_status(&shot.project_id, &shot.shot_id, version, status)
            .unwrap();
    }
}

#[test]
fn s012_pins_character_location_and_mask_with_explicit_review() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let character = approved(&f, "character", "Character", Some("identity"));
    let location = approved(&f, "location", "Location", Some("architecture"));
    let mask = approved(&f, "mask", "Mask", None);
    let s = shot(&f, "S012");
    let mut foreground = object(&character, "identity");
    foreground.mask = Some(Mask {
        asset_id: mask.asset_id.clone(),
        asset_version: 1,
    });
    let mut background = object(&location, "architecture");
    background.role = "background".into();
    background.name = "场景 C".into();
    background.x = 0.;
    background.y = 0.;
    background.width = 1.;
    background.height = 1.;
    background.z_index = 0;
    let saved = f
        .service
        .save_shot_scene(
            id,
            &s.shot_id,
            1,
            "固定构图",
            vec![foreground.clone(), background],
        )
        .unwrap();
    assert_eq!(saved.versions[1].objects.len(), 2);
    assert_eq!(saved.current_version, None);
    assert!(f
        .service
        .set_shot_status(id, &s.shot_id, 2, "APPROVED")
        .is_err());
    review(&f, &saved, 2);
    let adopted = f.service.get_shot(id, &s.shot_id).unwrap();
    assert_eq!(adopted.current_version, Some(2));
    assert_eq!(adopted.versions[1].objects[1], foreground);
    let refs = f
        .service
        .get_asset_shots(id, &character.asset_id, Some(1), 0, 24)
        .unwrap();
    assert_eq!(refs.total, 1);
    assert_eq!(refs.items[0].shot_versions, vec![2]);
    assert!(f
        .service
        .shot_preview(id, &s.shot_id, 2)
        .unwrap()
        .starts_with("data:image/jpeg;base64,"));
    let source = f
        .service
        .get_asset(id, s.base_asset_id.as_deref().unwrap())
        .unwrap();
    assert!(source.versions[0]
        .relative_path
        .starts_with("04_镜头/S012/图片/"));
    assert_eq!(source.versions[0].status, "DRAFT");
}
#[test]
fn approved_scene_reopens_with_regions_bindings_and_mask_without_changing_files() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let character = approved(&f, "reopen-character", "Character", Some("identity"));
    let mask = approved(&f, "reopen-mask", "Mask", None);
    let source = image(&f, "reopen-base");
    let created = f.service.create_shot(id, "S012", "重开闭环").unwrap();
    let original = f
        .service
        .import_shot_image(id, &created.shot_id, &source)
        .unwrap();
    let base = f
        .service
        .get_asset(id, original.base_asset_id.as_deref().unwrap())
        .unwrap();
    let assets = [&character, &mask, &base];
    let asset_states: Vec<_> = assets
        .iter()
        .map(|asset| serde_json::to_value(asset).unwrap())
        .collect();
    let paths = [
        source,
        f.disk.path().join("reopen-character.png"),
        f.disk.path().join("reopen-mask.png"),
        Path::new(&f.project.root).join(&base.versions[0].relative_path),
        Path::new(&f.project.root).join(&character.versions[0].relative_path),
        Path::new(&f.project.root).join(&mask.versions[0].relative_path),
    ];
    let bytes: Vec<_> = paths.iter().map(|path| fs::read(path).unwrap()).collect();
    let mut region = object(&character, "identity");
    region.mask = Some(Mask {
        asset_id: mask.asset_id.clone(),
        asset_version: 1,
    });
    let saved = f
        .service
        .save_shot_scene(
            id,
            &original.shot_id,
            1,
            "中景，保留光照",
            vec![region.clone()],
        )
        .unwrap();
    assert_eq!(saved.versions.len(), 2);
    assert_eq!(saved.current_version, None);
    assert_eq!(
        serde_json::to_value(&saved.versions[0]).unwrap(),
        serde_json::to_value(&original.versions[0]).unwrap()
    );
    for status in ["REVIEW", "APPROVED"] {
        f.service
            .set_shot_status(id, &saved.shot_id, 2, status)
            .unwrap();
    }
    let adopted = f.service.get_shot(id, &saved.shot_id).unwrap();
    assert_eq!(adopted.current_version, Some(2));
    assert_eq!(adopted.versions[1].status, "APPROVED");
    assert_eq!(adopted.versions[1].objects, vec![region]);
    assert_eq!(
        serde_json::to_value(&adopted.versions[0]).unwrap(),
        serde_json::to_value(&original.versions[0]).unwrap()
    );
    let fresh_dir = tempdir().unwrap();
    // Check both the existing SQLite index and recovery from the project's snapshot.
    for local in [f.local.path(), fresh_dir.path()] {
        let reopened = Storage::new(local).unwrap();
        reopened.open(Path::new(&f.project.root), None).unwrap();
        let restored = reopened.get_shot(id, &saved.shot_id).unwrap();
        assert_eq!(
            serde_json::to_value(&restored).unwrap(),
            serde_json::to_value(&adopted).unwrap()
        );
        assert!(reopened
            .shot_mask_preview(id, &saved.shot_id, 2, &mask.asset_id, 1)
            .unwrap()
            .starts_with("data:image/png;base64,"));
        for (asset, expected) in assets.iter().zip(&asset_states) {
            assert_eq!(
                serde_json::to_value(reopened.get_asset(id, &asset.asset_id).unwrap()).unwrap(),
                *expected
            );
        }
    }
    for (path, expected) in paths.iter().zip(bytes) {
        assert_eq!(fs::read(path).unwrap(), expected);
    }
}

#[test]
fn new_canonical_and_new_base_never_rewrite_adopted_shot() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let a = approved(&f, "A", "Character", Some("identity"));
    let s = shot(&f, "S012");
    let o = object(&a, "identity");
    let s = f
        .service
        .save_shot_scene(id, &s.shot_id, 1, "camera", vec![o.clone()])
        .unwrap();
    review(&f, &s, 2);
    f.service
        .import_asset(
            id,
            &image(&f, "A-new"),
            "A",
            "Character",
            "",
            Some(&a.asset_id),
        )
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        f.service
            .set_asset_status(id, &a.asset_id, 2, status)
            .unwrap();
    }
    f.service
        .set_canonical_asset(id, &a.asset_id, 2, "identity")
        .unwrap();
    assert!(f
        .service
        .set_asset_status(id, &a.asset_id, 1, "ARCHIVED")
        .is_err());
    let copied = f
        .service
        .save_shot_scene(id, &s.shot_id, 2, "camera new", vec![o.clone()])
        .unwrap();
    assert_eq!(copied.versions[2].objects[0].bindings[0].asset_version, 1);
    assert_eq!(copied.current_version, Some(2));
    let newbase = f
        .service
        .import_shot_image(id, &s.shot_id, &image(&f, "new-base"))
        .unwrap();
    assert_eq!(newbase.versions.len(), 4);
    assert!(newbase.versions[3].objects.is_empty());
    assert_eq!(newbase.current_version, Some(2));
    assert_eq!(newbase.versions[1].objects[0].bindings[0].asset_version, 1);
    assert!(f
        .service
        .set_shot_status(id, &s.shot_id, 2, "DRAFT")
        .is_err());
    assert!(f.service.adopt_shot_version(id, &s.shot_id, 4).is_err());
}
#[test]
fn invalid_regions_types_versions_and_cross_project_references_have_no_side_effects() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let a = approved(&f, "A", "Character", Some("identity"));
    let loc = approved(&f, "loc", "Location", Some("architecture"));
    let s = shot(&f, "S012");
    for mut o in [
        object(&a, "identity"),
        object(&a, "identity"),
        object(&loc, "identity"),
        object(&a, "identity"),
    ]
    .into_iter()
    .enumerate()
    {
        match o.0 {
            0 => o.1.x = f64::NAN,
            1 => o.1.width = 2.,
            3 => o.1.bindings[0].asset_version = 99,
            _ => (),
        };
        assert!(f
            .service
            .save_shot_scene(id, &s.shot_id, 1, "", vec![o.1])
            .is_err());
    }
    let other = f
        .service
        .create(f.disk.path(), "Other", f.project.manifest.settings.clone())
        .unwrap();
    assert!(f
        .service
        .get_shot(&other.manifest.project_id, &s.shot_id)
        .is_err());
    let foreign = f
        .service
        .import_asset(
            &other.manifest.project_id,
            &image(&f, "foreign"),
            "foreign",
            "Character",
            "",
            None,
        )
        .unwrap();
    assert!(f
        .service
        .save_shot_scene(id, &s.shot_id, 1, "", vec![object(&foreign, "identity")])
        .is_err());
    assert_eq!(
        f.service.get_shot(id, &s.shot_id).unwrap().versions.len(),
        1
    );
    assert!(f
        .service
        .save_shot_scene(id, &s.shot_id, 99, "", vec![])
        .is_err());
    assert!(f
        .service
        .get_asset_shots(id, &a.asset_id, Some(99), 0, 24)
        .is_err());
}
#[test]
fn new_bindings_require_attribute_canonical_and_masks_require_approval_and_matching_size() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let a = approved(&f, "A", "Character", None);
    let s = shot(&f, "S012");
    assert!(f
        .service
        .save_shot_scene(id, &s.shot_id, 1, "", vec![object(&a, "identity")])
        .is_err());
    f.service
        .set_canonical_asset(id, &a.asset_id, 1, "identity")
        .unwrap();
    let mask = f
        .service
        .import_shot_mask(id, &s.shot_id, 1, &image(&f, "mask"))
        .unwrap();
    assert_eq!(mask.versions[0].status, "DRAFT");
    assert!(mask.versions[0]
        .relative_path
        .starts_with("04_镜头/S012/遮罩/"));
    let mut o = object(&a, "identity");
    o.mask = Some(Mask {
        asset_id: mask.asset_id.clone(),
        asset_version: 1,
    });
    assert!(f
        .service
        .save_shot_scene(id, &s.shot_id, 1, "", vec![o.clone()])
        .is_err());
    for status in ["REVIEW", "APPROVED"] {
        f.service
            .set_asset_status(id, &mask.asset_id, 1, status)
            .unwrap();
    }
    assert!(f
        .service
        .save_shot_scene(id, &s.shot_id, 1, "", vec![o])
        .is_ok());
    let big = f.disk.path().join("wrong-size.png");
    fs::write(&big, include_bytes!("../icons/128x128.png")).unwrap();
    let before = f.service.list_assets(id, 0, 100, "", "").unwrap().total;
    assert!(f.service.import_shot_mask(id, &s.shot_id, 1, &big).is_err());
    assert_eq!(
        f.service.list_assets(id, 0, 100, "", "").unwrap().total,
        before
    );
    assert!(f
        .service
        .list_binding_assets(id, "identity", "", 0, 24)
        .unwrap()
        .items
        .iter()
        .any(|x| x.asset_id == a.asset_id));
    assert_eq!(
        f.service
            .list_binding_assets(id, "mask", "", 0, 24)
            .unwrap()
            .total,
        1
    );
}
#[test]
fn migration_restores_unified_relations_and_later_asset_writes_keep_shots() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let a = approved(&f, "A", "Character", Some("identity"));
    let s = shot(&f, "S012");
    let s = f
        .service
        .save_shot_scene(id, &s.shot_id, 1, "note", vec![object(&a, "identity")])
        .unwrap();
    review(&f, &s, 2);
    let moved = f.disk.path().join("Moved");
    fs::rename(&f.project.root, &moved).unwrap();
    let fresh_dir = tempdir().unwrap();
    let fresh = Storage::new(fresh_dir.path()).unwrap();
    fresh.open(&moved, None).unwrap();
    let restored = fresh.get_shot(id, &s.shot_id).unwrap();
    assert_eq!(restored.current_version, Some(2));
    assert_eq!(
        restored.versions[1].objects[0].bindings[0].asset_id,
        a.asset_id
    );
    fresh
        .import_asset(id, &image(&f, "extra"), "extra", "Reference", "", None)
        .unwrap();
    let second_dir = tempdir().unwrap();
    let second = Storage::new(second_dir.path()).unwrap();
    second.open(&moved, None).unwrap();
    assert_eq!(
        second.get_shot(id, &s.shot_id).unwrap().versions[1].objects[0],
        s.versions[1].objects[0]
    );
    assert_eq!(
        second
            .get_asset_shots(id, &a.asset_id, None, 0, 24)
            .unwrap()
            .total,
        1
    );
}
#[test]
fn phase2_snapshot_and_database_migrate_without_losing_assets() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let a = approved(&f, "A", "Character", Some("identity"));
    let snapshot_dir = Path::new(&f.project.root).join(".lumalab/metadata/assets");
    let mut paths = fs::read_dir(snapshot_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect::<Vec<_>>();
    paths.sort();
    let path = paths.last().unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    value["payload"]["schema_version"] = 1.into();
    value["payload"].as_object_mut().unwrap().remove("shots");
    // Reproduce Phase 2 struct field order rather than serde_json Value's map ordering.
    #[derive(Serialize, Deserialize)]
    struct OldAudit {
        id: i64,
        operation: String,
        asset_id: Option<String>,
        version: Option<u32>,
        created_at: String,
    }
    #[derive(Serialize)]
    struct OldSnapshot<'a> {
        schema_version: u32,
        project_id: &'a str,
        revision: u64,
        settings: &'a Settings,
        assets: Vec<Asset>,
        audit: Vec<OldAudit>,
    }
    let old = OldSnapshot {
        schema_version: 1,
        project_id: id,
        revision: value["payload"]["revision"].as_u64().unwrap(),
        settings: &f.project.manifest.settings,
        assets: vec![f.service.get_asset(id, &a.asset_id).unwrap()],
        audit: serde_json::from_value(value["payload"]["audit"].clone()).unwrap(),
    };
    let bytes = serde_json::to_vec(&old).unwrap();
    use sha2::Digest;
    value["checksum"] = format!("{:x}", sha2::Sha256::digest(&bytes)).into();
    value["payload"] = serde_json::from_slice(&bytes).unwrap();
    fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
    let db_path = f
        .local
        .path()
        .join("project-workspaces")
        .join(format!("{id}.sqlite3"));
    let db = Connection::open(db_path).unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF; DROP TRIGGER referenced_asset_status; DROP TABLE masks; DROP TABLE shot_asset_bindings; DROP TABLE shot_objects; DROP TABLE shot_versions; DROP TABLE shots; DELETE FROM schema_migrations WHERE version=2;").unwrap();
    drop(db);
    assert_eq!(
        f.service
            .get_asset(id, &a.asset_id)
            .unwrap()
            .canonical_bindings[0]
            .version,
        1
    );
    let fresh_dir = tempdir().unwrap();
    let fresh = Storage::new(fresh_dir.path()).unwrap();
    fresh.open(Path::new(&f.project.root), None).unwrap();
    assert_eq!(
        fresh.get_asset(id, &a.asset_id).unwrap().asset_id,
        a.asset_id
    );
    assert_eq!(fresh.list_shots(id, 0, 24, "").unwrap().total, 0);
}
#[test]
fn tampered_base_and_references_block_approval_without_state_changes() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let a = approved(&f, "A", "Character", Some("identity"));
    let s = shot(&f, "S012");
    f.service
        .save_shot_scene(id, &s.shot_id, 1, "", vec![object(&a, "identity")])
        .unwrap();
    let path = Path::new(&f.project.root).join(&a.versions[0].relative_path);
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, b"bad").unwrap();
    assert!(f
        .service
        .set_shot_status(id, &s.shot_id, 2, "REVIEW")
        .is_err());
    fs::write(path, bytes).unwrap();
    f.service
        .set_shot_status(id, &s.shot_id, 2, "REVIEW")
        .unwrap();
    let base = f
        .service
        .get_asset(id, s.base_asset_id.as_deref().unwrap())
        .unwrap();
    let path = Path::new(&f.project.root).join(&base.versions[0].relative_path);
    fs::write(path, b"bad").unwrap();
    assert!(f
        .service
        .set_shot_status(id, &s.shot_id, 2, "APPROVED")
        .is_err());
    assert_eq!(
        f.service.get_shot(id, &s.shot_id).unwrap().current_version,
        None
    );
}
#[test]
fn shot_paths_reject_symlinks_existing_material_and_nested_projects() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    for code in ["../escape", "S01", "S012/..", "s012", "S012345"] {
        assert!(f.service.create_shot(id, code, "shot").is_err());
    }
    let parent = Path::new(&f.project.root).join("04_镜头");
    fs::create_dir(parent.join("S012")).unwrap();
    fs::write(parent.join("S012/keep"), b"keep").unwrap();
    assert!(f.service.create_shot(id, "S012", "shot").is_err());
    assert_eq!(fs::read(parent.join("S012/keep")).unwrap(), b"keep");
    let s = shot(&f, "S013");
    let images = parent.join("S013/图片");
    fs::rename(&images, parent.join("S013/SavedImages")).unwrap();
    let external = tempdir().unwrap();
    std::os::unix::fs::symlink(external.path(), &images).unwrap();
    assert!(f
        .service
        .import_shot_image(id, &s.shot_id, &image(&f, "next"))
        .is_err());
    assert_eq!(fs::read_dir(external.path()).unwrap().count(), 0);
}
#[test]
fn png_mask_preview_requires_review_and_preserves_source_and_shot_state() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let s = shot(&f, "S012");
    let source = image(&f, "preview-mask");
    let original = fs::read(&source).unwrap();
    let mask = f.service.import_shot_mask(id, &s.shot_id, 1, &source).unwrap();
    assert!(f.service.shot_mask_preview(id, &s.shot_id, 1, &mask.asset_id, 1).is_err());
    for status in ["REVIEW", "APPROVED"] {
        f.service.set_asset_status(id, &mask.asset_id, 1, status).unwrap();
    }
    let snapshots = Path::new(&f.project.root).join(".lumalab/metadata/assets");
    let before = fs::read_dir(&snapshots).unwrap().count();
    let preview = f.service.shot_mask_preview(id, &s.shot_id, 1, &mask.asset_id, 1).unwrap();
    let bytes = STANDARD.decode(preview.strip_prefix("data:image/png;base64,").unwrap()).unwrap();
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(fs::read(&source).unwrap(), original);
    assert_eq!(fs::read_dir(&snapshots).unwrap().count(), before);
    let unchanged = f.service.get_shot(id, &s.shot_id).unwrap();
    assert_eq!(unchanged.versions.len(), 1);
    assert!(unchanged.versions[0].objects.is_empty());
    assert!(f.service.shot_mask_preview(id, &s.shot_id, 99, &mask.asset_id, 1).is_err());
    assert!(f.service.shot_mask_preview(id, &s.shot_id, 1, &mask.asset_id, 99).is_err());
    assert!(f.service.shot_mask_preview(id, &s.shot_id, 1, s.base_asset_id.as_deref().unwrap(), 1).is_err());
    let other = f.service.create(f.disk.path(), "Other", f.project.manifest.settings.clone()).unwrap();
    assert!(f.service.shot_mask_preview(&other.manifest.project_id, &s.shot_id, 1, &mask.asset_id, 1).is_err());
    let indexed = f.service.get_asset(id, &mask.asset_id).unwrap();
    fs::write(Path::new(&f.project.root).join(&indexed.versions[0].relative_path), b"damaged").unwrap();
    assert!(f.service.shot_mask_preview(id, &s.shot_id, 1, &mask.asset_id, 1).is_err());
}

#[test]
fn shot_listing_references_and_offline_cache_are_bounded() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let s = shot(&f, "S012");
    f.service.create_shot(id, "S013", "another").unwrap();
    assert_eq!(f.service.list_shots(id, 0, 1, "").unwrap().items.len(), 1);
    assert_eq!(
        f.service.list_shots(id, 1, 1, "").unwrap().items[0].code,
        "S013"
    );
    assert_eq!(f.service.list_shots(id, 0, 24, "s012").unwrap().total, 1);
    assert!(f.service.list_shots(id, 0, 101, "").is_err());
    assert_eq!(
        f.service
            .get_asset_shots(id, s.base_asset_id.as_deref().unwrap(), Some(1), 0, 24)
            .unwrap()
            .total,
        1
    );
    fs::rename(&f.project.root, f.disk.path().join("offline")).unwrap();
    assert_eq!(
        f.service.get_shot(id, &s.shot_id).unwrap().versions.len(),
        1
    );
    assert!(f.service.shot_preview(id, &s.shot_id, 1).is_err());
    assert!(f
        .service
        .save_shot_scene(id, &s.shot_id, 1, "", vec![])
        .is_err());
}

#[test]
fn reference_bundle_pins_adopted_inputs_and_relocates_without_business_writes() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let character = approved(&f, "bundle-character", "Character", Some("identity"));
    f.service
        .import_asset(
            id,
            &image(&f, "bundle-hair"),
            "角色",
            "Character",
            "",
            Some(&character.asset_id),
        )
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        f.service
            .set_asset_status(id, &character.asset_id, 2, status)
            .unwrap();
    }
    f.service
        .set_canonical_asset(id, &character.asset_id, 2, "hair")
        .unwrap();
    let mask = approved(&f, "bundle-mask", "Mask", None);
    let s = shot(&f, "S012");
    let mut foreground = object(&character, "identity");
    foreground.bindings.push(Binding {
        attribute: "hair".into(),
        asset_id: character.asset_id.clone(),
        asset_version: 2,
    });
    foreground.mask = Some(Mask {
        asset_id: mask.asset_id.clone(),
        asset_version: 1,
    });
    let mut other = foreground.clone();
    other.object_id = Uuid::new_v4().to_string();
    other.name = "另一位人物".into();
    let saved = f
        .service
        .save_shot_scene(id, &s.shot_id, 1, "保留构图与光照", vec![foreground, other])
        .unwrap();
    review(&f, &saved, 2);
    f.service
        .set_canonical_asset(id, &character.asset_id, 2, "identity")
        .unwrap();
    // Neither a newer global canonical nor a newer unapproved base may replace adopted inputs.
    f.service
        .import_shot_image(id, &s.shot_id, &image(&f, "bundle-new-base"))
        .unwrap();
    approved(&f, "unrelated", "Location", Some("architecture"));
    let before = serde_json::to_value(f.service.get_shot(id, &s.shot_id).unwrap()).unwrap();
    let (_, db) = f.service.asset_connection(id).unwrap();
    let revision: u64 = db
        .query_row("SELECT revision FROM project_meta", [], |r| r.get(0))
        .unwrap();
    let audit_count: u64 = db
        .query_row("SELECT COUNT(*) FROM audit_logs", [], |r| r.get(0))
        .unwrap();
    let snapshots = Path::new(&f.project.root).join(".lumalab/metadata/assets");
    let snapshot_count = fs::read_dir(&snapshots).unwrap().count();
    let source = f.disk.path().join("S012-base.png");
    let source_bytes = fs::read(&source).unwrap();
    let bundle = f.service.get_shot_reference_bundle(id, &s.shot_id).unwrap();
    assert_eq!(bundle.schema_version, 1);
    assert_eq!(bundle.project_id, *id);
    assert_eq!(bundle.project_name, "Film");
    assert_eq!(bundle.project_revision, revision);
    assert_eq!(bundle.shot_id, s.shot_id);
    assert_eq!(bundle.code, "S012");
    assert_eq!(bundle.reference_policy, "pinned_adopted_shot_version");
    assert_eq!(bundle.source.version, 2);
    assert_eq!(bundle.source.status, "LOCKED");
    assert_eq!(bundle.source.camera_note, "保留构图与光照");
    assert_eq!(bundle.source.objects, saved.versions[1].objects);
    assert_eq!(bundle.source.base_asset_version, 1);
    assert_eq!(bundle.files.len(), 4); // Base + two versions of one character + shared mask.
    let keys: Vec<_> = bundle
        .files
        .iter()
        .map(|file| (&file.asset_id, file.asset_version))
        .collect();
    assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
    let file_bytes: Vec<_> = bundle
        .files
        .iter()
        .map(|file| {
            let resolved = f
                .service
                .resolve_asset(id, &file.asset_id, file.asset_version)
                .unwrap();
            assert_eq!(file.path, resolved.path);
            assert_eq!(file.checksum, resolved.checksum);
            assert_eq!(file.status, resolved.status);
            assert!(Path::new(&file.path).starts_with(&f.project.root));
            let bytes = fs::read(&file.path).unwrap();
            assert_eq!(file.byte_size, bytes.len() as u64);
            assert_eq!((file.width, file.height), (32, 32));
            bytes
        })
        .collect();
    let base = bundle
        .files
        .iter()
        .find(|file| file.asset_type == "ShotImage")
        .unwrap();
    assert_eq!(base.status, "DRAFT"); // Approval belongs to the shot, not an automatic asset promotion.
    let json = serde_json::to_string(&bundle).unwrap();
    assert!(json.len() < 16 * 1024);
    for excluded in [
        "data:image",
        "base64",
        "thumbnail",
        "canonical_bindings",
        "versions",
        "unrelated",
    ] {
        assert!(!json.contains(excluded));
    }
    assert_eq!(
        serde_json::to_value(f.service.get_shot(id, &s.shot_id).unwrap()).unwrap(),
        before
    );
    assert_eq!(fs::read_dir(&snapshots).unwrap().count(), snapshot_count);
    assert_eq!(
        db.query_row("SELECT revision FROM project_meta", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        revision
    );
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM audit_logs", [], |r| r
            .get::<_, u64>(0))
            .unwrap(),
        audit_count
    );
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    for (file, expected) in bundle.files.iter().zip(file_bytes) {
        assert_eq!(fs::read(&file.path).unwrap(), expected);
    }
    let moved = f.disk.path().join("Moved-bundle-project");
    fs::rename(&f.project.root, &moved).unwrap();
    let moved = fs::canonicalize(moved).unwrap();
    let fresh_dir = tempdir().unwrap();
    let fresh = Storage::new(fresh_dir.path()).unwrap();
    fresh.open(&moved, Some(id)).unwrap();
    let restored = fresh.get_shot_reference_bundle(id, &s.shot_id).unwrap();
    assert_eq!(
        serde_json::to_value(&restored.source).unwrap(),
        serde_json::to_value(&bundle.source).unwrap()
    );
    assert_eq!(restored.project_revision, bundle.project_revision);
    assert_eq!(restored.files.len(), bundle.files.len());
    for (file, original) in restored.files.iter().zip(&bundle.files) {
        assert_eq!(file.asset_id, original.asset_id);
        assert_eq!(file.asset_version, original.asset_version);
        assert_eq!(file.relative_path, original.relative_path);
        assert_eq!(file.checksum, original.checksum);
        assert_ne!(file.path, original.path);
        assert!(Path::new(&file.path).starts_with(&moved));
    }
}

#[test]
fn reference_bundle_requires_explicit_adoption_online_storage_and_project_identity() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let s = f.service.create_shot(id, "S012", "尚无底图").unwrap();
    assert!(f
        .service
        .get_shot_reference_bundle(id, &s.shot_id)
        .unwrap_err()
        .contains("已批准采用"));
    f.service
        .import_shot_image(id, &s.shot_id, &image(&f, "bundle-base"))
        .unwrap();
    for status in ["DRAFT", "REVIEW"] {
        if status == "REVIEW" {
            f.service
                .set_shot_status(id, &s.shot_id, 1, status)
                .unwrap();
        }
        assert!(f
            .service
            .get_shot_reference_bundle(id, &s.shot_id)
            .unwrap_err()
            .contains("已批准采用"));
    }
    f.service
        .set_shot_status(id, &s.shot_id, 1, "APPROVED")
        .unwrap();
    assert_eq!(
        f.service
            .get_shot_reference_bundle(id, &s.shot_id)
            .unwrap()
            .source
            .status,
        "APPROVED"
    );
    let other = f
        .service
        .create(f.disk.path(), "Other", f.project.manifest.settings.clone())
        .unwrap();
    assert!(f
        .service
        .get_shot_reference_bundle(&other.manifest.project_id, &s.shot_id)
        .is_err());
    assert!(f
        .service
        .get_shot_reference_bundle(id, &Uuid::new_v4().to_string())
        .is_err());
    assert!(f.service.get_shot_reference_bundle(id, "S012").is_err());
    assert!(f
        .service
        .get_shot_reference_bundle("invalid-project", &s.shot_id)
        .is_err());
    fs::rename(&f.project.root, f.disk.path().join("bundle-offline")).unwrap();
    assert!(f
        .service
        .get_shot_reference_bundle(id, &s.shot_id)
        .unwrap_err()
        .contains("离线"));
    assert_eq!(
        f.service.get_shot(id, &s.shot_id).unwrap().current_version,
        Some(1)
    );
}

#[test]
fn reference_bundle_rejects_damaged_missing_and_symlinked_inputs() {
    let f = fixture();
    let id = &f.project.manifest.project_id;
    let character = approved(&f, "bundle-character", "Character", Some("identity"));
    let mask = approved(&f, "bundle-mask", "Mask", None);
    let s = shot(&f, "S012");
    let mut target = object(&character, "identity");
    target.mask = Some(Mask {
        asset_id: mask.asset_id.clone(),
        asset_version: 1,
    });
    let saved = f
        .service
        .save_shot_scene(id, &s.shot_id, 1, "", vec![target])
        .unwrap();
    review(&f, &saved, 2);
    let bundle = f.service.get_shot_reference_bundle(id, &s.shot_id).unwrap();
    let before = serde_json::to_value(f.service.get_shot(id, &s.shot_id).unwrap()).unwrap();
    let mut paths: Vec<_> = bundle
        .files
        .iter()
        .map(|file| Path::new(&file.path).to_path_buf())
        .collect();
    let thumbnail = &character.versions[0].thumbnail_path;
    paths.push(Path::new(&f.project.root).join(thumbnail));
    for path in paths {
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, b"damaged input").unwrap();
        assert!(f.service.get_shot_reference_bundle(id, &s.shot_id).is_err());
        fs::write(&path, bytes).unwrap();
    }
    let path = Path::new(&f.project.root).join(&mask.versions[0].relative_path);
    let held = path.with_extension("held");
    fs::rename(&path, &held).unwrap();
    assert!(f.service.get_shot_reference_bundle(id, &s.shot_id).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.disk.path().join("bundle-mask.png"), &path).unwrap();
        assert!(f.service.get_shot_reference_bundle(id, &s.shot_id).is_err());
        fs::rename(&path, path.with_extension("rejected-link")).unwrap();
    }
    fs::rename(&held, &path).unwrap();
    f.service.get_shot_reference_bundle(id, &s.shot_id).unwrap();
    assert_eq!(
        serde_json::to_value(f.service.get_shot(id, &s.shot_id).unwrap()).unwrap(),
        before
    );
}

use super::*;
use tempfile::{tempdir, TempDir};

struct Fixture {
    _local: TempDir,
    disk: TempDir,
    service: Storage,
    project: Project,
    source: PathBuf,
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
    let source = disk.path().join("reference.png");
    fs::write(&source, include_bytes!("../icons/32x32.png")).unwrap();
    Fixture {
        _local: local,
        disk,
        service,
        project,
        source,
    }
}
fn imported(f: &Fixture) -> Asset {
    f.service
        .import_asset(
            &f.project.manifest.project_id,
            &f.source,
            "人物A",
            "Character",
            "人物设定",
            None,
        )
        .unwrap()
}
fn approve(f: &Fixture, asset: &Asset) {
    for status in ["REVIEW", "APPROVED"] {
        f.service
            .set_asset_status(&asset.project_id, &asset.asset_id, 1, status)
            .unwrap();
    }
}
fn latest_snapshot(root: &str) -> PathBuf {
    let mut paths = fs::read_dir(Path::new(root).join(SNAPSHOTS))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|value| value == "json"))
        .collect::<Vec<_>>();
    paths.sort();
    paths.pop().unwrap()
}
fn fresh(f: &Fixture, registry: &TempDir) -> Storage {
    let service = Storage::new(registry.path()).unwrap();
    service.open(Path::new(&f.project.root), None).unwrap();
    service
}

#[test]
fn imports_real_png_with_verified_thumbnail_without_touching_source() {
    let f = fixture();
    let before = fs::read(&f.source).unwrap();
    let asset = imported(&f);
    assert_eq!(asset.versions.len(), 1);
    assert_eq!(asset.versions[0].status, "DRAFT");
    assert!(asset.canonical_bindings.is_empty());
    let resolved = f
        .service
        .resolve_asset(&asset.project_id, &asset.asset_id, 1)
        .unwrap();
    assert!(resolved.path.starts_with(&f.project.root));
    assert_eq!(fs::read(resolved.path).unwrap(), before);
    assert_eq!(fs::read(&f.source).unwrap(), before);
    assert_eq!(
        (asset.versions[0].width, asset.versions[0].height),
        (32, 32)
    );
    assert!(f
        .service
        .asset_preview(&asset.project_id, &asset.asset_id, 1)
        .unwrap()
        .starts_with("data:image/jpeg;base64,/9j/"));
    assert!(f
        .service
        .import_asset(&asset.project_id, &f.source, "重复", "Character", "", None)
        .is_err());
    assert_eq!(
        f.service
            .list_assets(&asset.project_id, 0, 24, "", "")
            .unwrap()
            .total,
        1
    );
    assert_eq!(
        f.service
            .list_assets(&asset.project_id, 0, 24, "人物", "Character")
            .unwrap()
            .items
            .len(),
        1
    );
    assert_eq!(
        f.service
            .list_assets(&asset.project_id, 0, 24, "人物", "Location")
            .unwrap()
            .items
            .len(),
        0
    );
    assert!(f
        .service
        .list_assets(&asset.project_id, 0, 101, "", "")
        .is_err());
}
#[test]
fn explicit_review_lock_and_new_version_keep_canonical_pinned() {
    let f = fixture();
    let asset = imported(&f);
    assert!(f
        .service
        .set_canonical_asset(&asset.project_id, &asset.asset_id, 1, "identity")
        .is_err());
    assert!(f
        .service
        .set_asset_status(&asset.project_id, &asset.asset_id, 1, "LOCKED")
        .is_err());
    approve(&f, &asset);
    f.service
        .set_canonical_asset(&asset.project_id, &asset.asset_id, 1, "face")
        .unwrap();
    assert!(f
        .service
        .set_asset_status(&asset.project_id, &asset.asset_id, 1, "ARCHIVED")
        .is_err());
    f.service
        .set_asset_status(&asset.project_id, &asset.asset_id, 1, "LOCKED")
        .unwrap();
    assert!(f
        .service
        .set_asset_status(&asset.project_id, &asset.asset_id, 1, "DRAFT")
        .is_err());
    let v1 = f
        .service
        .resolve_asset(&asset.project_id, &asset.asset_id, 1)
        .unwrap();
    fs::write(&f.source, include_bytes!("../icons/128x128.png")).unwrap();
    let updated = f
        .service
        .import_asset(
            &asset.project_id,
            &f.source,
            "ignored",
            "Character",
            "",
            Some(&asset.asset_id),
        )
        .unwrap();
    assert_eq!(updated.versions[1].status, "DRAFT");
    assert_eq!(updated.versions[0].status, "LOCKED");
    assert_eq!(updated.canonical_bindings[0].version, 1);
    assert_eq!(hash(Path::new(&v1.path), MAX_FILE).unwrap().0, v1.checksum);
    assert_ne!(
        updated.versions[0].relative_path,
        updated.versions[1].relative_path
    );
}
#[test]
fn project_ids_versions_and_invalid_images_are_rejected() {
    let f = fixture();
    let asset = imported(&f);
    let other = f
        .service
        .create(f.disk.path(), "Other", f.project.manifest.settings.clone())
        .unwrap();
    assert!(f
        .service
        .get_asset(&other.manifest.project_id, &asset.asset_id)
        .is_err());
    assert!(f
        .service
        .set_asset_status(&other.manifest.project_id, &asset.asset_id, 1, "REVIEW")
        .is_err());
    assert!(f
        .service
        .import_asset(
            &other.manifest.project_id,
            &f.source,
            "wrong",
            "Character",
            "",
            Some(&asset.asset_id)
        )
        .is_err());
    assert!(f
        .service
        .resolve_asset(&asset.project_id, &asset.asset_id, 2)
        .is_err());
    let bad = f.disk.path().join("broken.png");
    fs::write(&bad, b"not an image").unwrap();
    assert!(f
        .service
        .import_asset(&asset.project_id, &bad, "bad", "Character", "", None)
        .is_err());
    let link = f.disk.path().join("linked.png");
    std::os::unix::fs::symlink(&f.source, &link).unwrap();
    assert!(f
        .service
        .import_asset(&asset.project_id, &link, "bad", "Character", "", None)
        .is_err());
    assert_eq!(
        f.service
            .list_assets(&asset.project_id, 0, 24, "", "")
            .unwrap()
            .total,
        1
    );
}
#[test]
fn project_migration_and_fresh_registry_restore_versions_and_canonical() {
    let f = fixture();
    let asset = imported(&f);
    approve(&f, &asset);
    f.service
        .set_canonical_asset(&asset.project_id, &asset.asset_id, 1, "identity")
        .unwrap();
    let moved = f.disk.path().join("Moved");
    fs::rename(&f.project.root, &moved).unwrap();
    let offline = f
        .service
        .list_assets(&asset.project_id, 0, 24, "", "")
        .unwrap();
    assert_eq!(offline.total, 1);
    assert!(f
        .service
        .set_asset_status(&asset.project_id, &asset.asset_id, 1, "LOCKED")
        .is_err());
    let registry = tempdir().unwrap();
    let service = Storage::new(registry.path()).unwrap();
    service.open(&moved, Some(&asset.project_id)).unwrap();
    let restored = service
        .get_asset(&asset.project_id, &asset.asset_id)
        .unwrap();
    assert_eq!(restored.canonical_bindings[0].version, 1);
    assert_eq!(restored.versions[0].status, "APPROVED");
    assert!(service
        .resolve_asset(&asset.project_id, &asset.asset_id, 1)
        .unwrap()
        .path
        .starts_with(fs::canonicalize(&moved).unwrap().to_str().unwrap()));
    let snapshot = fs::read_to_string(latest_snapshot(moved.to_str().unwrap())).unwrap();
    assert!(!snapshot.contains(&f.project.root));
    assert!(!snapshot.contains(registry.path().to_str().unwrap()));
}
#[test]
fn rejects_metadata_and_asset_directory_symlink_writes() {
    for target in [".lumalab/metadata", "02_资产库/人物"] {
        let f = fixture();
        let outside = tempdir().unwrap();
        let root = Path::new(&f.project.root);
        let existing = root.join(target);
        fs::rename(&existing, root.join("held")).unwrap();
        std::os::unix::fs::symlink(outside.path(), &existing).unwrap();
        assert!(f
            .service
            .import_asset(
                &f.project.manifest.project_id,
                &f.source,
                "bad",
                "Character",
                "",
                None
            )
            .is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }
}
#[test]
fn source_and_thumbnail_tampering_do_not_erase_index() {
    let f = fixture();
    let asset = imported(&f);
    let v = &asset.versions[0];
    let thumb = Path::new(&f.project.root).join(&v.thumbnail_path);
    fs::write(&thumb, b"tampered").unwrap();
    assert!(f
        .service
        .asset_preview(&asset.project_id, &asset.asset_id, 1)
        .is_err());
    let source = Path::new(&f.project.root).join(&v.relative_path);
    fs::write(&source, b"tampered").unwrap();
    assert!(f
        .service
        .resolve_asset(&asset.project_id, &asset.asset_id, 1)
        .is_err());
    assert_eq!(
        f.service
            .list_assets(&asset.project_id, 0, 24, "", "")
            .unwrap()
            .total,
        1
    );
}
#[test]
fn rejects_corrupt_or_foreign_snapshot_when_local_database_is_missing() {
    for foreign in [false, true] {
        let f = fixture();
        let asset = imported(&f);
        let path = latest_snapshot(&f.project.root);
        let mut envelope: Envelope = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        if foreign {
            envelope.payload.project_id = Uuid::new_v4().to_string();
            envelope.checksum = digest(&serde_json::to_vec(&envelope.payload).unwrap());
        } else {
            envelope.checksum = "0".repeat(64);
        }
        fs::write(path, serde_json::to_vec(&envelope).unwrap()).unwrap();
        let registry = tempdir().unwrap();
        let service = fresh(&f, &registry);
        assert!(service
            .get_asset(&asset.project_id, &asset.asset_id)
            .is_err());
        assert_eq!(service.list().unwrap().len(), 1);
    }
}
#[test]
fn restore_rejects_snapshot_or_material_symlinks() {
    for material in [false, true] {
        let f = fixture();
        let asset = imported(&f);
        let external = tempdir().unwrap();
        if material {
            let parent = Path::new(&f.project.root).join(
                Path::new(&asset.versions[0].relative_path)
                    .parent()
                    .unwrap(),
            );
            let held = external.path().join("assets");
            fs::rename(&parent, &held).unwrap();
            std::os::unix::fs::symlink(&held, &parent).unwrap();
        } else {
            let snapshot = latest_snapshot(&f.project.root);
            let held = external.path().join("snapshot.json");
            fs::rename(&snapshot, &held).unwrap();
            std::os::unix::fs::symlink(&held, &snapshot).unwrap();
        }
        let registry = tempdir().unwrap();
        let service = fresh(&f, &registry);
        assert!(service
            .get_asset(&asset.project_id, &asset.asset_id)
            .is_err());
    }
}
#[test]
fn snapshot_failure_rolls_back_state_and_retains_material() {
    let f = fixture();
    let asset = imported(&f);
    let root = Path::new(&f.project.root);
    let snapshot_dir = root.join(SNAPSHOTS);
    let held = root.join("held-snapshots");
    let failure = f.service.mutate_asset(&asset.project_id, |db, _| {
        db.execute(
            "UPDATE asset_versions SET status='REVIEW' WHERE asset_id=?1",
            [&asset.asset_id],
        )
        .map_err(error)?;
        fs::rename(&snapshot_dir, &held).map_err(error)?;
        fs::write(&snapshot_dir, b"not a directory").map_err(error)?;
        Ok(())
    });
    assert!(failure.is_err());
    fs::remove_file(&snapshot_dir).unwrap();
    fs::rename(held, &snapshot_dir).unwrap();
    assert_eq!(
        f.service
            .get_asset(&asset.project_id, &asset.asset_id)
            .unwrap()
            .versions[0]
            .status,
        "DRAFT"
    );
    assert!(f
        .service
        .resolve_asset(&asset.project_id, &asset.asset_id, 1)
        .is_ok());
}
#[test]
fn jpeg_import_and_invalid_restore_paths_are_checked() {
    let f = fixture();
    let jpeg = f.disk.path().join("scene.jpg");
    let converted = Command::new("/usr/bin/sips")
        .args(["-s", "format", "jpeg"])
        .arg(&f.source)
        .arg("--out")
        .arg(&jpeg)
        .output()
        .unwrap();
    assert!(converted.status.success());
    let asset = f
        .service
        .import_asset(
            &f.project.manifest.project_id,
            &jpeg,
            "场景",
            "Location",
            "",
            None,
        )
        .unwrap();
    assert_eq!(asset.asset_type, "Location");
    assert!(f
        .service
        .resolve_asset(&asset.project_id, &asset.asset_id, 1)
        .unwrap()
        .path
        .ends_with(".jpg"));
    let snapshot = latest_snapshot(&f.project.root);
    let mut envelope: Envelope = serde_json::from_slice(&fs::read(&snapshot).unwrap()).unwrap();
    envelope.payload.assets[0].versions[0].relative_path = "../escaped.png".into();
    envelope.checksum = digest(&serde_json::to_vec(&envelope.payload).unwrap());
    fs::write(&snapshot, serde_json::to_vec(&envelope).unwrap()).unwrap();
    let registry = tempdir().unwrap();
    assert!(fresh(&f, &registry)
        .get_asset(&asset.project_id, &asset.asset_id)
        .is_err());
}
#[test]
fn project_working_database_symlinks_are_rejected() {
    let f = fixture();
    let asset = imported(&f);
    let database = f
        .service
        .local_directory()
        .join("project-workspaces")
        .join(format!("{}.sqlite3", asset.project_id));
    let external = tempdir().unwrap();
    let held = external.path().join("database");
    fs::rename(&database, &held).unwrap();
    std::os::unix::fs::symlink(&held, &database).unwrap();
    assert!(f
        .service
        .get_asset(&asset.project_id, &asset.asset_id)
        .is_err());
}
#[test]
fn atomic_publish_never_overwrites_existing_files() {
    let directory = tempdir().unwrap();
    let source = directory.path().join("stage");
    let target = directory.path().join("existing");
    write_new(&source, b"new").unwrap();
    write_new(&target, b"original").unwrap();
    assert!(publish(&source, &target).is_err());
    assert_eq!(fs::read(target).unwrap(), b"original");
    assert_eq!(fs::read(source).unwrap(), b"new");
}
#[test]
fn sql_pages_and_single_asset_reads_do_not_load_unrelated_versions() {
    let f = fixture();
    let first = f
        .service
        .import_asset(
            &f.project.manifest.project_id,
            &f.source,
            "人物 ÄLPHA 100%_\\",
            "Character",
            "",
            None,
        )
        .unwrap();
    fs::write(&f.source, include_bytes!("../icons/128x128.png")).unwrap();
    let second = f
        .service
        .import_asset(
            &first.project_id,
            &f.source,
            "人物 Second",
            "Location",
            "",
            None,
        )
        .unwrap();
    let (_, db) = f.service.asset_connection(&first.project_id).unwrap();
    // An unreadable off-page child proves the loader does not hydrate the full catalogue.
    db.execute_batch("PRAGMA ignore_check_constraints=ON;")
        .unwrap();
    db.execute(
        "UPDATE asset_versions SET width='invalid-number' WHERE asset_id=?1",
        [&second.asset_id],
    )
    .unwrap();
    assert!(f
        .service
        .get_asset(&first.project_id, &second.asset_id)
        .is_err());
    assert_eq!(
        f.service
            .get_asset(&first.project_id, &first.asset_id)
            .unwrap()
            .asset_id,
        first.asset_id
    );
    assert!(f
        .service
        .asset_preview(&first.project_id, &first.asset_id, 1)
        .is_ok());
    let page = f
        .service
        .list_assets(&first.project_id, 1, 1, "", "")
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].asset_id, first.asset_id);
    for search in ["人物 ÄLPHA", "älpha", "%", "_", "\\"] {
        let found = f
            .service
            .list_assets(&first.project_id, 0, 1, search, "")
            .unwrap();
        assert_eq!(
            found.total, 1,
            "search {search:?} must be a literal Unicode substring"
        );
        assert_eq!(found.items[0].asset_id, first.asset_id);
    }
    let missing = f
        .service
        .list_assets(&first.project_id, 2, 1, "", "")
        .unwrap();
    assert_eq!(missing.total, 2);
    assert!(missing.items.is_empty());
}

#[test]
fn tampered_versions_cannot_be_reviewed_approved_locked_canonical_or_archived() {
    for thumbnail in [false, true] {
        for operation in [
            "REVIEW",
            "APPROVED",
            "LOCKED",
            "CANONICAL",
            "ARCHIVED",
            "DRAFT",
        ] {
            let f = fixture();
            let asset = imported(&f);
            if operation == "APPROVED" || operation == "DRAFT" {
                f.service
                    .set_asset_status(&asset.project_id, &asset.asset_id, 1, "REVIEW")
                    .unwrap();
            } else if operation == "LOCKED" || operation == "CANONICAL" {
                approve(&f, &asset);
            }
            let (_, db) = f.service.asset_connection(&asset.project_id).unwrap();
            let before = asset_by_id(&db, &asset.project_id, &asset.asset_id).unwrap();
            let revision: u64 = db
                .query_row("SELECT revision FROM project_meta", [], |row| row.get(0))
                .unwrap();
            let audits = audit_rows(&db, &asset.project_id).unwrap().len();
            let snapshot = latest_snapshot(&f.project.root);
            let version = &before.versions[0];
            let target = if thumbnail {
                &version.thumbnail_path
            } else {
                &version.relative_path
            };
            fs::write(
                Path::new(&f.project.root).join(target),
                b"externally tampered",
            )
            .unwrap();
            let changed = if operation == "CANONICAL" {
                f.service
                    .set_canonical_asset(&asset.project_id, &asset.asset_id, 1, "identity")
            } else {
                f.service
                    .set_asset_status(&asset.project_id, &asset.asset_id, 1, operation)
            };
            assert!(changed.is_err(), "tampering must block {operation}");
            let after = asset_by_id(&db, &asset.project_id, &asset.asset_id).unwrap();
            assert_eq!(after.versions[0].status, before.versions[0].status);
            assert!(after.canonical_bindings.is_empty());
            assert_eq!(audit_rows(&db, &asset.project_id).unwrap().len(), audits);
            assert_eq!(
                db.query_row("SELECT revision FROM project_meta", [], |row| row
                    .get::<_, u64>(0))
                    .unwrap(),
                revision
            );
            assert_eq!(latest_snapshot(&f.project.root), snapshot);
        }
    }
}

fn project_tree(root: &Path) -> Vec<PathBuf> {
    fn collect(root: &Path, parent: &Path, output: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(parent).unwrap() {
            let entry = entry.unwrap();
            output.push(entry.path().strip_prefix(root).unwrap().to_path_buf());
            if entry.file_type().unwrap().is_dir() {
                collect(root, &entry.path(), output);
            }
        }
    }
    let mut output = Vec::new();
    collect(root, root, &mut output);
    output.sort();
    output
}

#[test]
fn nested_project_boundaries_reject_import_without_directory_side_effects() {
    let f = fixture();
    let parent = Path::new(&f.project.root).join("02_资产库");
    fs::remove_dir(parent.join("人物")).unwrap();
    let nested = f
        .service
        .create(&parent, "人物", f.project.manifest.settings.clone())
        .unwrap();
    let before = project_tree(Path::new(&nested.root));
    assert!(f
        .service
        .import_asset(
            &f.project.manifest.project_id,
            &f.source,
            "forbidden",
            "Character",
            "",
            None
        )
        .is_err());
    assert_eq!(project_tree(Path::new(&nested.root)), before);
    assert_eq!(f.service.list().unwrap().len(), 2);
}

#[test]
fn nested_project_metadata_blocks_snapshot_publication_and_restore_without_side_effects() {
    let f = fixture();
    let asset = imported(&f);
    let (_, db) = f.service.asset_connection(&asset.project_id).unwrap();
    let metadata = Path::new(&f.project.root).join(".lumalab/metadata");
    fs::rename(metadata.join("assets"), metadata.join("held-assets")).unwrap();
    let nested = f
        .service
        .create(&metadata, "assets", f.project.manifest.settings.clone())
        .unwrap();
    let before = project_tree(Path::new(&nested.root));
    assert!(f.service.snapshot_assets(&db, &f.project).is_err());
    let registry = tempdir().unwrap();
    assert!(fresh(&f, &registry)
        .get_asset(&asset.project_id, &asset.asset_id)
        .is_err());
    assert_eq!(project_tree(Path::new(&nested.root)), before);
}

#[test]
fn committed_snapshot_ahead_of_cache_is_recovered_without_reimport() {
    let f = fixture();
    let asset = imported(&f);
    let (_, mut db) = f.service.asset_connection(&asset.project_id).unwrap();
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    tx.execute(
        "UPDATE asset_versions SET status='REVIEW' WHERE asset_id=?1",
        [&asset.asset_id],
    )
    .unwrap();
    f.service.snapshot_assets(&tx, &f.project).unwrap();
    tx.rollback().unwrap();
    assert_eq!(
        f.service
            .get_asset(&asset.project_id, &asset.asset_id)
            .unwrap()
            .versions[0]
            .status,
        "REVIEW"
    );
    assert!(f
        .service
        .import_asset(&asset.project_id, &f.source, "retry", "Character", "", None)
        .is_err());
    assert_eq!(
        f.service
            .list_assets(&asset.project_id, 0, 24, "", "")
            .unwrap()
            .total,
        1
    );
}

#[test]
fn chinese_business_paths_and_legacy_manifest_survive_fresh_registry_recovery() {
    let f = fixture();
    assert!(f.project.manifest.chinese_paths);
    let chinese_asset = imported(&f);
    let version = &chinese_asset.versions[0];
    assert!(version.relative_path.starts_with("02_资产库/人物/"));
    assert!(version.relative_path.contains("/版本001-"));
    assert!(version.thumbnail_path.ends_with(".缩略图.jpg"));
    assert!(Path::new(&f.project.root).join("04_镜头").is_dir());
    let registry = tempdir().unwrap();
    let recovered = fresh(&f, &registry);
    assert_eq!(
        recovered
            .get_asset(&chinese_asset.project_id, &chinese_asset.asset_id)
            .unwrap()
            .versions[0]
            .relative_path,
        version.relative_path
    );
    recovered
        .resolve_asset(&chinese_asset.project_id, &chinese_asset.asset_id, 1)
        .unwrap();

    // A pre-localization manifest has no chinese_paths field. Its real paths stay English.
    let legacy_root = f.disk.path().join("Legacy");
    fs::create_dir_all(legacy_root.join(".lumalab/metadata")).unwrap();
    fs::create_dir_all(legacy_root.join("02_Assets/Characters")).unwrap();
    fs::create_dir_all(legacy_root.join("04_Shots")).unwrap();
    let mut manifest = serde_json::to_value(&f.project.manifest).unwrap();
    let legacy_id = Uuid::new_v4().to_string();
    manifest["project_id"] = legacy_id.clone().into();
    manifest["name"] = "Legacy".into();
    manifest.as_object_mut().unwrap().remove("chinese_paths");
    fs::write(
        legacy_root.join(".lumalab/project.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();
    let legacy = f.service.open(&legacy_root, None).unwrap();
    assert!(!legacy.manifest.chinese_paths);
    let asset = f
        .service
        .import_asset(&legacy_id, &f.source, "旧项目人物", "Character", "", None)
        .unwrap();
    assert!(asset.versions[0]
        .relative_path
        .starts_with("02_Assets/Characters/"));
    let shot = f
        .service
        .create_shot(&legacy_id, "S012", "旧项目镜头")
        .unwrap();
    let shot_source = f.disk.path().join("legacy-shot.png");
    let mut bytes = fs::read(&f.source).unwrap();
    bytes.extend_from_slice(b"legacy-shot");
    fs::write(&shot_source, bytes).unwrap();
    let shot = f
        .service
        .import_shot_image(&legacy_id, &shot.shot_id, &shot_source)
        .unwrap();
    assert_eq!(shot.versions.len(), 1);
    let new_registry = tempdir().unwrap();
    let restored = Storage::new(new_registry.path()).unwrap();
    restored.open(&legacy_root, None).unwrap();
    restored
        .resolve_asset(&legacy_id, &asset.asset_id, 1)
        .unwrap();
    assert_eq!(
        restored
            .get_shot(&legacy_id, &shot.shot_id)
            .unwrap()
            .versions
            .len(),
        1
    );
    assert!(!legacy_root.join("02_资产库").exists());
}

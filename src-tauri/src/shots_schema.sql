BEGIN IMMEDIATE;
CREATE TABLE IF NOT EXISTS shots(
 project_id TEXT NOT NULL REFERENCES project_meta(project_id) ON DELETE RESTRICT,
 shot_id TEXT NOT NULL, code TEXT NOT NULL, title TEXT NOT NULL,
 current_version INTEGER, base_asset_id TEXT,
 created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
 PRIMARY KEY(project_id,shot_id), UNIQUE(project_id,code), UNIQUE(project_id,base_asset_id),
 FOREIGN KEY(project_id,base_asset_id) REFERENCES assets(project_id,asset_id) ON DELETE RESTRICT,
 FOREIGN KEY(project_id,shot_id,current_version) REFERENCES shot_versions(project_id,shot_id,version) DEFERRABLE INITIALLY DEFERRED
);
CREATE TABLE IF NOT EXISTS shot_versions(
 project_id TEXT NOT NULL, shot_id TEXT NOT NULL, version INTEGER NOT NULL CHECK(version BETWEEN 1 AND 100),
 base_asset_id TEXT NOT NULL, base_asset_version INTEGER NOT NULL,
 camera_note TEXT NOT NULL, status TEXT NOT NULL CHECK(status IN ('DRAFT','REVIEW','APPROVED','LOCKED','ARCHIVED')),
 created_at TEXT NOT NULL,
 PRIMARY KEY(project_id,shot_id,version),
 FOREIGN KEY(project_id,shot_id) REFERENCES shots(project_id,shot_id) ON DELETE RESTRICT,
 FOREIGN KEY(project_id,base_asset_id,base_asset_version) REFERENCES asset_versions(project_id,asset_id,version) ON DELETE RESTRICT
);
CREATE TABLE IF NOT EXISTS shot_objects(
 project_id TEXT NOT NULL, shot_id TEXT NOT NULL, shot_version INTEGER NOT NULL, object_id TEXT NOT NULL,
 name TEXT NOT NULL, role TEXT NOT NULL CHECK(role IN ('character','background','prop','other')),
 x REAL NOT NULL CHECK(x>=0 AND x<1), y REAL NOT NULL CHECK(y>=0 AND y<1),
 width REAL NOT NULL CHECK(width>0 AND x+width<=1.000000001), height REAL NOT NULL CHECK(height>0 AND y+height<=1.000000001),
 z_index INTEGER NOT NULL,
 PRIMARY KEY(project_id,shot_id,shot_version,object_id),
 FOREIGN KEY(project_id,shot_id,shot_version) REFERENCES shot_versions(project_id,shot_id,version) ON DELETE RESTRICT
);
CREATE TABLE IF NOT EXISTS shot_asset_bindings(
 project_id TEXT NOT NULL, shot_id TEXT NOT NULL, shot_version INTEGER NOT NULL, object_id TEXT NOT NULL,
 attribute TEXT NOT NULL CHECK(attribute IN ('identity','face','hair','costume','shape','architecture','environment','reference')),
 asset_id TEXT NOT NULL, asset_version INTEGER NOT NULL,
 PRIMARY KEY(project_id,shot_id,shot_version,object_id,attribute),
 FOREIGN KEY(project_id,shot_id,shot_version,object_id) REFERENCES shot_objects(project_id,shot_id,shot_version,object_id) ON DELETE RESTRICT,
 FOREIGN KEY(project_id,asset_id,asset_version) REFERENCES asset_versions(project_id,asset_id,version) ON DELETE RESTRICT
);
CREATE TABLE IF NOT EXISTS masks(
 project_id TEXT NOT NULL, shot_id TEXT NOT NULL, shot_version INTEGER NOT NULL, object_id TEXT NOT NULL,
 asset_id TEXT NOT NULL, asset_version INTEGER NOT NULL,
 PRIMARY KEY(project_id,shot_id,shot_version,object_id),
 FOREIGN KEY(project_id,shot_id,shot_version,object_id) REFERENCES shot_objects(project_id,shot_id,shot_version,object_id) ON DELETE RESTRICT,
 FOREIGN KEY(project_id,asset_id,asset_version) REFERENCES asset_versions(project_id,asset_id,version) ON DELETE RESTRICT
);
CREATE TRIGGER IF NOT EXISTS shot_adoption_approved BEFORE UPDATE OF current_version ON shots
WHEN NEW.current_version IS NOT NULL AND NOT EXISTS(SELECT 1 FROM shot_versions WHERE project_id=NEW.project_id AND shot_id=NEW.shot_id AND version=NEW.current_version AND status IN ('APPROVED','LOCKED'))
BEGIN SELECT RAISE(ABORT,'Only approved shot versions can be adopted'); END;
CREATE TRIGGER IF NOT EXISTS shot_locked_status BEFORE UPDATE OF status ON shot_versions
WHEN OLD.status='LOCKED' AND NEW.status<>OLD.status
BEGIN SELECT RAISE(ABORT,'Locked shot version is immutable'); END;
CREATE TRIGGER IF NOT EXISTS shot_adopted_status BEFORE UPDATE OF status ON shot_versions
WHEN NEW.status NOT IN ('APPROVED','LOCKED') AND EXISTS(SELECT 1 FROM shots WHERE project_id=OLD.project_id AND shot_id=OLD.shot_id AND current_version=OLD.version)
BEGIN SELECT RAISE(ABORT,'Adopted shot version must remain approved'); END;
CREATE TRIGGER IF NOT EXISTS referenced_asset_status BEFORE UPDATE OF status ON asset_versions
WHEN NEW.status='ARCHIVED' AND (
 EXISTS(SELECT 1 FROM shot_versions WHERE project_id=OLD.project_id AND base_asset_id=OLD.asset_id AND base_asset_version=OLD.version) OR
 EXISTS(SELECT 1 FROM shot_asset_bindings WHERE project_id=OLD.project_id AND asset_id=OLD.asset_id AND asset_version=OLD.version) OR
 EXISTS(SELECT 1 FROM masks WHERE project_id=OLD.project_id AND asset_id=OLD.asset_id AND asset_version=OLD.version))
BEGIN SELECT RAISE(ABORT,'Asset version is pinned by a shot'); END;
INSERT OR IGNORE INTO schema_migrations VALUES(2,strftime('%Y-%m-%dT%H:%M:%fZ','now'));
COMMIT;

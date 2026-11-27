PRAGMA journal_mode=WAL;
PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS schema_migrations(version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS project_meta(project_id TEXT PRIMARY KEY, revision INTEGER NOT NULL DEFAULT 0 CHECK(revision>=0));
CREATE TABLE IF NOT EXISTS project_settings(project_id TEXT PRIMARY KEY REFERENCES project_meta(project_id) ON DELETE RESTRICT, settings TEXT NOT NULL CHECK(json_valid(settings)));
CREATE TABLE IF NOT EXISTS storage_locations(project_id TEXT PRIMARY KEY REFERENCES project_meta(project_id) ON DELETE RESTRICT, root TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS assets(
 project_id TEXT NOT NULL REFERENCES project_meta(project_id) ON DELETE RESTRICT,
 asset_id TEXT NOT NULL,
 asset_type TEXT NOT NULL CHECK(asset_type IN ('Character','Costume','Prop','Location','Environment','Reference','ShotImage','Keyframe','Mask')),
 name TEXT NOT NULL, description TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
 PRIMARY KEY(project_id,asset_id)
);
CREATE TABLE IF NOT EXISTS asset_versions(
 project_id TEXT NOT NULL, asset_id TEXT NOT NULL, version INTEGER NOT NULL CHECK(version BETWEEN 1 AND 100),
 relative_path TEXT NOT NULL, thumbnail_path TEXT NOT NULL, checksum TEXT NOT NULL, thumbnail_checksum TEXT NOT NULL,
 status TEXT NOT NULL CHECK(status IN ('DRAFT','REVIEW','APPROVED','LOCKED','ARCHIVED')),
 created_at TEXT NOT NULL, width INTEGER NOT NULL CHECK(width>0), height INTEGER NOT NULL CHECK(height>0), byte_size INTEGER NOT NULL CHECK(byte_size>0),
 PRIMARY KEY(project_id,asset_id,version), UNIQUE(project_id,relative_path), UNIQUE(project_id,thumbnail_path), UNIQUE(project_id,checksum),
 FOREIGN KEY(project_id,asset_id) REFERENCES assets(project_id,asset_id) ON DELETE RESTRICT
);
CREATE TABLE IF NOT EXISTS canonical_bindings(
 project_id TEXT NOT NULL, asset_id TEXT NOT NULL, attribute TEXT NOT NULL, version INTEGER NOT NULL,
 PRIMARY KEY(project_id,asset_id,attribute),
 FOREIGN KEY(project_id,asset_id,version) REFERENCES asset_versions(project_id,asset_id,version) ON DELETE RESTRICT
);
CREATE TABLE IF NOT EXISTS audit_logs(
 id INTEGER PRIMARY KEY, project_id TEXT NOT NULL REFERENCES project_meta(project_id) ON DELETE RESTRICT,
 operation TEXT NOT NULL, asset_id TEXT, version INTEGER, created_at TEXT NOT NULL
);
CREATE TRIGGER IF NOT EXISTS canonical_approved_insert BEFORE INSERT ON canonical_bindings
WHEN (SELECT status FROM asset_versions WHERE project_id=NEW.project_id AND asset_id=NEW.asset_id AND version=NEW.version) NOT IN ('APPROVED','LOCKED')
BEGIN SELECT RAISE(ABORT,'Canonical version must be approved or locked'); END;
CREATE TRIGGER IF NOT EXISTS canonical_approved_update BEFORE UPDATE ON canonical_bindings
WHEN (SELECT status FROM asset_versions WHERE project_id=NEW.project_id AND asset_id=NEW.asset_id AND version=NEW.version) NOT IN ('APPROVED','LOCKED')
BEGIN SELECT RAISE(ABORT,'Canonical version must be approved or locked'); END;
CREATE TRIGGER IF NOT EXISTS locked_status_immutable BEFORE UPDATE OF status ON asset_versions
WHEN OLD.status='LOCKED' AND NEW.status<>OLD.status
BEGIN SELECT RAISE(ABORT,'Locked version is immutable'); END;
CREATE TRIGGER IF NOT EXISTS canonical_status_protected BEFORE UPDATE OF status ON asset_versions
WHEN NEW.status NOT IN ('APPROVED','LOCKED') AND EXISTS(SELECT 1 FROM canonical_bindings WHERE project_id=OLD.project_id AND asset_id=OLD.asset_id AND version=OLD.version)
BEGIN SELECT RAISE(ABORT,'Canonical version cannot be archived'); END;
INSERT OR IGNORE INTO schema_migrations VALUES(1,strftime('%Y-%m-%dT%H:%M:%fZ','now'));

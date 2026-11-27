PRAGMA journal_mode=WAL;
BEGIN;
CREATE TABLE IF NOT EXISTS schema_migrations(version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS projects(
    project_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    root TEXT NOT NULL UNIQUE,
    manifest TEXT NOT NULL CHECK(json_valid(manifest)),
    last_opened TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS audit_logs(
    id INTEGER PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(project_id) ON DELETE RESTRICT,
    operation TEXT NOT NULL,
    created_at TEXT NOT NULL
);
INSERT OR IGNORE INTO schema_migrations VALUES(1,strftime('%Y-%m-%dT%H:%M:%fZ','now'));
COMMIT;

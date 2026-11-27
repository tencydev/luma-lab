BEGIN IMMEDIATE;
CREATE TABLE IF NOT EXISTS revision_plans(
 project_id TEXT NOT NULL, plan_id TEXT NOT NULL,
 shot_id TEXT NOT NULL, source_version INTEGER NOT NULL, target_object_id TEXT NOT NULL,
 operation TEXT NOT NULL CHECK(operation='replace_character'),
 replacement_asset_id TEXT NOT NULL, replacement_asset_version INTEGER NOT NULL,
 instruction TEXT NOT NULL CHECK(length(instruction)>0),
 status TEXT NOT NULL CHECK(status IN ('DRAFT','CONFIRMED','CANCELLED')),
 input_digest TEXT NOT NULL CHECK(length(input_digest)=64), created_at TEXT NOT NULL,
 confirmed_at TEXT, confirmed_by TEXT, cancelled_at TEXT,
 PRIMARY KEY(project_id,plan_id),
 FOREIGN KEY(project_id,shot_id,source_version,target_object_id) REFERENCES shot_objects(project_id,shot_id,shot_version,object_id) ON DELETE RESTRICT,
 FOREIGN KEY(project_id,replacement_asset_id,replacement_asset_version) REFERENCES asset_versions(project_id,asset_id,version) ON DELETE RESTRICT,
 CHECK((confirmed_at IS NULL AND confirmed_by IS NULL) OR (confirmed_at IS NOT NULL AND confirmed_by IS NOT NULL)),
 CHECK((status='DRAFT' AND confirmed_at IS NULL AND cancelled_at IS NULL)
    OR (status='CONFIRMED' AND confirmed_at IS NOT NULL AND cancelled_at IS NULL)
    OR (status='CANCELLED' AND cancelled_at IS NOT NULL))
);
CREATE TABLE IF NOT EXISTS revision_plan_attributes(
 project_id TEXT NOT NULL, plan_id TEXT NOT NULL,
 attribute TEXT NOT NULL CHECK(attribute IN ('identity','face','hair')),
 PRIMARY KEY(project_id,plan_id,attribute),
 FOREIGN KEY(project_id,plan_id) REFERENCES revision_plans(project_id,plan_id) ON DELETE RESTRICT
);
CREATE TABLE IF NOT EXISTS revision_plan_inputs(
 project_id TEXT NOT NULL, plan_id TEXT NOT NULL, asset_id TEXT NOT NULL, asset_version INTEGER NOT NULL,
 relative_path TEXT NOT NULL, checksum TEXT NOT NULL CHECK(length(checksum)=64),
 width INTEGER NOT NULL CHECK(width>0), height INTEGER NOT NULL CHECK(height>0), byte_size INTEGER NOT NULL CHECK(byte_size>0),
 PRIMARY KEY(project_id,plan_id,asset_id,asset_version),
 FOREIGN KEY(project_id,plan_id) REFERENCES revision_plans(project_id,plan_id) ON DELETE RESTRICT,
 FOREIGN KEY(project_id,asset_id,asset_version) REFERENCES asset_versions(project_id,asset_id,version) ON DELETE RESTRICT
);
CREATE TRIGGER IF NOT EXISTS revision_plan_immutable BEFORE UPDATE ON revision_plans
WHEN NEW.project_id<>OLD.project_id OR NEW.plan_id<>OLD.plan_id OR NEW.shot_id<>OLD.shot_id
 OR NEW.source_version<>OLD.source_version OR NEW.target_object_id<>OLD.target_object_id
 OR NEW.operation<>OLD.operation OR NEW.replacement_asset_id<>OLD.replacement_asset_id
 OR NEW.replacement_asset_version<>OLD.replacement_asset_version OR NEW.instruction<>OLD.instruction
 OR NEW.input_digest<>OLD.input_digest OR NEW.created_at<>OLD.created_at
 OR (OLD.cancelled_at IS NOT NULL AND NEW.cancelled_at IS NOT OLD.cancelled_at)
 OR (OLD.confirmed_at IS NOT NULL AND (NEW.confirmed_at IS NOT OLD.confirmed_at OR NEW.confirmed_by IS NOT OLD.confirmed_by))
BEGIN SELECT RAISE(ABORT,'Revision plan inputs are immutable; create a new plan'); END;
CREATE TRIGGER IF NOT EXISTS revision_plan_transition BEFORE UPDATE OF status ON revision_plans
WHEN NOT ((OLD.status='DRAFT' AND NEW.status IN ('CONFIRMED','CANCELLED')) OR (OLD.status='CONFIRMED' AND NEW.status='CANCELLED'))
BEGIN SELECT RAISE(ABORT,'Invalid revision plan transition'); END;
CREATE TRIGGER IF NOT EXISTS revision_attributes_immutable BEFORE UPDATE ON revision_plan_attributes
BEGIN SELECT RAISE(ABORT,'Revision attributes are immutable'); END;
CREATE TRIGGER IF NOT EXISTS revision_inputs_immutable BEFORE UPDATE ON revision_plan_inputs
BEGIN SELECT RAISE(ABORT,'Revision input files are immutable'); END;
CREATE TRIGGER IF NOT EXISTS revision_asset_status BEFORE UPDATE OF status ON asset_versions
WHEN NEW.status NOT IN ('APPROVED','LOCKED') AND EXISTS(
 SELECT 1 FROM revision_plans p WHERE p.project_id=OLD.project_id AND p.replacement_asset_id=OLD.asset_id
 AND p.replacement_asset_version=OLD.version AND p.status IN ('DRAFT','CONFIRMED'))
BEGIN SELECT RAISE(ABORT,'Asset version is referenced by an active revision plan'); END;
CREATE TRIGGER IF NOT EXISTS revision_source_status BEFORE UPDATE OF status ON shot_versions
WHEN NEW.status NOT IN ('APPROVED','LOCKED') AND EXISTS(
 SELECT 1 FROM revision_plans p WHERE p.project_id=OLD.project_id AND p.shot_id=OLD.shot_id
 AND p.source_version=OLD.version AND p.status IN ('DRAFT','CONFIRMED'))
BEGIN SELECT RAISE(ABORT,'Shot version is referenced by an active revision plan'); END;
INSERT OR IGNORE INTO schema_migrations VALUES(3,strftime('%Y-%m-%dT%H:%M:%fZ','now'));
COMMIT;

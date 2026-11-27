use luma_core::{Settings, Storage};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tempfile::{tempdir, TempDir};

const BINARY: &str = env!("CARGO_BIN_EXE_luma-mcp");
const MODERN: &str = "2026-07-28";

struct Fixture {
    _local: TempDir,
    disk: TempDir,
    workspace: PathBuf,
    storage: Storage,
    project_id: String,
    root: PathBuf,
    hidden_id: String,
    hidden_root: PathBuf,
    shot_id: String,
    draft_id: String,
    foreign_shot: String,
    character_id: String,
    mask_id: String,
}
fn image(parent: &Path, name: &str) -> PathBuf {
    let path = parent.join(format!("{name}.png"));
    let mut bytes = include_bytes!("../icons/32x32.png").to_vec();
    bytes.extend_from_slice(name.as_bytes());
    fs::write(&path, bytes).unwrap();
    path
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
        .create(disk.path(), "Allowed", settings.clone())
        .unwrap();
    let hidden = storage
        .create(disk.path(), "PRIVATE PROJECT DO NOT EXPOSE", settings)
        .unwrap();
    let id = &project.manifest.project_id;
    let character = storage
        .import_asset(
            id,
            &image(disk.path(), "character"),
            "Character A",
            "Character",
            "",
            None,
        )
        .unwrap();
    let mask = storage
        .import_asset(
            id,
            &image(disk.path(), "mask"),
            "Approved mask",
            "Mask",
            "",
            None,
        )
        .unwrap();
    for asset in [&character, &mask] {
        for status in ["REVIEW", "APPROVED"] {
            storage
                .set_asset_status(id, &asset.asset_id, 1, status)
                .unwrap();
        }
    }
    storage
        .set_canonical_asset(id, &character.asset_id, 1, "identity")
        .unwrap();
    let shot = storage.create_shot(id, "S012", "Approved shot").unwrap();
    storage
        .import_shot_image(id, &shot.shot_id, &image(disk.path(), "base"))
        .unwrap();
    let object = serde_json::from_value(json!({
        "object_id":uuid::Uuid::new_v4().to_string(),"name":"Target A","role":"character",
        "x":0.1,"y":0.2,"width":0.3,"height":0.4,"z_index":0,
        "bindings":[{"attribute":"identity","asset_id":character.asset_id,"asset_version":1}],
        "mask":{"asset_id":mask.asset_id,"asset_version":1}
    }))
    .unwrap();
    storage
        .save_shot_scene(id, &shot.shot_id, 1, "Preserve composition", vec![object])
        .unwrap();
    for status in ["REVIEW", "APPROVED"] {
        storage
            .set_shot_status(id, &shot.shot_id, 2, status)
            .unwrap();
    }
    storage
        .import_shot_image(id, &shot.shot_id, &image(disk.path(), "new-draft-base"))
        .unwrap();
    let draft = storage.create_shot(id, "S013", "Unapproved draft").unwrap();
    storage
        .import_shot_image(id, &draft.shot_id, &image(disk.path(), "draft-base"))
        .unwrap();
    let foreign = storage
        .create_shot(&hidden.manifest.project_id, "S099", "Hidden shot")
        .unwrap();
    Fixture {
        _local: local,
        disk,
        workspace,
        storage,
        project_id: id.clone(),
        root: project.root.into(),
        hidden_id: hidden.manifest.project_id,
        hidden_root: hidden.root.into(),
        shot_id: shot.shot_id,
        draft_id: draft.shot_id,
        foreign_shot: foreign.shot_id,
        character_id: character.asset_id,
        mask_id: mask.asset_id,
    }
}

struct Session {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
    output_thread: Option<JoinHandle<()>>,
    error_thread: Option<JoinHandle<String>>,
    next_id: u32,
}
impl Session {
    fn start(f: &Fixture) -> Self {
        let mut child = Command::new(BINARY)
            .arg("--workspace")
            .arg(&f.workspace)
            .arg("--project")
            .arg(&f.project_id)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take();
        let output = child.stdout.take().unwrap();
        let mut errors = child.stderr.take().unwrap();
        let (sender, lines) = mpsc::channel();
        let output_thread = thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                if sender.send(line.unwrap()).is_err() {
                    break;
                }
            }
        });
        let error_thread = thread::spawn(move || {
            let mut text = String::new();
            errors.read_to_string(&mut text).unwrap();
            text
        });
        Self {
            child,
            input,
            lines,
            output_thread: Some(output_thread),
            error_thread: Some(error_thread),
            next_id: 0,
        }
    }
    fn send(&mut self, value: Value) {
        self.raw(&serde_json::to_string(&value).unwrap());
    }
    fn raw(&mut self, line: &str) {
        writeln!(self.input.as_mut().unwrap(), "{line}").unwrap();
        self.input.as_mut().unwrap().flush().unwrap();
    }
    fn receive(&self) -> Value {
        let line = self
            .lines
            .recv_timeout(Duration::from_secs(10))
            .expect("MCP response timeout or premature exit");
        let value: Value =
            serde_json::from_str(&line).expect("stdout must contain only JSON protocol messages");
        assert_eq!(value["jsonrpc"], "2.0");
        assert!(value.get("result").is_some() ^ value.get("error").is_some());
        value
    }
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        let response = self.receive();
        assert_eq!(response["id"], id);
        response
    }
    fn initialize(&mut self, version: &str) -> String {
        let response = self.request("initialize", json!({"protocolVersion":version,"capabilities":{},"clientInfo":{"name":"real-subprocess-regression","version":"1"}}));
        assert_eq!(
            response["result"]["capabilities"]["tools"]["listChanged"],
            false
        );
        self.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        response["result"]["protocolVersion"]
            .as_str()
            .unwrap()
            .into()
    }
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":arguments}))
    }
    fn finish(self) -> String {
        self.finish_with_status(true)
    }
    fn finish_with_status(mut self, success: bool) -> String {
        self.input.take(); // EOF is the MCP stdio graceful-shutdown signal.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert_eq!(
                    status.success(),
                    success,
                    "Unexpected MCP child status: {status}"
                );
                break;
            }
            assert!(Instant::now() < deadline, "MCP server did not exit on EOF");
            thread::sleep(Duration::from_millis(10));
        }
        self.output_thread.take().unwrap().join().unwrap();
        assert!(
            self.lines.try_iter().collect::<Vec<_>>().is_empty(),
            "Unexpected notification response or stdout log"
        );
        self.error_thread.take().unwrap().join().unwrap()
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
fn data(response: &Value) -> &Value {
    assert!(response.get("error").is_none(), "{response}");
    assert_eq!(response["result"]["isError"], false, "{response}");
    let result = &response["result"];
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, result["structuredContent"]);
    &result["structuredContent"]
}
fn tool_failed(response: &Value, message: &str) {
    assert!(response.get("error").is_none(), "{response}");
    assert_eq!(response["result"]["isError"], true, "{response}");
    assert!(
        response["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(message),
        "{response}"
    );
    assert!(response["result"].get("structuredContent").is_none());
}
fn tree(root: &Path) -> Vec<(PathBuf, String)> {
    let mut result = Vec::new();
    for item in fs::read_dir(root).unwrap() {
        let path = item.unwrap().path();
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
fn business_counters(f: &Fixture) -> Vec<(u64, u64)> {
    [&f.project_id, &f.hidden_id]
        .iter()
        .map(|id| {
            let db = rusqlite::Connection::open(
                f.workspace
                    .join("project-workspaces")
                    .join(format!("{id}.sqlite3")),
            )
            .unwrap();
            (
                db.query_row("SELECT revision FROM project_meta", [], |r| r.get(0))
                    .unwrap(),
                db.query_row("SELECT COUNT(*) FROM audit_logs", [], |r| r.get(0))
                    .unwrap(),
            )
        })
        .collect()
}

#[test]
fn legacy_subprocess_lists_scoped_projects_shots_and_verified_approved_references_without_writes() {
    let f = fixture();
    let before = tree(f.disk.path());
    let counters = business_counters(&f);
    let mut session = Session::start(&f);
    assert_eq!(session.initialize("2025-11-25"), "2025-11-25");
    let listed = session.request("tools/list", json!({}));
    let names: Vec<_> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| {
            assert_eq!(tool["annotations"]["readOnlyHint"], true);
            assert_eq!(tool["annotations"]["openWorldHint"], false);
            assert_eq!(tool["inputSchema"]["additionalProperties"], false);
            tool["name"].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        names,
        ["list_projects", "list_shots", "get_shot_reference_bundle"]
    );
    let projects = session.call("list_projects", json!({"limit":1}));
    assert_eq!(data(&projects)["total"], 1);
    assert_eq!(data(&projects)["items"][0]["project_id"], f.project_id);
    assert!(!projects.to_string().contains("PRIVATE PROJECT"));
    assert!(!projects.to_string().contains(&f.hidden_id));
    let shots = session.call("list_shots", json!({"project_id":f.project_id,"limit":1}));
    assert_eq!(data(&shots)["project_id"], f.project_id);
    assert_eq!(data(&shots)["total"], 2);
    assert_eq!(data(&shots)["items"][0]["shot_id"], f.shot_id);
    assert_eq!(data(&shots)["items"][0]["current_version"], 2);
    assert_eq!(data(&shots)["items"][0]["latest_version"], 3);
    let second = session.call(
        "list_shots",
        json!({"project_id":f.project_id,"offset":1,"limit":1}),
    );
    assert_eq!(data(&second)["items"][0]["shot_id"], f.draft_id);
    let bundle = session.call(
        "get_shot_reference_bundle",
        json!({"project_id":f.project_id,"shot_id":f.shot_id}),
    );
    let bundle = data(&bundle);
    assert_eq!(bundle["project_id"], f.project_id);
    assert_eq!(bundle["shot_id"], f.shot_id);
    assert_eq!(bundle["source"]["version"], 2);
    assert_eq!(bundle["source"]["status"], "APPROVED");
    assert_eq!(bundle["source"]["base_asset_version"], 1);
    assert_eq!(
        bundle["source"]["objects"][0]["bindings"][0]["asset_id"],
        f.character_id
    );
    assert_eq!(
        bundle["source"]["objects"][0]["bindings"][0]["asset_version"],
        1
    );
    assert_eq!(
        bundle["source"]["objects"][0]["mask"]["asset_id"],
        f.mask_id
    );
    assert_eq!(bundle["files"].as_array().unwrap().len(), 3);
    for file in bundle["files"].as_array().unwrap() {
        let path = Path::new(file["path"].as_str().unwrap());
        assert!(path.starts_with(&f.root));
        assert_eq!(
            file["checksum"],
            format!("{:x}", Sha256::digest(fs::read(path).unwrap()))
        );
        assert_eq!(file["width"], 32);
        assert_eq!(file["height"], 32);
        assert_eq!(file["asset_version"], 1);
    }
    let stderr = session.finish();
    assert!(stderr.contains("read-only stdio server"));
    // Restart the actual executable, not a simulated IPC handler or Rust-only dispatcher.
    let mut restarted = Session::start(&f);
    assert_eq!(restarted.initialize("2025-06-18"), "2025-06-18");
    let again = restarted.call(
        "get_shot_reference_bundle",
        json!({"project_id":f.project_id,"shot_id":f.shot_id}),
    );
    assert_eq!(data(&again), bundle);
    restarted.finish();
    assert_eq!(business_counters(&f), counters);
    assert_eq!(tree(f.disk.path()), before);
}

#[test]
fn subprocess_rejects_scope_paths_invalid_ids_unapproved_and_broken_references() {
    let f = fixture();
    let mut session = Session::start(&f);
    session.initialize("2025-11-25");
    for name in ["list_shots", "get_shot_reference_bundle"] {
        let arguments = if name == "list_shots" {
            json!({"project_id":f.hidden_id})
        } else {
            json!({"project_id":f.hidden_id,"shot_id":f.foreign_shot})
        };
        let denied = session.call(name, arguments);
        tool_failed(&denied, "授权范围");
        assert!(!denied.to_string().contains(f.hidden_root.to_str().unwrap()));
    }
    for arguments in [
        json!({"project_id":"../../etc/passwd","shot_id":f.shot_id}),
        json!({"project_id":f.project_id,"shot_id":"S012"}),
        json!({"project_id":f.project_id,"shot_id":"/etc/passwd"}),
        json!({"project_id":f.project_id,"shot_id":f.shot_id,"path":"/etc/passwd"}),
    ] {
        assert_eq!(
            session.call("get_shot_reference_bundle", arguments)["result"]["isError"],
            true
        );
    }
    let draft = session.call(
        "get_shot_reference_bundle",
        json!({"project_id":f.project_id,"shot_id":f.draft_id}),
    );
    tool_failed(&draft, "已批准采用");
    let foreign = session.call(
        "get_shot_reference_bundle",
        json!({"project_id":f.project_id,"shot_id":f.foreign_shot}),
    );
    tool_failed(&foreign, "不属于当前项目");
    for arguments in [
        json!({"project_id":f.project_id,"limit":0}),
        json!({"project_id":f.project_id,"limit":51}),
        json!({"project_id":f.project_id,"offset":-1}),
    ] {
        assert_eq!(
            session.call("list_shots", arguments)["result"]["isError"],
            true
        );
    }
    let original = f.storage.get_shot(&f.project_id, &f.shot_id).unwrap();
    let counters = business_counters(&f);
    let references = f
        .storage
        .get_shot_reference_bundle(&f.project_id, &f.shot_id)
        .unwrap();
    let mut paths: Vec<_> = references
        .files
        .iter()
        .map(|file| PathBuf::from(&file.path))
        .collect();
    let character = f.storage.get_asset(&f.project_id, &f.character_id).unwrap();
    paths.push(f.root.join(&character.versions[0].thumbnail_path));
    for path in paths {
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, b"damaged reference").unwrap();
        let result = session.call(
            "get_shot_reference_bundle",
            json!({"project_id":f.project_id,"shot_id":f.shot_id}),
        );
        tool_failed(&result, "完整性");
        fs::write(path, bytes).unwrap();
    }
    let mask = f.storage.get_asset(&f.project_id, &f.mask_id).unwrap();
    let path = f.root.join(&mask.versions[0].relative_path);
    let held = path.with_extension("held");
    fs::rename(&path, &held).unwrap();
    assert_eq!(
        session.call(
            "get_shot_reference_bundle",
            json!({"project_id":f.project_id,"shot_id":f.shot_id})
        )["result"]["isError"],
        true
    );
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(f.disk.path().join("mask.png"), &path).unwrap();
        assert_eq!(
            session.call(
                "get_shot_reference_bundle",
                json!({"project_id":f.project_id,"shot_id":f.shot_id})
            )["result"]["isError"],
            true
        );
        fs::rename(&path, path.with_extension("rejected-link")).unwrap();
    }
    fs::rename(&held, &path).unwrap();
    data(&session.call(
        "get_shot_reference_bundle",
        json!({"project_id":f.project_id,"shot_id":f.shot_id}),
    ));
    fs::rename(&f.root, f.disk.path().join("offline")).unwrap();
    tool_failed(
        &session.call(
            "get_shot_reference_bundle",
            json!({"project_id":f.project_id,"shot_id":f.shot_id}),
        ),
        "离线",
    );
    session.finish();
    assert_eq!(business_counters(&f), counters);
    assert_eq!(
        serde_json::to_value(f.storage.get_shot(&f.project_id, &f.shot_id).unwrap()).unwrap(),
        serde_json::to_value(original).unwrap()
    );
}

#[test]
fn subprocess_handles_rpc_errors_notifications_legacy_lifecycle_and_eof() {
    let f = fixture();
    let mut session = Session::start(&f);
    assert_eq!(
        session.request("tools/list", json!({}))["error"]["code"],
        -32602
    );
    assert_eq!(session.request("ping", json!({}))["result"], json!({}));
    session.raw("not JSON");
    assert_eq!(session.receive()["error"]["code"], -32700);
    for invalid in [
        json!([]),
        json!(42),
        json!({"jsonrpc":"1.0","id":1,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":null,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":1.5,"method":"ping"}),
    ] {
        session.send(invalid);
        assert_eq!(session.receive()["error"]["code"], -32600);
    }
    assert_eq!(session.initialize("1900-01-01"), "2025-11-25");
    for notification in [
        json!({"jsonrpc":"2.0","method":"notifications/unknown"}),
        json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":123}}),
        json!({"jsonrpc":"2.0","method":"tools/call","params":{"name":"get_shot_reference_bundle"}}),
        json!({"jsonrpc":"2.0","method":"notifications/unknown","params":[]}),
    ] {
        session.send(notification);
    }
    assert_eq!(session.request("ping", json!({}))["result"], json!({}));
    assert_eq!(
        session.request("resources/read", json!({"uri":"file:///etc/passwd"}))["error"]["code"],
        -32601
    );
    assert_eq!(
        session.call("import_asset", json!({}))["error"]["code"],
        -32602
    );
    assert_eq!(
        session.request("tools/call", json!({"name":"list_projects","arguments":[]}))["error"]
            ["code"],
        -32602
    );
    assert_eq!(
        session.request("tools/list", json!({"cursor":"bad"}))["error"]["code"],
        -32602
    );
    assert_eq!(session.request("ping", json!([]))["error"]["code"], -32602);
    assert_eq!(
        session.request("initialize", json!({}))["error"]["code"],
        -32600
    );
    session.send(json!({"jsonrpc":"2.0","id":"string-id","method":"ping"}));
    assert_eq!(session.receive()["id"], "string-id");
    session.finish();
}

fn modern_meta() -> Value {
    json!({"io.modelcontextprotocol/protocolVersion":MODERN,"io.modelcontextprotocol/clientCapabilities":{},"io.modelcontextprotocol/clientInfo":{"name":"modern-stdio-test","version":"1"}})
}
#[test]
fn subprocess_supports_current_stateless_mcp_metadata_and_discovery() {
    let f = fixture();
    let mut session = Session::start(&f);
    let discover = session.request("server/discover", json!({"_meta":modern_meta()}));
    assert_eq!(discover["result"]["resultType"], "complete");
    assert_eq!(discover["result"]["supportedVersions"][0], MODERN);
    assert_eq!(
        discover["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "luma-readonly"
    );
    let tools = session.request("tools/list", json!({"_meta":modern_meta()}));
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 3);
    let projects = session.request(
        "tools/call",
        json!({"_meta":modern_meta(),"name":"list_projects","arguments":{}}),
    );
    assert_eq!(data(&projects)["total"], 1);
    let bundle = session.request("tools/call", json!({"_meta":modern_meta(),"name":"get_shot_reference_bundle","arguments":{"project_id":f.project_id,"shot_id":f.shot_id}}));
    assert_eq!(data(&bundle)["source"]["version"], 2);
    assert_eq!(bundle["result"]["resultType"], "complete");
    let mut unsupported = modern_meta();
    unsupported["io.modelcontextprotocol/protocolVersion"] = json!("2099-01-01");
    let mismatch = session.request("tools/list", json!({"_meta":unsupported}));
    assert_eq!(mismatch["error"]["code"], -32022);
    assert_eq!(mismatch["error"]["data"]["supported"], json!([MODERN]));
    for meta in [
        json!({"io.modelcontextprotocol/protocolVersion":MODERN}),
        json!({"io.modelcontextprotocol/clientCapabilities":{}}),
        json!([]),
    ] {
        assert_eq!(
            session.request("tools/list", json!({"_meta":meta}))["error"]["code"],
            -32602
        );
    }
    // A previous modern request must not implicitly establish version/capability state.
    assert_eq!(
        session.request("tools/list", json!({}))["error"]["code"],
        -32602
    );
    session.finish();
}

#[test]
fn subprocess_limits_message_size_and_closes_after_protocol_diagnostic() {
    let f = fixture();
    let mut session = Session::start(&f);
    // No newline: the bounded reader must reject this without waiting for more input.
    session
        .input
        .as_mut()
        .unwrap()
        .write_all(&vec![b' '; 64 * 1024 + 1])
        .unwrap();
    session.input.as_mut().unwrap().flush().unwrap();
    assert_eq!(session.receive()["error"]["code"], -32600);
    assert!(session
        .finish_with_status(false)
        .contains("Input message too large"));
}

#[test]
fn subprocess_fails_closed_on_bad_startup_and_keeps_stdout_protocol_only() {
    let f = fixture();
    let before = tree(f.disk.path());
    let missing = f.disk.path().join("do-not-create");
    for arguments in [
        vec![],
        vec!["--workspace".into(), f.workspace.clone().into_os_string()],
        vec![
            "--workspace".into(),
            "relative".into(),
            "--project".into(),
            f.project_id.clone().into(),
        ],
        vec![
            "--workspace".into(),
            missing.clone().into_os_string(),
            "--project".into(),
            f.project_id.clone().into(),
        ],
        vec![
            "--workspace".into(),
            f.workspace.clone().into_os_string(),
            "--project".into(),
            "bad".into(),
        ],
        vec![
            "--workspace".into(),
            f.workspace.clone().into_os_string(),
            "--project".into(),
            uuid::Uuid::new_v4().to_string().into(),
        ],
    ] {
        let result = Command::new(BINARY)
            .args(arguments)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert!(!result.stderr.is_empty());
    }
    assert!(!missing.exists());
    let help = Command::new(BINARY).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(help.stdout.is_empty());
    assert!(String::from_utf8(help.stderr).unwrap().contains("Usage:"));
    assert_eq!(tree(f.disk.path()), before);
}

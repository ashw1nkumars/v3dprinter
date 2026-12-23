use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

impl Session {
    fn start(out_dir: &std::path::Path) -> Session {
        let mut child = Command::new(env!("CARGO_BIN_EXE_v3d"))
            .args(["mcp", "--out-dir", out_dir.to_str().unwrap()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Session {
            child,
            stdin,
            stdout,
            next: 1,
        }
    }

    fn send(&mut self, v: Value) {
        writeln!(self.stdin, "{v}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let r: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(r["id"], id);
        r
    }

    fn tool(&mut self, name: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name": name, "arguments": args}))["result"].clone()
    }

    fn stateless(&mut self, method: &str, mut params: Value) -> Value {
        params["_meta"] = meta();
        self.request(method, params)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": {"name": "test", "version": "0"}
    })
}

const PLATE: &str = "box(60, 40, 5) - cylinder(d=6, h=20)";

#[test]
fn full_session_over_stdio() {
    let dir = std::env::temp_dir().join(format!("v3d-mcp-test-{}", std::process::id()));
    let mut s = Session::start(&dir);

    let init = s.request(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "v3dprinter");
    assert!(init["result"]["capabilities"]["tools"].is_object());
    s.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    assert_eq!(s.request("ping", json!({}))["result"], json!({}));

    let list = s.request("tools/list", json!({}));
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["v3d_eval", "v3d_export", "v3d_measure", "v3d_reference"]
    );
    for t in list["result"]["tools"].as_array().unwrap() {
        assert_eq!(t["inputSchema"]["type"], "object");
        assert!(!t["description"].as_str().unwrap().is_empty());
    }

    let r = s.tool("v3d_reference", json!({}));
    assert!(r["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("### cylinder"));

    let r = s.tool("v3d_eval", json!({"source": PLATE, "resolution": 0.8}));
    assert_eq!(r["isError"], false);
    let stats: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(stats["watertight"], true);
    assert_eq!(r["content"][1]["type"], "image");
    assert_eq!(r["content"][1]["mimeType"], "image/png");
    assert!(r["content"][1]["data"]
        .as_str()
        .unwrap()
        .starts_with("iVBORw0KGgo"));

    let r = s.tool("v3d_eval", json!({"source": "cylinder(radius=3, h=4)"}));
    assert_eq!(r["isError"], true);
    let t = r["content"][0]["text"].as_str().unwrap();
    assert!(
        t.contains("part.v3d:1:10: error: unknown argument `radius`")
            && t.contains("did you mean `r` or `d`?")
    );

    let r = s.tool(
        "v3d_measure",
        json!({"source": PLATE, "resolution": 0.5, "queries": [
            {"type": "cross_section", "z": 2.5},
            {"type": "ray", "origin": [10, 0, 20], "direction": [0, 0, -1]},
            {"type": "ray", "origin": [-40, 0, 2.5], "direction": [1, 0, 0]}
        ]}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let m: Value = serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap();
    let area = m["results"][0]["area_mm2"].as_f64().unwrap();
    assert!(
        (area - (2400.0 - std::f64::consts::PI * 9.0)).abs() < 12.0,
        "{area}"
    );
    assert_eq!(m["results"][0]["loops"].as_array().unwrap().len(), 2);
    let wall = m["results"][1]["wall_thicknesses_mm"][0].as_f64().unwrap();
    assert!((wall - 5.0).abs() < 1e-3);
    let walls = m["results"][2]["wall_thicknesses_mm"].as_array().unwrap();
    assert_eq!(walls.len(), 2);
    assert!((walls[0].as_f64().unwrap() - 27.0).abs() < 1e-3);

    let r = s.tool(
        "v3d_export",
        json!({"source": PLATE, "format": "stl", "file_name": "plate", "resolution": 1.0}),
    );
    assert_eq!(r["isError"], false, "{r}");
    let written = dir.join("plate.stl");
    let bytes = std::fs::read(&written).unwrap();
    assert_eq!(
        bytes.len(),
        84 + 50 * u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize
    );

    for bad in [
        "../escape.stl",
        "sub/dir.stl",
        "/tmp/abs.stl",
        "..",
        "x.glb",
    ] {
        let r = s.tool(
            "v3d_export",
            json!({"source": PLATE, "format": "stl", "file_name": bad}),
        );
        assert_eq!(r["isError"], true, "{bad} must be refused");
    }
    assert!(!dir.parent().unwrap().join("escape.stl").exists());

    let e = s.request("tools/call", json!({"name": "v3d_nope", "arguments": {}}));
    assert_eq!(e["error"]["code"], -32602);
    assert!(e["result"].is_null());
    assert!(list["result"].get("resultType").is_none());
    let e = s.request("does/not/exist", json!({}));
    assert_eq!(e["error"]["code"], -32601);

    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handshake_session_for_each_older_version() {
    let dir = std::env::temp_dir().join(format!("v3d-mcp-old-{}", std::process::id()));
    for version in ["2025-03-26", "2024-11-05"] {
        let mut s = Session::start(&dir);
        let init = s.request(
            "initialize",
            json!({"protocolVersion": version, "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}),
        );
        assert_eq!(init["result"]["protocolVersion"], version);
        assert!(init["result"]["serverInfo"].get("description").is_none());
        s.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        let r = s.tool("v3d_eval", json!({"source": PLATE, "resolution": 1.0}));
        assert_eq!(r["isError"], false);
    }
}

#[test]
fn session_2025_11_25() {
    let dir = std::env::temp_dir().join(format!("v3d-mcp-1125-{}", std::process::id()));
    let mut s = Session::start(&dir);
    let init = s.request(
        "initialize",
        json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}),
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
    assert!(!init["result"]["serverInfo"]["description"]
        .as_str()
        .unwrap()
        .is_empty());
    s.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let list = s.request("tools/list", json!({}));
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 4);

    // Bad input is a tool execution error the model can read, not a protocol error.
    for args in [
        json!({}),
        json!({"source": PLATE, "resolution": -1}),
        json!({"source": 5}),
    ] {
        let r = s.request("tools/call", json!({"name": "v3d_eval", "arguments": args}));
        assert!(r.get("error").is_none(), "{r}");
        assert_eq!(r["result"]["isError"], true);
    }
    let r = s.tool("v3d_eval", json!({"source": PLATE, "resolution": 1.0}));
    assert_eq!(r["isError"], false);
    let e = s.request("tools/call", json!({"name": "nope"}));
    assert_eq!(e["error"]["code"], -32602);
}

#[test]
fn stateless_session_2026_07_28_without_a_handshake() {
    let dir = std::env::temp_dir().join(format!("v3d-mcp-0728-{}", std::process::id()));
    let mut s = Session::start(&dir);

    let d = s.stateless("server/discover", json!({}));
    let r = &d["result"];
    assert_eq!(r["resultType"], "complete");
    assert_eq!(r["supportedVersions"], json!(["2026-07-28"]));
    assert!(r["capabilities"]["tools"].is_object());
    assert_eq!(r["cacheScope"], "public");
    assert!(r["ttlMs"].as_u64().unwrap() > 0);
    assert_eq!(
        r["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "v3dprinter"
    );

    let a = s.stateless("tools/list", json!({}));
    let b = s.stateless("tools/list", json!({}));
    assert_eq!(a["result"]["resultType"], "complete");
    assert_eq!(a["result"]["cacheScope"], "public");
    assert!(a["result"]["ttlMs"].is_u64());
    assert_eq!(a["result"]["tools"], b["result"]["tools"]);
    let names: Vec<&str> = a["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["v3d_eval", "v3d_export", "v3d_measure", "v3d_reference"]
    );

    let r = s.stateless(
        "tools/call",
        json!({"name": "v3d_eval", "arguments": {"source": PLATE, "resolution": 1.0}}),
    );
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(r["result"]["isError"], false);
    assert_eq!(r["result"]["content"][1]["type"], "image");

    let r = s.stateless(
        "tools/call",
        json!({"name": "v3d_eval", "arguments": {"source": "cylinder(radius=3, h=4)"}}),
    );
    assert_eq!(r["result"]["resultType"], "complete");
    assert_eq!(r["result"]["isError"], true);

    let e = s.stateless("tools/call", json!({"name": "v3d_nope"}));
    assert_eq!(e["error"]["code"], -32602);

    // The version in `_meta` is judged on every request.
    let mut bad = meta();
    bad["io.modelcontextprotocol/protocolVersion"] = json!("1900-01-01");
    let e = s.request("tools/list", json!({"_meta": bad}));
    assert_eq!(e["error"]["code"], -32022);
    assert_eq!(e["error"]["data"]["requested"], "1900-01-01");
    assert_eq!(e["error"]["data"]["supported"], json!(["2026-07-28"]));

    // Missing required metadata is malformed.
    let e = s.request("server/discover", json!({}));
    assert_eq!(e["error"]["code"], -32602);
    let e = s.request(
        "tools/list",
        json!({"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}}),
    );
    assert_eq!(e["error"]["code"], -32602);

    // `ping` was removed in this revision.
    let e = s.stateless("ping", json!({}));
    assert_eq!(e["error"]["code"], -32601);
}

#[test]
fn both_eras_share_one_process() {
    let dir = std::env::temp_dir().join(format!("v3d-mcp-mixed-{}", std::process::id()));
    let mut s = Session::start(&dir);
    let d = s.stateless("server/discover", json!({}));
    assert_eq!(d["result"]["resultType"], "complete");
    let init = s.request(
        "initialize",
        json!({"protocolVersion": "2026-07-28", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}),
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
    assert!(s.request("tools/list", json!({}))["result"]["tools"].is_array());
}

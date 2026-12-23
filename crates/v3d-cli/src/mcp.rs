//! Model Context Protocol server over stdio: newline-delimited JSON-RPC 2.0.

use crate::pipeline::{
    build, diagnostic_text, diagnostics_json, stats_json, BuildError, DEFAULT_DENSITY,
};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use v3d_core::{cross_section, export, ray_hits, vec3, Format, Vec3};
use v3d_render::{render_preview, RenderOptions};

/// Protocol versions this server can speak, newest first.
const SUPPORTED_VERSIONS: [&str; 5] = [
    "2026-07-28",
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

/// The stateless revision: no handshake, version and capabilities travel in every request's
/// `_meta`. Every older version in the list negotiates through `initialize` instead.
const STATELESS_VERSION: &str = "2026-07-28";

/// First revision whose `Implementation` may carry a `description`.
const DESCRIPTION_SINCE: &str = "2025-11-25";

const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const META_CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const META_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

/// Error codes the 2026-07-28 revision reserves.
const UNSUPPORTED_PROTOCOL_VERSION: i32 = -32022;

/// The tool list is fixed for the life of the binary, so clients may cache it for an hour.
const TTL_MS: u64 = 3_600_000;

const INSTRUCTIONS: &str = "Describe a part in the v3d language (call v3d_reference first), check it with v3d_eval, verify dimensions with v3d_measure, then write it with v3d_export. Units are millimetres, Z is up, parts sit on the plate at z = 0.";
const DESCRIPTION: &str = "Declarative 3D modeling for agents: signed distance fields meshed into printable, watertight STL, 3MF and GLB.";

pub struct Server {
    out_dir: PathBuf,
}

impl Server {
    pub fn new(out_dir: PathBuf) -> Server {
        Server { out_dir }
    }

    /// Handle one message; `None` for notifications, which get no reply.
    pub fn handle(&self, line: &str) -> Option<String> {
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => return Some(error(Value::Null, -32700, &format!("parse error: {e}"))),
        };
        let id = msg.get("id").cloned();
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            return id.map(|id| error(id, -32600, "invalid request: no method"));
        };
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let id = id?;
        let meta = params.get("_meta");
        let stateless =
            method == "server/discover" || meta.is_some_and(|m| m.get(META_VERSION).is_some());
        let outcome = if stateless {
            self.stateless(method, &params)
        } else {
            self.legacy(method, &params)
        };
        Some(match outcome {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}).to_string(),
            Err(e) => error_data(id, e.code, &e.message, e.data),
        })
    }

    /// Sessions that opened with `initialize` (2025-11-25 and older).
    fn legacy(&self, method: &str, params: &Value) -> Result<Value, RpcError> {
        match method {
            "initialize" => Ok(self.initialize(params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => self.call(params),
            _ => Err(RpcError::new(-32601, format!("method not found: {method}"))),
        }
    }

    /// Requests that carry their own version and capabilities (2026-07-28).
    fn stateless(&self, method: &str, params: &Value) -> Result<Value, RpcError> {
        let meta = params.get("_meta").unwrap_or(&Value::Null);
        let Some(version) = meta.get(META_VERSION).and_then(Value::as_str) else {
            return Err(RpcError::new(
                -32602,
                format!("`_meta.{META_VERSION}` is required"),
            ));
        };
        if !meta.get(META_CAPABILITIES).is_some_and(Value::is_object) {
            return Err(RpcError::new(
                -32602,
                format!("`_meta.{META_CAPABILITIES}` is required and must be an object"),
            ));
        }
        if version != STATELESS_VERSION {
            let mut e = RpcError::new(UNSUPPORTED_PROTOCOL_VERSION, "Unsupported protocol version");
            e.data = Some(json!({"supported": [STATELESS_VERSION], "requested": version}));
            return Err(e);
        }
        let mut result = match method {
            "server/discover" => json!({
                "supportedVersions": [STATELESS_VERSION],
                "capabilities": capabilities(),
                "instructions": INSTRUCTIONS,
                "ttlMs": TTL_MS,
                "cacheScope": "public",
            }),
            "tools/list" => json!({"tools": tools(), "ttlMs": TTL_MS, "cacheScope": "public"}),
            "tools/call" => self.call(params)?,
            _ => return Err(RpcError::new(-32601, format!("method not found: {method}"))),
        };
        result["resultType"] = json!("complete");
        result["_meta"] = json!({META_SERVER_INFO: server_info(true)});
        Ok(result)
    }

    fn initialize(&self, params: &Value) -> Value {
        let asked = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or("");
        // A client asking for the stateless revision here is offered the newest handshake one.
        let mut handshake = SUPPORTED_VERSIONS
            .iter()
            .filter(|v| **v != STATELESS_VERSION);
        let version = handshake
            .clone()
            .find(|v| **v == asked)
            .or_else(|| handshake.next())
            .expect("a handshake version exists");
        json!({
            "protocolVersion": version,
            "capabilities": capabilities(),
            "serverInfo": server_info(*version >= DESCRIPTION_SINCE),
            "instructions": INSTRUCTIONS
        })
    }

    fn call(&self, params: &Value) -> Result<Value, RpcError> {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return Err(RpcError::new(-32602, "`name` (the tool name) is required"));
        };
        let args = match params.get("arguments") {
            None | Some(Value::Null) => json!({}),
            Some(a) if a.is_object() => a.clone(),
            Some(_) => return Err(RpcError::new(-32602, "`arguments` must be an object")),
        };
        // Bad input is reported inside the result so the model can fix it; only a tool that
        // does not exist is a protocol error.
        let r = match name {
            "v3d_eval" => self.eval(&args),
            "v3d_export" => self.export(&args),
            "v3d_measure" => self.measure(&args),
            "v3d_reference" => Ok(vec![text(&v3d_lang::reference_markdown())]),
            _ => return Err(RpcError::new(-32602, format!("unknown tool `{name}`"))),
        };
        Ok(match r {
            Ok(content) => json!({"content": content, "isError": false}),
            Err(msg) => json!({"content": [text(&msg)], "isError": true}),
        })
    }

    fn eval(&self, args: &Value) -> Result<Vec<Value>, String> {
        let src = source(args)?;
        let cell = number(args, "resolution")?;
        let built = build(src, cell, DEFAULT_DENSITY).map_err(|e| failure(src, e))?;
        let img = render_preview(
            &built.sdf,
            &RenderOptions {
                size: 1024,
                bbox: Some(built.stats.bbox),
            },
        );
        let png = img.encode_png().map_err(|e| e.to_string())?;
        Ok(vec![
            text(
                &serde_json::to_string_pretty(&stats_json(&built, DEFAULT_DENSITY)).expect("json"),
            ),
            json!({"type": "image", "data": base64(&png), "mimeType": "image/png"}),
        ])
    }

    fn export(&self, args: &Value) -> Result<Vec<Value>, String> {
        let src = source(args)?;
        let cell = number(args, "resolution")?;
        let format = match args.get("format").and_then(Value::as_str) {
            Some("stl") => Format::StlBinary,
            Some("stl_ascii") => Format::StlAscii,
            Some("3mf") => Format::ThreeMf,
            Some("glb") => Format::Glb,
            _ => return Err("`format` must be one of stl, stl_ascii, 3mf, glb".into()),
        };
        let file = args
            .get("file_name")
            .and_then(Value::as_str)
            .ok_or("`file_name` is required")?;
        let path = safe_path(&self.out_dir, file, format)?;
        let built = build(src, cell, DEFAULT_DENSITY).map_err(|e| failure(src, e))?;
        let bytes = export(&built.mesh, format).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&self.out_dir)
            .map_err(|e| format!("cannot create the output directory: {e}"))?;
        std::fs::write(&path, &bytes)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        Ok(vec![text(&format!(
            "wrote {} ({} bytes, {} triangles, watertight)",
            path.display(),
            bytes.len(),
            built.stats.triangles
        ))])
    }

    fn measure(&self, args: &Value) -> Result<Vec<Value>, String> {
        let src = source(args)?;
        let cell = number(args, "resolution")?;
        let sdf = v3d_lang::compile(src)
            .map_err(|e| failure(src, BuildError::Diagnostics(e)))?
            .sdf;
        let queries = args
            .get("queries")
            .and_then(Value::as_array)
            .ok_or("`queries` must be a list")?;
        let mut results = Vec::new();
        for (i, q) in queries.iter().enumerate() {
            let kind = q.get("type").and_then(Value::as_str).unwrap_or("");
            let r = match kind {
                "cross_section" => {
                    let z = q
                        .get("z")
                        .and_then(Value::as_f64)
                        .ok_or(format!("query {i}: `z` is required"))?;
                    let s = cross_section(&sdf, z, cell);
                    let loops: Vec<Value> = s
                        .loops
                        .iter()
                        .map(|l| {
                            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
                            for p in l {
                                for k in 0..2 {
                                    lo[k] = lo[k].min(p[k]);
                                    hi[k] = hi[k].max(p[k]);
                                }
                            }
                            json!({"points": l.len(), "min": lo, "max": hi})
                        })
                        .collect();
                    json!({"type": kind, "z": z, "area_mm2": s.area, "loops": loops})
                }
                "ray" => {
                    let origin = vector(q, "origin", i)?;
                    let dir = vector(q, "direction", i)?;
                    if dir == Vec3::ZERO {
                        return Err(format!("query {i}: `direction` must not be zero"));
                    }
                    let max = q
                        .get("max_distance")
                        .and_then(Value::as_f64)
                        .unwrap_or(1000.0);
                    let unit = dir.normalized();
                    let hits = ray_hits(&sdf, origin, dir, max);
                    let list: Vec<Value> = hits
                        .iter()
                        .map(|h| {
                            let p = origin + unit * h.distance;
                            json!({"distance": h.distance, "entering": h.entering, "point": [p.x, p.y, p.z]})
                        })
                        .collect();
                    // material between an entry and the next exit
                    let walls: Vec<f64> = hits
                        .windows(2)
                        .filter(|w| w[0].entering && !w[1].entering)
                        .map(|w| w[1].distance - w[0].distance)
                        .collect();
                    json!({"type": kind, "hits": list, "wall_thicknesses_mm": walls})
                }
                other => {
                    return Err(format!(
                        "query {i}: unknown type `{other}`, use cross_section or ray"
                    ))
                }
            };
            results.push(r);
        }
        Ok(vec![text(
            &serde_json::to_string_pretty(&json!({"results": results})).expect("json"),
        )])
    }
}

fn source(args: &Value) -> Result<&str, String> {
    args.get("source")
        .and_then(Value::as_str)
        .ok_or_else(|| "`source` (the part text) is required".to_string())
}

fn number(args: &Value, key: &str) -> Result<Option<f64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|n| *n > 0.0 && n.is_finite())
            .map(Some)
            .ok_or_else(|| format!("`{key}` must be a positive number")),
    }
}

fn vector(q: &Value, key: &str, i: usize) -> Result<Vec3, String> {
    let a = q
        .get(key)
        .and_then(Value::as_array)
        .filter(|a| a.len() == 3);
    let n = a.and_then(|a| a.iter().map(Value::as_f64).collect::<Option<Vec<_>>>());
    n.map(|n| vec3(n[0], n[1], n[2]))
        .ok_or(format!("query {i}: `{key}` must be [x, y, z]"))
}

fn failure(src: &str, e: BuildError) -> String {
    match e {
        BuildError::Diagnostics(ds) => format!(
            "{}\n{}",
            ds.iter()
                .map(|d| diagnostic_text("part.v3d", src, d))
                .collect::<Vec<_>>()
                .join("\n"),
            diagnostics_json(&ds)
        ),
        BuildError::Mesh(m) => m,
    }
}

/// A file name inside the output directory: a plain name with the extension of the format.
/// Anything with a separator, a parent reference or a drive prefix is refused.
fn safe_path(out_dir: &Path, file: &str, format: Format) -> Result<PathBuf, String> {
    let bad = file.is_empty()
        || file.starts_with('.')
        || file.contains(['/', '\\', ':', '\0'])
        || file.contains("..");
    if bad {
        return Err(format!(
            "`{file}` is not allowed: use a plain file name without folders or `..`"
        ));
    }
    let want = format.extension();
    let name = match file.rsplit_once('.') {
        Some((_, ext)) if ext.eq_ignore_ascii_case(want) => file.to_string(),
        Some((_, ext)) if Format::from_extension(ext).is_some() => {
            return Err(format!(
                "`{file}` has the wrong extension for this format, use .{want}"
            ));
        }
        _ => format!("{file}.{want}"),
    };
    let path = out_dir.join(name);
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        return Err("refusing to write through a symbolic link".into());
    }
    Ok(path)
}

fn text(s: &str) -> Value {
    json!({"type": "text", "text": s})
}

struct RpcError {
    code: i32,
    message: String,
    data: Option<Value>,
}

impl RpcError {
    fn new(code: i32, message: impl Into<String>) -> RpcError {
        RpcError {
            code,
            message: message.into(),
            data: None,
        }
    }
}

fn error(id: Value, code: i32, message: &str) -> String {
    error_data(id, code, message, None)
}

fn error_data(id: Value, code: i32, message: &str, data: Option<Value>) -> String {
    let mut e = json!({"code": code, "message": message});
    if let Some(d) = data {
        e["data"] = d;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": e}).to_string()
}

fn capabilities() -> Value {
    json!({"tools": {"listChanged": false}})
}

fn server_info(with_description: bool) -> Value {
    let mut info = json!({"name": "v3dprinter", "version": env!("CARGO_PKG_VERSION")});
    if with_description {
        info["description"] = json!(DESCRIPTION);
    }
    info
}

pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        out.push(A[(n >> 18) as usize & 63] as char);
        out.push(A[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            A[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            A[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn tools() -> Value {
    let source = json!({"type": "string", "description": "The part in the v3d language"});
    let resolution =
        json!({"type": "number", "description": "Cell size in mm; smaller is finer and slower"});
    json!([
        {
            "name": "v3d_eval",
            "title": "Evaluate a part",
            "annotations": {"readOnlyHint": true},
            "description": "Compile a part. Returns diagnostics with line and column, or statistics (bounding box, volume, mass, triangles, watertight) and a four-view preview image.",
            "inputSchema": {"type": "object", "properties": {"source": source, "resolution": resolution}, "required": ["source"]}
        },
        {
            "name": "v3d_export",
            "title": "Export a part to a file",
            "annotations": {"readOnlyHint": false, "destructiveHint": false},
            "description": "Write the part as STL, 3MF or GLB into the server's output directory. The mesh is refused unless it is a closed 2-manifold.",
            "inputSchema": {"type": "object", "properties": {
                "source": source,
                "format": {"type": "string", "enum": ["stl", "stl_ascii", "3mf", "glb"]},
                "file_name": {"type": "string", "description": "Plain file name, no folders; the extension is added if missing"},
                "resolution": resolution
            }, "required": ["source", "format", "file_name"]}
        },
        {
            "name": "v3d_measure",
            "title": "Measure a part",
            "annotations": {"readOnlyHint": true},
            "description": "Check dimensions: planar cross-sections (area and loops at height z) and ray probes (hit distances and wall thicknesses along a ray).",
            "inputSchema": {"type": "object", "properties": {
                "source": source,
                "queries": {"type": "array", "items": {"type": "object", "properties": {
                    "type": {"type": "string", "enum": ["cross_section", "ray"]},
                    "z": {"type": "number"},
                    "origin": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
                    "direction": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
                    "max_distance": {"type": "number"}
                }, "required": ["type"]}},
                "resolution": resolution
            }, "required": ["source", "queries"]}
        },
        {
            "name": "v3d_reference",
            "title": "Language reference",
            "annotations": {"readOnlyHint": true},
            "description": "The v3d language reference: syntax, conventions and every builtin with arguments and an example.",
            "inputSchema": {"type": "object", "additionalProperties": false}
        }
    ])
}

/// Serve until the input closes.
pub fn run_stdio(out_dir: PathBuf) -> std::io::Result<()> {
    let server = Server::new(out_dir);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = server.handle(&line) {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn paths_cannot_leave_the_output_directory() {
        let d = Path::new("/out");
        for bad in [
            "../x.stl",
            "a/b.stl",
            "/etc/passwd",
            "..",
            ".hidden.stl",
            "a\\b.stl",
            "c:x.stl",
            "",
            "x..stl",
        ] {
            assert!(safe_path(d, bad, Format::StlBinary).is_err(), "{bad}");
        }
        assert_eq!(
            safe_path(d, "part", Format::ThreeMf).unwrap(),
            Path::new("/out/part.3mf")
        );
        assert_eq!(
            safe_path(d, "part.STL", Format::StlBinary).unwrap(),
            Path::new("/out/part.STL")
        );
        assert!(safe_path(d, "part.glb", Format::StlBinary).is_err());
    }

    #[test]
    fn notifications_get_no_reply_and_unknown_methods_error() {
        let s = Server::new(PathBuf::from("/nonexistent"));
        assert!(s
            .handle(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());
        let r: Value = serde_json::from_str(
            &s.handle(r#"{"jsonrpc":"2.0","id":3,"method":"nope"}"#)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(r["error"]["code"], -32601);
        let r: Value = serde_json::from_str(&s.handle("{not json").unwrap()).unwrap();
        assert_eq!(r["error"]["code"], -32700);
    }

    #[test]
    fn initialize_negotiates_the_version() {
        let s = Server::new(PathBuf::from("/x"));
        let ask = |v: &str| -> Value {
            let m = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":v}});
            serde_json::from_str(&s.handle(&m.to_string()).unwrap()).unwrap()
        };
        assert_eq!(ask("2025-03-26")["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(ask("2025-11-25")["result"]["protocolVersion"], "2025-11-25");
        for odd in ["1999-01-01", STATELESS_VERSION] {
            assert_eq!(ask(odd)["result"]["protocolVersion"], "2025-11-25", "{odd}");
        }
    }

    #[test]
    fn every_listed_version_is_newest_first_and_unique() {
        let mut sorted = SUPPORTED_VERSIONS.to_vec();
        sorted.sort_unstable_by(|a, b| b.cmp(a));
        assert_eq!(sorted, SUPPORTED_VERSIONS);
        sorted.dedup();
        assert_eq!(sorted.len(), SUPPORTED_VERSIONS.len());
    }

    #[test]
    fn tool_names_follow_the_naming_guidance_and_order_is_stable() {
        let a = tools();
        assert_eq!(a, tools());
        for t in a.as_array().unwrap() {
            let n = t["name"].as_str().unwrap();
            assert!((1..=128).contains(&n.len()));
            assert!(n
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)));
        }
    }
}

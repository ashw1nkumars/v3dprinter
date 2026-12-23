//! The `v3d` command line tool as a library, so the commands can be tested.

pub mod args;
pub mod mcp;
pub mod pipeline;

use pipeline::{
    build, diagnostic_text, diagnostics_json, stats_json, stats_text, BuildError, DEFAULT_DENSITY,
};
use std::io::Read;
use v3d_core::{export, Format};
use v3d_render::{render_preview, RenderOptions};

pub const USAGE: &str = "v3d - a 3D modeling engine for coding agents

usage:
  v3d eval <part.v3d> [--json] [--resolution MM] [--density G_CM3]
  v3d check <part.v3d> [--json]
  v3d render <part.v3d> -o preview.png [--size PIXELS] [--resolution MM]
  v3d export <part.v3d> -o part.stl|part.3mf|part.glb [--resolution MM] [--ascii]
  v3d mcp [--out-dir DIR]     MCP server on stdin and stdout (default out dir ./v3d-out)

Use `-` instead of a file name to read the part from standard input.
Units are millimetres and Z is up. The language reference is in docs/LANGUAGE.md.";

/// What a command produced: text for stdout, text for stderr, and the exit code.
pub struct Outcome {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

impl Outcome {
    fn ok(stdout: String) -> Outcome {
        Outcome {
            stdout,
            stderr: String::new(),
            code: 0,
        }
    }
    fn fail(stderr: String) -> Outcome {
        Outcome {
            stdout: String::new(),
            stderr,
            code: 1,
        }
    }
    fn usage(msg: &str) -> Outcome {
        Outcome {
            stdout: String::new(),
            stderr: format!("{msg}\n\n{USAGE}\n"),
            code: 2,
        }
    }
}

fn read_source(path: &str) -> Result<String, String> {
    if path == "-" {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| format!("could not read standard input: {e}"))?;
        Ok(s)
    } else {
        std::fs::read_to_string(path).map_err(|e| format!("could not read {path}: {e}"))
    }
}

fn describe_failure(name: &str, src: &str, e: BuildError, json: bool) -> Outcome {
    match e {
        BuildError::Diagnostics(ds) if json => Outcome {
            stdout: format!("{}\n", diagnostics_json(&ds)),
            stderr: String::new(),
            code: 1,
        },
        BuildError::Diagnostics(ds) => Outcome::fail(
            ds.iter()
                .map(|d| diagnostic_text(name, src, d))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        BuildError::Mesh(m) => Outcome::fail(format!("{name}: {m}\n")),
    }
}

pub fn run(argv: &[String]) -> Outcome {
    let Some(cmd) = argv.first() else {
        return Outcome::usage("no command given");
    };
    let rest = &argv[1..];
    match cmd.as_str() {
        "--version" | "-V" => Outcome::ok(format!("v3d {}\n", env!("CARGO_PKG_VERSION"))),
        "--help" | "-h" | "help" => Outcome::ok(format!("{USAGE}\n")),
        "eval" => eval(rest),
        "check" => check(rest),
        "render" => render(rest),
        "export" => export_cmd(rest),
        "mcp" => mcp_cmd(rest),
        other => Outcome::usage(&format!("unknown command `{other}`")),
    }
}

fn input(p: &args::Parsed) -> Result<(String, String), Outcome> {
    match p.positional.as_slice() {
        [path] => read_source(path)
            .map(|s| (path.clone(), s))
            .map_err(Outcome::fail),
        _ => Err(Outcome::usage("expected exactly one part file")),
    }
}

fn eval(rest: &[String]) -> Outcome {
    let p = match args::parse(rest, &["resolution", "density"], &["json"]) {
        Ok(p) => p,
        Err(e) => return Outcome::usage(&e),
    };
    let (cell, density) = match (p.number("resolution"), p.number("density")) {
        (Ok(c), Ok(d)) => (c, d.unwrap_or(DEFAULT_DENSITY)),
        (Err(e), _) | (_, Err(e)) => return Outcome::usage(&e),
    };
    let (name, src) = match input(&p) {
        Ok(x) => x,
        Err(o) => return o,
    };
    match build(&src, cell, density) {
        Ok(b) => {
            let text = if p.flag("json") {
                format!(
                    "{}\n",
                    serde_json::to_string_pretty(&stats_json(&b, density)).expect("json")
                )
            } else {
                stats_text(&b, density)
            };
            Outcome {
                stdout: text,
                stderr: String::new(),
                code: i32::from(!b.validation.is_valid()),
            }
        }
        Err(e) => describe_failure(&name, &src, e, p.flag("json")),
    }
}

fn check(rest: &[String]) -> Outcome {
    let p = match args::parse(rest, &[], &["json"]) {
        Ok(p) => p,
        Err(e) => return Outcome::usage(&e),
    };
    let (name, src) = match input(&p) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let ds = v3d_lang::check(&src);
    if ds.is_empty() {
        return Outcome::ok(if p.flag("json") {
            "[]\n".into()
        } else {
            format!("{name}: ok\n")
        });
    }
    describe_failure(&name, &src, BuildError::Diagnostics(ds), p.flag("json"))
}

fn render(rest: &[String]) -> Outcome {
    let p = match args::parse(rest, &["out", "size", "resolution"], &[]) {
        Ok(p) => p,
        Err(e) => return Outcome::usage(&e),
    };
    let (Some(out), cell, size) = (p.value("out"), p.number("resolution"), p.number("size")) else {
        return Outcome::usage("render needs -o <file.png>");
    };
    let (cell, size) = match (cell, size) {
        (Ok(c), Ok(s)) => (c, s.map_or(1024, |s| s as u32)),
        (Err(e), _) | (_, Err(e)) => return Outcome::usage(&e),
    };
    let (name, src) = match input(&p) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let built = match build(&src, cell, DEFAULT_DENSITY) {
        Ok(b) => b,
        Err(e) => return describe_failure(&name, &src, e, false),
    };
    let img = render_preview(
        &built.sdf,
        &RenderOptions {
            size,
            bbox: Some(built.stats.bbox),
        },
    );
    match img
        .encode_png()
        .map_err(|e| e.to_string())
        .and_then(|b| std::fs::write(out, b).map_err(|e| e.to_string()))
    {
        Ok(()) => Outcome::ok(format!("wrote {out} ({}x{})\n", img.width, img.height)),
        Err(e) => Outcome::fail(format!("could not write {out}: {e}\n")),
    }
}

fn export_cmd(rest: &[String]) -> Outcome {
    let p = match args::parse(rest, &["out", "resolution"], &["ascii"]) {
        Ok(p) => p,
        Err(e) => return Outcome::usage(&e),
    };
    let Some(out) = p.value("out") else {
        return Outcome::usage("export needs -o <file.stl|file.3mf|file.glb>");
    };
    let cell = match p.number("resolution") {
        Ok(c) => c,
        Err(e) => return Outcome::usage(&e),
    };
    let ext = out.rsplit_once('.').map_or("", |(_, e)| e);
    let Some(mut format) = Format::from_extension(ext) else {
        return Outcome::usage(&format!(
            "cannot tell the format from `{out}`: use .stl, .3mf or .glb"
        ));
    };
    if p.flag("ascii") {
        if format != Format::StlBinary {
            return Outcome::usage("--ascii only applies to .stl files");
        }
        format = Format::StlAscii;
    }
    let (name, src) = match input(&p) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let built = match build(&src, cell, DEFAULT_DENSITY) {
        Ok(b) => b,
        Err(e) => return describe_failure(&name, &src, e, false),
    };
    match export(&built.mesh, format) {
        Ok(bytes) => match std::fs::write(out, &bytes) {
            Ok(()) => Outcome::ok(format!(
                "wrote {out} ({} bytes, {} triangles)\n",
                bytes.len(),
                built.stats.triangles
            )),
            Err(e) => Outcome::fail(format!("could not write {out}: {e}\n")),
        },
        Err(e) => Outcome::fail(format!("{name}: {e}\n")),
    }
}

fn mcp_cmd(rest: &[String]) -> Outcome {
    let p = match args::parse(rest, &["out-dir"], &[]) {
        Ok(p) => p,
        Err(e) => return Outcome::usage(&e),
    };
    let dir = std::path::PathBuf::from(p.value("out-dir").unwrap_or("./v3d-out"));
    match mcp::run_stdio(dir) {
        Ok(()) => Outcome::ok(String::new()),
        Err(e) => Outcome::fail(format!("mcp server stopped: {e}\n")),
    }
}

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

fn v3d(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_v3d"))
        .args(args)
        .output()
        .unwrap()
}

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("v3d-cli-test-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(dir: &std::path::Path, name: &str, text: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.to_string_lossy().into_owned()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

const PLATE: &str = "let plate = box(60, 40, 5)\nplate - cylinder(d=6, h=20)\n";

#[test]
fn eval_prints_stats_as_text_and_json() {
    let dir = temp_dir("eval");
    let part = write(&dir, "plate.v3d", PLATE);
    let out = v3d(&["eval", &part, "--resolution", "0.5"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let t = text(&out.stdout);
    assert!(
        t.contains("bounding box   60.0") && t.contains("watertight     yes"),
        "{t}"
    );

    let out = v3d(&["eval", &part, "--json", "--resolution", "0.5"]);
    let j: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(j["watertight"], true);
    assert_eq!(j["euler_characteristic"], 0);
    let v = j["volume_mm3"].as_f64().unwrap();
    assert!(
        (v - (60.0 * 40.0 * 5.0 - std::f64::consts::PI * 9.0 * 5.0)).abs() < 80.0,
        "{v}"
    );
    let size = j["bbox"]["size"].as_array().unwrap();
    assert!((size[0].as_f64().unwrap() - 60.0).abs() < 0.2);
}

#[test]
fn check_reports_diagnostics_with_position_and_exit_code() {
    let dir = temp_dir("check");
    let bad = write(&dir, "bad.v3d", "let a = 1\ncylinder(radius=4, h=10)\n");
    let out = v3d(&["check", &bad]);
    assert_eq!(out.status.code(), Some(1));
    let e = text(&out.stderr);
    assert!(
        e.contains("bad.v3d:2:10: error: unknown argument `radius` for cylinder"),
        "{e}"
    );
    assert!(e.contains("hint: did you mean `r` or `d`?"));

    let out = v3d(&["check", &bad, "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let j: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(j[0]["line"], 2);
    assert_eq!(j[0]["column"], 10);
    assert_eq!(j[0]["hint"], "did you mean `r` or `d`?");

    let good = write(&dir, "good.v3d", PLATE);
    let out = v3d(&["check", &good]);
    assert!(out.status.success() && text(&out.stdout).contains("ok"));
}

#[test]
fn render_writes_a_png() {
    let dir = temp_dir("render");
    let part = write(&dir, "p.v3d", PLATE);
    let png = dir.join("p.png");
    let out = v3d(&[
        "render",
        &part,
        "-o",
        png.to_str().unwrap(),
        "--size",
        "256",
        "--resolution",
        "1",
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let bytes = std::fs::read(&png).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 256);
}

#[test]
fn export_writes_every_format_and_reads_back() {
    let dir = temp_dir("export");
    let part = write(&dir, "p.v3d", PLATE);
    for ext in ["stl", "3mf", "glb"] {
        let path = dir.join(format!("p.{ext}"));
        let out = v3d(&[
            "export",
            &part,
            "-o",
            path.to_str().unwrap(),
            "--resolution",
            "1",
        ]);
        assert!(out.status.success(), "{ext}: {}", text(&out.stderr));
        let bytes = std::fs::read(&path).unwrap();
        match ext {
            "stl" => assert_eq!(
                bytes.len(),
                84 + 50 * u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize
            ),
            "3mf" => assert_eq!(&bytes[..2], b"PK"),
            _ => assert_eq!(&bytes[..4], b"glTF"),
        }
    }
    let ascii = dir.join("a.stl");
    let out = v3d(&[
        "export",
        &part,
        "-o",
        ascii.to_str().unwrap(),
        "--resolution",
        "1",
        "--ascii",
    ]);
    assert!(out.status.success());
    assert!(std::fs::read_to_string(&ascii)
        .unwrap()
        .starts_with("solid"));
}

#[test]
fn bad_input_and_usage_errors_have_distinct_exit_codes() {
    let dir = temp_dir("errors");
    let empty = write(&dir, "e.v3d", "box(5) & (box(5) |> at(50))");
    let out = v3d(&["eval", &empty]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("empty"));

    assert_eq!(v3d(&[]).status.code(), Some(2));
    assert_eq!(v3d(&["frobnicate"]).status.code(), Some(2));
    assert_eq!(v3d(&["export", &empty]).status.code(), Some(2));
    let part = write(&dir, "p.v3d", PLATE);
    let out = v3d(&["export", &part, "-o", "x.obj"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("use .stl, .3mf or .glb"));
    assert_eq!(v3d(&["eval", "/no/such/file.v3d"]).status.code(), Some(1));
    assert!(text(&v3d(&["--version"]).stdout).starts_with("v3d 0."));
}

#[test]
fn standard_input_is_accepted() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_v3d"))
        .args(["check", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"sphere(r=3)")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
}

//! The round-trip script against a tiny local stub server, never the real kingen-aero.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::Command;
use std::sync::mpsc;

/// Serve one request, reply with `status`, and send the raw request back over the channel.
fn stub(status: &'static str) -> (String, mpsc::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 65536];
        loop {
            let n = conn.read(&mut chunk).unwrap();
            buf.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&buf);
            if let Some(head_end) = text.find("\r\n\r\n") {
                let len = text[..head_end]
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if buf.len() >= head_end + 4 + len {
                    break;
                }
            }
            if n == 0 {
                break;
            }
        }
        let body = "{\"stub\":true}";
        let _ = write!(conn, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        tx.send(buf).unwrap();
    });
    (url, rx)
}

fn run(url: &str) -> std::process::Output {
    Command::new("bash")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/kingen_roundtrip.sh"
        ))
        .env("KINGEN_URL", url)
        .env("V3D", env!("CARGO_BIN_EXE_v3d"))
        .output()
        .unwrap()
}

#[test]
fn uploads_the_exported_stl_as_a_multipart_file() {
    let (url, rx) = stub("200 OK");
    let out = run(&url);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("HTTP 200"));
    let req = rx.recv().unwrap();
    let text = String::from_utf8_lossy(&req);
    assert!(
        text.starts_with("POST /api/designs/upload "),
        "{}",
        text.lines().next().unwrap()
    );
    assert!(text.contains("multipart/form-data"));
    assert!(text.contains("name=\"file\"; filename=\"quad-frame.stl\""));
    // the body is a binary STL: the 80 byte header carries our tag
    assert!(req.windows(21).any(|w| w == b"v3dprinter binary STL"));
}

#[test]
fn a_rejected_upload_fails_and_shows_the_status() {
    let (url, _rx) = stub("500 Internal Server Error");
    let out = run(&url);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("HTTP 500"));
}

#[test]
fn an_unreachable_server_is_reported_without_starting_anything() {
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", free.local_addr().unwrap());
    drop(free);
    let out = run(&url);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("not reachable"));
}

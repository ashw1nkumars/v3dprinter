use std::process::ExitCode;

const USAGE: &str = "v3d - a 3D modeling engine for coding agents\n\nusage: v3d <command>\n\ncommands will land with the language and mesher; run `v3d --version` for now";

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("--version") | Some("-V") => {
            println!("v3d {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

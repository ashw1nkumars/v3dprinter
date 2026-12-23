use std::path::PathBuf;

fn docs_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/LANGUAGE.md")
}

#[test]
fn language_md_matches_the_builtin_table() {
    let want = v3d_lang::reference_markdown();
    let path = docs_path();
    if std::env::var("UPDATE_DOCS").is_ok() {
        std::fs::write(&path, &want).unwrap();
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        have == want,
        "docs/LANGUAGE.md is stale: regenerate it with `UPDATE_DOCS=1 cargo test -p v3d-lang --test docs`"
    );
}

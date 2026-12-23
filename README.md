# v3dprinter

A small, fast 3D modeling engine for coding agents.

An agent (or a person) describes a part in a tiny declarative language. v3dprinter builds it as a
signed distance field, turns it into a watertight triangle mesh that is checked to be a closed,
oriented 2-manifold, renders preview images the agent can look at, and exports STL, 3MF or GLB.
It ships as one Rust binary (`v3d`) with a CLI and an MCP server, plus a WASM build that powers a
browser editor.

Status: under construction. This README grows with each milestone.

## Layout

| Crate | Role |
|---|---|
| `v3d-core` | math, SDF node graph, mesher, mesh validator, measurements, exporters |
| `v3d-lang` | lexer, parser and evaluator from source text to an SDF graph, diagnostics |
| `v3d-render` | CPU preview renderer writing PNG |
| `v3d-cli` | the `v3d` binary |

Units are millimetres and Z is up.

## Development

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## License

MIT

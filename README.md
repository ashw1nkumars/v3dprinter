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

## Command line

```
v3d eval part.v3d [--json]            stats: size, volume, mass, triangles, watertight
v3d check part.v3d [--json]           diagnostics only, exit code 1 on errors
v3d render part.v3d -o preview.png    four-view preview image
v3d export part.v3d -o part.stl       also .3mf and .glb; --ascii for ASCII STL
v3d mcp --out-dir ./v3d-out           MCP server on stdin and stdout
```

The language is described in [docs/LANGUAGE.md](docs/LANGUAGE.md).

## MCP server (Claude Code and other agents)

`v3d mcp` speaks the Model Context Protocol over stdio (newline-delimited JSON-RPC 2.0).
Build the binary and register it:

```
cargo build --release -p v3d-cli
claude mcp add v3dprinter -- /path/to/target/release/v3d mcp --out-dir ~/v3d-out
```

Tools:

| Tool | What it does |
|---|---|
| `v3d_eval` | source in; diagnostics with line, column and hint, or statistics and a four-view preview image |
| `v3d_export` | writes STL, ASCII STL, 3MF or GLB into the output directory fixed at start; file names with folders or `..` are rejected |
| `v3d_measure` | cross-section area and loops at a height, and ray probes returning hit distances and wall thicknesses |
| `v3d_reference` | the language reference |

The server offers protocol versions 2025-06-18, 2025-03-26 and 2024-11-05 and echoes the one the
client asks for.

## Browser editor

![The slicer view cutting a knob at 4.4 mm](docs/img/web-slicer-desktop.png)

A Vite and TypeScript app in `web/` runs the same Rust code as WebAssembly in a worker: the source is
compiled and meshed on every edit (debounced, with a busy state), and the preview mesh is shown with
three.js. The signature feature is the slicer view: drag the layer slider, or press play, to cut the part
at a height. Everything above the cut fades to a ghost, the cut face is outlined in the accent colour,
and play prints the part layer by layer in 0.2 mm steps (with reduced motion enabled it stays a still
at full height and the slider remains available). STL, 3MF and GLB downloads re-mesh the part at full
resolution (the live preview uses 112 cells along the longest side).

```
cd web
npm ci
npm run wasm      # needs the wasm32-unknown-unknown target and wasm-bindgen-cli 0.2.130
npm run dev       # http://localhost:5181
npm test          # vitest
npm run build
```

<img src="docs/img/web-slicer-mobile.png" alt="The same view on a phone" width="240">

## Development

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## License

MIT

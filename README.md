# v3dprinter

A small, fast 3D modeling engine for coding agents.

<p align="center"><img src="docs/identity/reel.svg" alt="v3dprinter identity reel" width="100%"></p>

Identity reel, also as MP4 at [1920x1080](docs/identity/reel.mp4) and [2560x1440](docs/identity/reel-2560.mp4).

An agent (or a person) describes a part in a tiny declarative language. v3dprinter builds it as a
signed distance field, turns it into a watertight triangle mesh that is checked to be a closed,
oriented 2-manifold, renders preview images the agent can look at, and exports STL, 3MF or GLB.
It ships as one Rust binary (`v3d`) with a CLI and an MCP server, plus a WASM build that powers a
browser editor.

![Four-view preview of the knob example, rendered by v3d](docs/img/preview-knob.png)

![The browser editor cutting the same knob in its slicer view](docs/img/web-slicer-desktop.png)

## The problem

Coding agents are good at text and bad at geometry they cannot see. Mesh-based CAD scripting makes
them fight with boolean failures, flipped normals and files that slice badly, and gives no feedback
until a human opens the result. v3dprinter closes that loop:

- the description is a few lines of text with explicit names, units and error messages that carry a
  line, a column and a hint, so a wrong argument is fixed in one round trip;
- the geometry is a signed distance field, so booleans, blends, shells and offsets never fail;
- every mesh that leaves the program has been checked as a closed, consistently oriented
  2-manifold, also after merging vertices at equal positions the way a slicer does;
- the agent can look (a four-view preview image) and measure (cross-sections, wall thickness along a
  ray) before it writes the file.

## How it works

```mermaid
flowchart LR
  A[".v3d source"] --> B["lexer, parser, evaluator"]
  B --> C["SDF node graph<br/>point and interval evaluation"]
  C --> D["octree walk<br/>prune empty cells"]
  D --> E["dual contouring<br/>one vertex per surface patch"]
  E --> F["validator<br/>closed, manifold, oriented, welded"]
  F --> G["STL, 3MF, GLB"]
  C --> H["sphere tracer<br/>four-view PNG"]
  C --> I["cross-sections, ray probes"]
```

**Signed distance fields.** Every node of a part is a function from a point to a signed distance
(negative inside). Primitives have exact distances; union, difference and intersection are `min`
and `max` (or a polynomial smooth version with a blend radius); `shell`, `offset`, transforms and
patterns wrap their child. Every node is 1-Lipschitz, which the rest of the engine relies on.

**Interval evaluation.** Each node can also bound its value over a whole box. The mesher asks this
for every octree cell and skips cells that provably do not contain the surface, so the cost follows
the surface area, not the volume. A property test checks the bound against sampled points for
random CSG trees.

**Manifold dual contouring.** For the cells that remain, the mesher finds sign changes on cell edges,
root-finds each crossing, takes the normal from the field gradient and places a vertex by solving a
small quadratic error function (eigen-decomposition in f64, with the mass point as the fallback for
directions the data does not constrain), so box corners come out sharp. Plain dual contouring uses
one vertex per cell, which fuses pinched configurations into non-manifold geometry. Here the
crossing edges of a cell are linked into loops by a rule that only looks at each cell face, so two
neighbours always agree, and every loop gets its own vertex:

```
cell with two opposite corners inside         one vertex per loop

   o-------+                                     v1 (a triangle of crossings
  /|      /|    inside corner cut off on          around the first corner)
 +-------+ |    its own on every face           v2 (a second, separate loop)
 | o-----|-+
 |/      |/     => two patches, two vertices, not one fused vertex
 +-------+
```

Where two neighbouring cells would each fuse the two segments of one ambiguous face (which makes a
doubled edge) the face is resolved the other way in both cells. The grid is offset by a small
irrational fraction of a cell so grid points never sit exactly on round-coordinate faces, and
vertices of one cell are kept apart so no two ever share a position. A shifted-grid retry remains
as a safety net.

**Validation.** Closed (every edge has two faces), edge-manifold, vertex-manifold (the faces around
a vertex form one fan), consistent orientation, positive volume, Euler characteristic, and the same
checks again on the mesh with equal-position vertices merged. Shells are counted and sealed
internal cavities are reported as warnings. `v3d export` and the MCP export tool refuse a mesh that
fails.

## Language tour

```
# 60 x 40 mounting plate with four holes and a boss
let plate = box(60, 40, 5, r=2)
let hole  = cylinder(d=3.4, h=20)
let boss  = cylinder(d=12, h=12)

plate + boss
  - hole |> grid(nx=2, ny=2, dx=50, dy=30)
  - cylinder(d=6, h=30)
```

`let` names a value, `+ - &` join, cut and intersect solids, `x |> f(args)` calls `f` with `x` as
its first argument, arguments can be positional or named, and `union(a, b, r=2)` blends. Primitives
sit on the build plate (centred in X and Y, base at z = 0) and the finished part is cut off at
z = 0. Errors point at the exact text:

```
part.v3d:2:10: error: unknown argument `radius` for cylinder
2 | cylinder(radius=4, h=10)
  |          ^^^^^^
  expected one of: r, h, d, found radius
  hint: did you mean `r` or `d`?
```

The full reference, generated from the builtin table and checked by a test so it cannot go stale, is
[docs/LANGUAGE.md](docs/LANGUAGE.md).

## Use it

```
cargo build --release -p v3d-cli          # target/release/v3d

v3d eval part.v3d [--json]                # size, volume, mass, triangles, shells, watertight
v3d check part.v3d [--json]               # diagnostics only, exit code 1 on errors
v3d render part.v3d -o preview.png        # four-view preview image
v3d export part.v3d -o part.stl           # also .3mf and .glb; --ascii for ASCII STL
v3d mcp --out-dir ./v3d-out               # MCP server on stdin and stdout
```

`--resolution MM` sets the cell size (default: the longest side of the part divided by 160; the
finest level is capped at 500 cells per axis).

### With Claude Code and other MCP clients

```
claude mcp add v3dprinter -- /path/to/target/release/v3d mcp --out-dir ~/v3d-out
```

| Tool | What it does |
|---|---|
| `v3d_eval` | source in; diagnostics with line, column and hint, or statistics and a four-view preview image |
| `v3d_export` | writes STL, ASCII STL, 3MF or GLB into the output directory fixed at start; file names with folders or `..` are rejected |
| `v3d_measure` | cross-section area and loops at a height, and ray probes returning hit distances and wall thicknesses |
| `v3d_reference` | the language reference |

Protocol versions, checked against the official specification repository:

| Version | How a session works | Tested |
|---|---|---|
| 2026-07-28 | Stateless: no `initialize`. Each request carries `io.modelcontextprotocol/protocolVersion` and `clientCapabilities` in `_meta`. `server/discover`, `tools/list` and `tools/call` are served; results carry `resultType`, and `server/discover` and `tools/list` carry `ttlMs` and `cacheScope`. A wrong version gets error -32022 with the supported list. | stdio integration test |
| 2025-11-25 | `initialize` handshake. Input errors come back as tool results with `isError`; `serverInfo` has a description. | stdio integration test |
| 2025-06-18 | `initialize` handshake | stdio integration test (full tool session) |
| 2025-03-26, 2024-11-05 | `initialize` handshake | stdio integration test (handshake and one tool call) |

Both eras can talk to the same process: a request with the version in `_meta` is served
statelessly, an `initialize` request opens a handshake session. The server declares only the
`tools` capability; it does not use sampling, elicitation, tasks or subscriptions, and it has no
HTTP transport. The tool list is fixed and returned in a fixed order. A tool that does not exist
is a protocol error (-32602); bad arguments and bad part source are tool results with `isError`.
The tests speak the protocol directly; no specific MCP client has been tested against the
2026-07-28 revision.

### Browser editor

The `web/` app runs the same Rust code as WebAssembly in a worker. The source is compiled and
meshed on every edit (debounced, with a busy state) and shown with three.js. The signature feature
is the slicer view: drag the layer slider, or press play, to cut the part at a height. Everything
above the cut fades to a ghost, the cut face is outlined in the accent colour, and play prints the
part layer by layer in 0.2 mm steps (with reduced motion enabled it stays a still at full height
and the slider remains available). Downloads re-mesh at full resolution; the live preview uses 112
cells along the longest side.

```
cd web
npm ci
npm run wasm      # needs the wasm32-unknown-unknown target and wasm-bindgen-cli 0.2.130
npm run dev       # http://localhost:5181
npm test
npm run build
```

<img src="docs/img/web-slicer-mobile.png" alt="The same view on a phone" width="240">

## Gallery

`examples/` holds ten parts that show the language off. Each is compiled and meshed in CI at a
coarse resolution and must come out as a valid welded manifold; the single-body ones must be one
shell with no hidden cavity.

| Part | What it shows |
|---|---|
| `mounting-plate` | rounded box, centred grid of holes, boss and bore |
| `flanged-bushing` | smooth union, bore and chamfer |
| `cable-clip` | C-shaped ring, slot, foot plate and an array of screw holes |
| `phone-stand` | rotation, a slot cut through a tilted rest |
| `knob` | rounded cylinder, polar array of grooves, notch, shaft bore |
| `enclosure-box` | `shell`, open top, a lid with a locating lip |
| `mug` | cup, torus handle, cavity |
| `sprocket` | polar array of teeth and lightening holes, keyway |
| `quad-frame` | four arms, motor mounts and hole patterns |
| `lattice-cube` | 3 x 3 x 3 lattice of 2 mm struts |

`scripts/kingen_roundtrip.sh` exports `quad-frame` to STL and uploads it to a running kingen-aero
(`KINGEN_URL`, default `http://localhost:8010`, endpoint `/api/designs/upload`). It never starts or
stops anything: if the server is not reachable it says so and exits non-zero. The script is tested
against a small local stub server, not the real application.

## Measured results

All numbers are from runs on one machine (Apple M4, 10 cores, release build). The full table is in
[docs/BENCHMARKS.md](docs/BENCHMARKS.md), written by `scripts/bench.sh`.

| Part | Triangles | Mesh time |
|---|---|---|
| mounting-plate | 92,308 | 114 ms |
| knob | 227,576 | 315 ms |
| mug | 300,552 | 314 ms |
| lattice-cube | 241,920 | 344 ms |
| quad-frame | 32,224 | 69 ms |

Accuracy at the default resolution, compared with the analytic value (from `v3d eval --json`):

| Part | Volume | Surface area |
|---|---|---|
| sphere, r = 10 | 4188.94 vs 4188.79 mm3 (+0.004 %) | 1256.68 vs 1256.64 mm2 (+0.003 %) |
| box 20.3 x 10.7 x 5.1 | 1107.77 vs 1107.77 mm3 (exact) | 750.62 vs 750.62 mm2 (exact) |
| torus, 8 and 2.5 | 987.16 vs 986.96 mm3 (+0.02 %) | 789.76 vs 789.57 mm2 (+0.02 %) |
| cylinder, d = 20, h = 30 | 9425.04 vs 9424.78 mm3 (+0.003 %) | 2513.30 vs 2513.27 mm2 (+0.001 %) |

Tests: seeded property tests over random CSG trees check that interval bounds contain sampled values,
that every field is 1-Lipschitz and that the part bounds contain the inside; a fuzz test meshes
random trees (200 by default, 1200 in a longer run) and requires a valid closed 2-manifold from the
first grid every time; golden-image tests cover the renderer; the CLI binary, the MCP session over
stdio and the kingen script are driven end to end.

## Limitations

- **Resolution.** Features thinner than a cell can vanish or come out coarse (a wedge that narrows to
  a point may split into tiny separate shells), and edges rounded with a radius below the cell size
  are rounded only to the cell. Use `--resolution` to go finer; the finest level is capped at 500
  cells per axis.
- **`round(r)` grows the part.** A scalar field cannot erode and re-dilate exactly, so `round(r)`
  rounds convex edges and also grows the part by `r`. Start smaller.
- **No smoothing or simplification.** The mesh is the contoured surface, typically hundreds of
  thousands of triangles for a detailed part. Normals are per face in the viewer.
- **Parts end at the build plate.** The finished part is cut at z = 0 and the mesh vertices that the
  mesher placed below it are moved up onto the plane, so the bottom is exactly z = 0.
- **Smooth blends are bounds, not exact distances.** The renderer and the mesher allow for it, but a
  very aggressive blend can render with small artefacts.
- **Sealed cavities are allowed.** `shell` makes a closed void; the tools warn about it, and you cut
  an opening if you need one.
- **The browser preview is coarser than the export,** and its statistics come from the preview mesh.
- **MCP transport.** Stdio only; the server uses none of the optional protocol features beyond tools.

## Layout

| Crate | Role |
|---|---|
| `v3d-core` | math, SDF node graph, interval bounds, mesher, mesh validator, measurements, exporters |
| `v3d-lang` | lexer, parser, evaluator, builtin table, diagnostics |
| `v3d-render` | CPU preview renderer writing PNG |
| `v3d-cli` | the `v3d` binary: CLI and MCP server |
| `v3d-wasm` | wasm-bindgen bindings for the web app |

Units are millimetres and Z is up.

## Development

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
UPDATE_DOCS=1 cargo test -p v3d-lang --test docs     # regenerate docs/LANGUAGE.md
UPDATE_GOLDEN=1 cargo test -p v3d-render             # regenerate the golden image
bash scripts/bench.sh                                # regenerate docs/BENCHMARKS.md
```

## License

MIT

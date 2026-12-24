# Identity reel

`reel.svg` is the motion identity of v3dprinter: 11 scenes in 27.8 seconds, looping. It is drawn in
code (SVG and CSS, no video, no script), so GitHub plays it inline. `reel.mp4` is the same reel at
1920x1080 and 30 fps for sharing, `reel-2560.mp4` the same again at 2560x1440 for large and Retina
screens, and `poster.png` is its closing frame. With reduced motion turned on, the SVG shows the
closing frame as a still.

Scenes:
1. The `v3d` wordmark types on.
2. The mark on paper and on ink.
3. `examples/knob.v3d` typed on, line by line, exactly as in the repo.
4. Two shapes blend with a smooth union as distance contours, then a triangle mesh appears (illustrative, no numbers).
5. The knob outline printed in 0.2 mm layers, the current layer in the accent (illustrative outline).
6. "closed", "oriented", "2-manifold" as kinetic type.
7. `v3d check`, `v3d eval` and `v3d export` on `examples/knob.v3d`.
8. An agent session over MCP with `v3d_eval`, `v3d_measure` and `v3d_export`.
9. 314 ms to mesh the mug.
10. The spec sheet.
11. The closing lockup.

Every figure in the reel comes from this repository: the part source from `examples/knob.v3d`, the
CLI output from running `v3d eval` and `v3d export` on it (227,576 triangles, 11,378,884 bytes,
1 shell), the MCP replies from a real `v3d mcp` session on `cylinder(d=30, h=16)` (189,120
triangles, 9,456,084 bytes, cross-section area 706.84 mm2), the layer count from `web/src/slicer.ts`
(`LAYER_MM = 0.2`, 17 mm knob height gives 85 layers), the mesh time and triangle count of the mug
from `docs/BENCHMARKS.md`, and the other labels from `README.md`.

Type is Geist Mono (SIL Open Font License 1.1), converted to outlines.

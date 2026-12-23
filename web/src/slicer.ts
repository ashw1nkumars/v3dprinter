/** Layer arithmetic and cut-face classification for the slicer view. */

export const LAYER_MM = 0.2;

export function layerCount(height: number): number {
  return Math.max(1, Math.ceil(height / LAYER_MM - 1e-9));
}

/** Snap a height to the top of its layer, never above the part. */
export function snapToLayer(z: number, height: number): number {
  const layer = Math.min(layerCount(height), Math.max(1, Math.round(z / LAYER_MM)));
  return Math.min(height, layer * LAYER_MM);
}

export function layerIndex(z: number, height: number): number {
  return Math.min(layerCount(height), Math.max(1, Math.round(z / LAYER_MM)));
}

/** Height after `elapsedMs` of printing at `layersPerSecond`, starting from the first layer. */
export function playHeight(elapsedMs: number, layersPerSecond: number, height: number): number {
  const layers = 1 + Math.floor((elapsedMs / 1000) * layersPerSecond);
  return snapToLayer(layers * LAYER_MM, height);
}

/** Playback speed: at least 20 layers a second, and the whole part in about six seconds. */
export function playRate(height: number): number {
  return Math.max(20, layerCount(height) / 6);
}

/** Signed area of a flat [x, y, x, y, ...] loop: positive when counter-clockwise. */
export function signedArea(loop: Float32Array): number {
  let a = 0;
  const n = loop.length / 2;
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    a += loop[2 * i]! * loop[2 * j + 1]! - loop[2 * j]! * loop[2 * i + 1]!;
  }
  return a / 2;
}

export function pointInLoop(x: number, y: number, loop: Float32Array): boolean {
  let inside = false;
  const n = loop.length / 2;
  for (let i = 0, j = n - 1; i < n; j = i++) {
    const [xi, yi, xj, yj] = [loop[2 * i]!, loop[2 * i + 1]!, loop[2 * j]!, loop[2 * j + 1]!];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

export interface Region {
  outer: Float32Array;
  holes: Float32Array[];
}

/** Group loops into filled regions: counter-clockwise loops are outlines, clockwise loops are holes. */
export function regions(loops: Float32Array[]): Region[] {
  const outers = loops.filter((l) => signedArea(l) > 0);
  const result: Region[] = outers.map((outer) => ({ outer, holes: [] }));
  for (const hole of loops.filter((l) => signedArea(l) < 0)) {
    const [x, y] = [hole[0]!, hole[1]!];
    const owner = result
      .filter((r) => pointInLoop(x, y, r.outer))
      .sort((a, b) => Math.abs(signedArea(a.outer)) - Math.abs(signedArea(b.outer)))[0];
    owner?.holes.push(hole);
  }
  return result;
}

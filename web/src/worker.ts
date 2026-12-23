import init, { compile, exportMesh, indices, mesh, positions, section } from './wasm/v3d_wasm.js';
import type { Diagnostic, MeshStats, Request, Response } from './protocol';

const ctx = self as unknown as {
  postMessage(message: Response, transfer?: Transferable[]): void;
  onmessage: ((e: MessageEvent<Request>) => void) | null;
};

const ready = init();

function build(id: number, source: string, cells: number): Response {
  const started = performance.now();
  const diagnostics = JSON.parse(compile(source)) as Diagnostic[];
  if (diagnostics.length > 0) {
    return { id, kind: 'built', diagnostics, stats: null, positions: null, indices: null, message: null, ms: performance.now() - started };
  }
  try {
    const stats = JSON.parse(mesh(cells)) as MeshStats;
    return {
      id,
      kind: 'built',
      diagnostics,
      stats,
      positions: positions(),
      indices: indices(),
      message: null,
      ms: performance.now() - started,
    };
  } catch (e) {
    return { id, kind: 'built', diagnostics, stats: null, positions: null, indices: null, message: String(e), ms: performance.now() - started };
  }
}

ctx.onmessage = async (e) => {
  await ready;
  const req = e.data;
  try {
    if (req.kind === 'build') {
      const res = build(req.id, req.source, req.cells);
      const transfer: Transferable[] = [];
      if (res.kind === 'built' && res.positions && res.indices) transfer.push(res.positions.buffer, res.indices.buffer);
      ctx.postMessage(res, transfer);
    } else if (req.kind === 'section') {
      const data = JSON.parse(section(req.z, 0)) as { z: number; area: number; loops: number[][] };
      const loops = data.loops.map((l) => new Float32Array(l));
      ctx.postMessage({ id: req.id, kind: 'section', z: data.z, area: data.area, loops }, loops.map((l) => l.buffer));
    } else {
      const bytes = exportMesh(req.format);
      ctx.postMessage({ id: req.id, kind: 'exported', bytes, format: req.format }, [bytes.buffer]);
    }
  } catch (err) {
    ctx.postMessage({ id: req.id, kind: 'failed', message: String(err) });
  }
};

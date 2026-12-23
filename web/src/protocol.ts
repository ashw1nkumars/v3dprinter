export interface Diagnostic {
  line: number;
  column: number;
  endLine: number;
  endColumn: number;
  message: string;
  expected: string | null;
  actual: string | null;
  hint: string | null;
}

export interface MeshStats {
  min: [number, number, number];
  max: [number, number, number];
  volumeMm3: number;
  areaMm2: number;
  massG: number;
  centroid: [number, number, number];
  triangles: number;
  vertices: number;
  watertight: boolean;
  problems: string[];
  euler: number;
}

export type ExportFormat = 'stl' | '3mf' | 'glb';

export type Request =
  | { id: number; kind: 'build'; source: string; cells: number }
  | { id: number; kind: 'section'; z: number }
  | { id: number; kind: 'export'; format: ExportFormat };

export type Response =
  | {
      id: number;
      kind: 'built';
      diagnostics: Diagnostic[];
      stats: MeshStats | null;
      positions: Float32Array | null;
      indices: Uint32Array | null;
      message: string | null;
      ms: number;
    }
  | { id: number; kind: 'section'; z: number; area: number; loops: Float32Array[] }
  | { id: number; kind: 'exported'; bytes: Uint8Array; format: ExportFormat }
  | { id: number; kind: 'failed'; message: string };

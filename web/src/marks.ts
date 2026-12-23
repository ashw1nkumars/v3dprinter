import type { Diagnostic } from './protocol';

export interface Segment {
  text: string;
  error: boolean;
}

/** Splits the source into plain and underlined segments for the diagnostic overlay. */
export function buildSegments(source: string, diagnostics: Diagnostic[]): Segment[] {
  const lineStarts = [0];
  for (let i = 0; i < source.length; i++) if (source[i] === '\n') lineStarts.push(i + 1);
  const offset = (line: number, col: number) => {
    const start = lineStarts[Math.min(line, lineStarts.length) - 1] ?? source.length;
    return Math.min(source.length, start + col - 1);
  };
  const ranges = diagnostics
    .map((d) => {
      const from = offset(d.line, d.column);
      const to = Math.max(from + 1, offset(d.endLine, d.endColumn));
      return [from, Math.min(to, source.length)] as const;
    })
    .filter(([a, b]) => b > a)
    .sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const [a, b] of ranges) {
    const last = merged[merged.length - 1];
    if (last && a <= last[1]) last[1] = Math.max(last[1], b);
    else merged.push([a, b]);
  }
  const out: Segment[] = [];
  let pos = 0;
  for (const [a, b] of merged) {
    if (a > pos) out.push({ text: source.slice(pos, a), error: false });
    out.push({ text: source.slice(a, b), error: true });
    pos = b;
  }
  if (pos < source.length) out.push({ text: source.slice(pos), error: false });
  return out;
}

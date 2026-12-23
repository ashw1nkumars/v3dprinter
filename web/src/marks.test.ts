import { describe, expect, it } from 'vitest';
import { buildSegments } from './marks';
import type { Diagnostic } from './protocol';

const diag = (line: number, column: number, endLine: number, endColumn: number): Diagnostic => ({
  line,
  column,
  endLine,
  endColumn,
  message: 'm',
  expected: null,
  actual: null,
  hint: null,
});

describe('diagnostic marks', () => {
  it('returns the whole source when there is nothing to mark', () => {
    expect(buildSegments('box(1)', [])).toEqual([{ text: 'box(1)', error: false }]);
  });

  it('marks a span on a later line', () => {
    const src = 'let a = 1\ncylinder(radius=4, h=10)';
    const s = buildSegments(src, [diag(2, 10, 2, 16)]);
    expect(s.map((x) => x.text).join('')).toBe(src);
    expect(s.find((x) => x.error)!.text).toBe('radius');
  });

  it('marks at least one character for an empty span and merges overlaps', () => {
    const s = buildSegments('abcdef', [diag(1, 2, 1, 2), diag(1, 2, 1, 4), diag(1, 3, 1, 5)]);
    expect(s.filter((x) => x.error).map((x) => x.text)).toEqual(['bcd']);
  });

  it('stays inside the source for positions past the end', () => {
    const s = buildSegments('ab', [diag(5, 1, 5, 3)]);
    expect(s.map((x) => x.text).join('')).toBe('ab');
  });
});

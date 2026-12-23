import { describe, expect, it } from 'vitest';
import { formatCount, formatMs, formatStats } from './format';
import type { MeshStats } from './protocol';

const stats: MeshStats = {
  min: [-30, -20, 0],
  max: [30, 20.04, 12],
  volumeMm3: 11923.3,
  areaMm2: 6013.8,
  massG: 14.78,
  centroid: [0, 0, 2.8],
  triangles: 91368,
  vertices: 45000,
  watertight: true,
  problems: [],
  euler: 2,
};

describe('formatting', () => {
  it('groups digits', () => {
    expect(formatCount(91368)).toBe('91,368');
    expect(formatCount(12)).toBe('12');
    expect(formatCount(1000000)).toBe('1,000,000');
  });

  it('formats the stats strip', () => {
    const items = formatStats(stats);
    expect(items.map((i) => i.label)).toEqual(['size', 'volume', 'mass', 'triangles', 'watertight']);
    expect(items[0]!.value).toBe('60.0 x 40.0 x 12.0');
    expect(items[1]!.value).toBe('11.9');
    expect(items[4]!.value).toBe('yes');
    expect(formatStats({ ...stats, watertight: false })[4]!.value).toBe('no');
  });

  it('formats durations', () => {
    expect(formatMs(212.4)).toBe('212 ms');
    expect(formatMs(2400)).toBe('2.4 s');
  });
});

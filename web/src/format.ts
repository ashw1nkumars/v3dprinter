import type { MeshStats } from './protocol';

export interface StatItem {
  label: string;
  value: string;
  unit: string;
}

const fixed = (v: number, digits = 1) => v.toFixed(digits);

export function formatCount(n: number): string {
  return n.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ',');
}

export function formatStats(s: MeshStats): StatItem[] {
  const size = [0, 1, 2].map((i) => s.max[i]! - s.min[i]!);
  return [
    { label: 'size', value: size.map((v) => fixed(v)).join(' x '), unit: 'mm' },
    { label: 'volume', value: fixed(s.volumeMm3 / 1000), unit: 'cm3' },
    { label: 'mass', value: fixed(s.massG), unit: 'g PLA' },
    { label: 'triangles', value: formatCount(s.triangles), unit: '' },
    { label: 'watertight', value: s.watertight ? 'yes' : 'no', unit: '' },
  ];
}

export function formatMs(ms: number): string {
  return ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1)} s`;
}

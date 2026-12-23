import { describe, expect, it } from 'vitest';
import { layerCount, layerIndex, playHeight, playRate, pointInLoop, regions, signedArea, snapToLayer } from './slicer';

const square = (x: number, y: number, s: number, ccw = true) => {
  const pts = [x, y, x + s, y, x + s, y + s, x, y + s];
  if (ccw) return new Float32Array(pts);
  return new Float32Array([x, y, x, y + s, x + s, y + s, x + s, y]);
};

describe('layers', () => {
  it('counts 0.2 mm layers', () => {
    expect(layerCount(12)).toBe(60);
    expect(layerCount(0.05)).toBe(1);
    expect(layerCount(5.1)).toBe(26);
  });

  it('snaps to a layer top and never above the part', () => {
    expect(snapToLayer(3.43, 12)).toBeCloseTo(3.4);
    expect(snapToLayer(99, 5.1)).toBeCloseTo(5.1);
    expect(snapToLayer(0, 12)).toBeCloseTo(0.2);
    expect(layerIndex(3.4, 12)).toBe(17);
  });

  it('plays from the first layer to the top in order', () => {
    const rate = playRate(12);
    expect(rate).toBe(20);
    expect(playHeight(0, rate, 12)).toBeCloseTo(0.2);
    expect(playHeight(500, rate, 12)).toBeCloseTo(2.2);
    expect(playHeight(60_000, rate, 12)).toBeCloseTo(12);
    expect(playRate(600)).toBe(500);
  });
});

describe('cut face regions', () => {
  it('signs loops by winding', () => {
    expect(signedArea(square(0, 0, 4))).toBe(16);
    expect(signedArea(square(0, 0, 4, false))).toBe(-16);
  });

  it('tests points against a loop', () => {
    const s = square(0, 0, 4);
    expect(pointInLoop(2, 2, s)).toBe(true);
    expect(pointInLoop(5, 2, s)).toBe(false);
  });

  it('assigns holes to the smallest outline that contains them', () => {
    const big = square(0, 0, 20);
    const island = square(5, 5, 10);
    const hole = square(8, 8, 2, false);
    const holeInBig = square(1, 1, 2, false);
    const r = regions([big, island, hole, holeInBig]);
    expect(r).toHaveLength(2);
    expect(r.find((x) => x.outer === island)!.holes).toEqual([hole]);
    expect(r.find((x) => x.outer === big)!.holes).toEqual([holeInBig]);
  });

  it('ignores holes with no outline', () => {
    expect(regions([square(0, 0, 3, false)])).toEqual([]);
  });
});

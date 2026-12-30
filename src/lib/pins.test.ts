import { describe, expect, it } from 'vitest';
import type { Located } from './geo';
import { coversSpot, layoutPins, newLayout, pinOrder, pinStep, restack, splitZoom, stackPins, worldPx, type Layout, type PinView } from './pins';
import { nearestCopy } from './thumbMarkers';

const at = (id: number, lon: number, lat: number, taken: string | null = null): Located => ({
  id, lon, lat, taken, label: `SYN_${id}`, flagged: false, missing: false, rev: null, camera: null,
});
const view: PinView = { zoom: 10, bearing: 0, size: 56 };
/** Degrees of longitude that are `px` pixels at the view's zoom. */
const deg = (px: number) => (px / (512 * 2 ** view.zoom)) * 360;
const members = (pins: ReturnType<typeof layoutPins>) => pins.map((p) => p.members.map((m) => m.id));

describe('layoutPins', () => {
  it('keeps two pins while neither hides more than half of the other', () => {
    expect(members(layoutPins([at(1, 0, 0), at(2, deg(29), 0)], view))).toEqual([[1], [2]]);
  });

  it('joins a pin that would be more than half hidden to the one hiding it', () => {
    expect(members(layoutPins([at(1, 0, 0), at(2, deg(27), 0)], view))).toEqual([[1, 2]]);
  });

  it('counts what several pins together hide', () => {
    // Each neighbour hides a little over a quarter of the middle one: alone allowed, together not.
    const one = layoutPins([at(1, -deg(41), 0), at(3, 0, 0)], view);
    expect(members(one)).toEqual([[1], [3]]);
    const both = layoutPins([at(1, -deg(41), 0), at(2, deg(41), 0), at(3, 0, 0)], view);
    expect(both.map((p) => p.id)).toEqual([1, 2]);
  });

  it('measures across the 180° meridian', () => {
    expect(layoutPins([at(1, 180 - deg(5), 0), at(2, -180 + deg(5), 0)], view)).toHaveLength(1);
  });

  it('measures overlap on the screen axes of a turned map', () => {
    // 19 px apart along both axes, under half hidden; turned 45°, 27 px along one, over half.
    const pts = [at(1, 0, 0), at(2, deg(19), deg(19))];
    expect(layoutPins(pts, view)).toHaveLength(2);
    expect(layoutPins(pts, { ...view, bearing: 45 })).toHaveLength(1);
  });

  it('puts the pin lower on screen in front, whichever came first', () => {
    const north = at(1, 0, deg(40));
    const south = at(2, 0, 0);
    for (const order of [[north, south], [south, north]]) {
      const front = new Map(layoutPins(order, view).map((p) => [p.id, p.front]));
      expect(front.get(2)!).toBeGreaterThan(front.get(1)!);
    }
    // Turned half round, the northern one is the lower on screen.
    const turned = new Map(layoutPins([north, south], { ...view, bearing: 180 }).map((p) => [p.id, p.front]));
    expect(turned.get(1)!).toBeGreaterThan(turned.get(2)!);
  });

  it('orders pins across the 180° meridian as they are drawn on a turned map', () => {
    const turned = { ...view, bearing: 45 };
    const pts = [at(1, deg(-20) + 180, 0), at(2, deg(20) - 180, 0)];
    const pins = layoutPins(pts, turned);
    expect(pins).toHaveLength(2);
    // Around the meridian, pin 2 is drawn just east of pin 1, so higher on screen and behind.
    for (const centre of [180, -180, 179, 540]) {
      stackPins(pins, turned, centre);
      expect(pins[0].front).toBeGreaterThan(pins[1].front);
    }
  });

  it('never leaves a pin more than half hidden by the pins in front', () => {
    const pts = Array.from({ length: 300 }, (_, i) => at(i, ((i * 37) % 101) * deg(4), ((i * 53) % 89) * deg(4)));
    const pins = layoutPins(pts, view);
    const world = 512 * 2 ** view.zoom;
    const xy = (p: { lon: number; lat: number }) => worldPx(p.lon, p.lat, world);
    for (const back of pins) {
      let hidden = 0;
      for (const over of pins) {
        if (over.front <= back.front) continue;
        const [ax, ay] = xy(back);
        const [bx, by] = xy(over);
        hidden += (Math.max(0, view.size - Math.abs(ax - bx)) * Math.max(0, view.size - Math.abs(ay - by))) / view.size ** 2;
      }
      expect(hidden).toBeLessThanOrEqual(0.5 + 1e-9);
    }
    expect(pins.length).toBeGreaterThan(5);
  });

  it('gives every photo to exactly one pin', () => {
    const pts = Array.from({ length: 500 }, (_, i) => at(i, ((i * 37) % 101) * deg(5), ((i * 53) % 89) * deg(5)));
    const ids = layoutPins(pts, view).flatMap((p) => p.members.map((m) => m.id));
    expect(ids.sort((a, b) => a - b)).toEqual(pts.map((p) => p.id));
  });
});

describe('restack', () => {
  // Scattered over the whole world, both sides of the 180° meridian included.
  const pts = Array.from({ length: 1000 }, (_, i) => at(i, ((i * 137.508) % 360) - 180, ((i * 53) % 121) - 60));
  const turned: PinView = { zoom: 5, bearing: 45, size: 56 };
  const inSight = (laid: Layout, centre: number, half: number) =>
    laid.pins.filter((p) => Math.abs(nearestCopy(p.lon, centre) - centre) <= half);
  /** Back to front, as the map draws them with this centre. */
  const drawn = (pins: Layout['pins']) => [...pins].sort((a, b) => a.front - b.front).map((p) => p.id);
  const expected = (laid: Layout, centre: number, half: number) => {
    const fresh = { ...laid, pins: laid.pins.map((p) => ({ ...p })) };
    stackPins(fresh.pins, laid.view, centre);
    return drawn(inSight(fresh, centre, half));
  };

  it('keeps a turned map in order all the way round the world, sorting only a few times', () => {
    const laid = newLayout(pts, turned);
    let sorts = 0;
    for (let centre = -180; centre <= 540; centre += 1.5) {
      const seen = inSight(laid, centre, 15);
      if (restack(laid, seen, centre)) sorts++;
      expect(drawn(seen)).toEqual(expected(laid, centre, 15));
    }
    // 481 frames over two turns of the world: once for about every 165°, not once a frame.
    expect(sorts).toBeGreaterThan(0);
    expect(sorts).toBeLessThanOrEqual(6);
  });

  it('sorts again as soon as a pin in sight moves to another copy of the world', () => {
    // The whole world is in sight, so every pin that changes copy does so in view.
    const wide = { ...turned, zoom: 1 };
    const laid = newLayout(pts, wide);
    for (let centre = 0; centre <= 360; centre += 5) {
      const seen = inSight(laid, centre, 180);
      restack(laid, seen, centre);
      expect(drawn(seen)).toEqual(expected(laid, centre, 180));
    }
  });

  it('never sorts with north up, where the copy does not change the order', () => {
    const laid = newLayout(pts, { ...turned, bearing: 0 });
    for (let centre = -180; centre <= 180; centre += 10) {
      const seen = inSight(laid, centre, 180);
      expect(restack(laid, seen, centre)).toBe(false);
      expect(drawn(seen)).toEqual(expected(laid, centre, 180));
    }
  });
});

describe('pinOrder', () => {
  it('puts the selected photo first, then the newest, with undated ones last', () => {
    const pts = [at(1, 0, 0, '2024-01-01'), at(2, 0, 0, null), at(3, 0, 0, '2024-06-01'), at(4, 0, 0, '2023-01-01')];
    expect(pinOrder(pts, 4).map((p) => p.id)).toEqual([4, 3, 1, 2]);
  });
});

describe('splitZoom', () => {
  it('finds the zoom that parts a group, and none for photos at one spot', () => {
    const near = [at(1, 0, 0), at(2, deg(10), 0)];
    const zoom = splitZoom(near, view, 22)!;
    expect(layoutPins(near, { ...view, zoom })).toHaveLength(2);
    expect(splitZoom([at(1, 5, 5), at(2, 5, 5)], view, 22)).toBeNull();
  });

  it('gives a zoom the pins are split at on the map, from any starting zoom', () => {
    for (let gap = 2; gap <= 26; gap += 3) {
      for (let from = 10; from < 11; from += 0.07) {
        const pair = [at(1, 0, 0), at(2, deg(gap), 0)];
        const zoom = splitZoom(pair, { ...view, zoom: from }, 22)!;
        expect(layoutPins(pair, { ...view, ...pinStep(zoom, 0) }), `${gap} px from ${from}`).toHaveLength(2);
      }
    }
  });
});

describe('pinStep', () => {
  it('rounds the zoom down, so pins are never closer than they were laid out', () => {
    expect(pinStep(10.74, 1)).toEqual({ zoom: 10.5, bearing: 0 });
  });
});

describe('worldPx', () => {
  it('puts 0,0 in the middle of the world', () => {
    const [x, y] = worldPx(0, 0, 1024);
    expect([x, Math.round(y)]).toEqual([512, 512]);
  });
});

describe('coversSpot', () => {
  const spot = { x: 100, y: 100 };
  const covers = (x: number, y: number) => coversSpot({ x, y }, spot, 56, 10, 28);

  it('takes in a pin whose picture or pointer lies over the ground near the spot', () => {
    expect(covers(100, 100)).toBe(true);
    // Standing lower on screen, its picture is over the spot.
    expect(covers(100, 150)).toBe(true);
    expect(covers(150, 100)).toBe(true);
  });

  it('leaves a pin that is clear of it', () => {
    // Beside it, far below it, and standing well above it.
    expect(covers(160, 100)).toBe(false);
    expect(covers(100, 200)).toBe(false);
    expect(covers(100, 60)).toBe(false);
  });
});

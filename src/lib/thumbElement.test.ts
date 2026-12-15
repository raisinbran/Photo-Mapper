// @vitest-environment happy-dom
import { describe, expect, it, vi } from 'vitest';
import { buildThumbElement, overThumbnail, routeMove, ThumbHoverOwner, thumbShift } from './thumbElement';
import { HoverTracker, hoverCardAnchor } from './hover';

describe('buildThumbElement', () => {
  const handlers = () => ({ enter: vi.fn(), leave: vi.fn(), select: vi.fn() });

  it('reports hover enter and leave and a click, and hides itself from assistive technology', () => {
    const h = handlers();
    const { el, img } = buildThumbElement('blob:a', h);
    expect(img.getAttribute('src')).toBe('blob:a');
    expect(el.getAttribute('aria-hidden')).toBe('true');
    el.dispatchEvent(new MouseEvent('mouseenter'));
    el.dispatchEvent(new MouseEvent('mouseleave'));
    el.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(h.enter).toHaveBeenCalledTimes(1);
    expect(h.leave).toHaveBeenCalledTimes(1);
    expect(h.select).toHaveBeenCalledTimes(1);
  });

  it('keeps a click from reaching the map beneath', () => {
    const parent = document.createElement('div');
    const onParent = vi.fn();
    parent.addEventListener('click', onParent);
    const { el } = buildThumbElement('blob:a', handlers());
    parent.append(el);
    el.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(onParent).not.toHaveBeenCalled();
  });
});

describe('thumbShift', () => {
  it('is the whole worlds between the stored and the drawn longitude', () => {
    expect(thumbShift(-179.9999, 180.0001)).toBe(360);
    expect(thumbShift(10, 10)).toBe(0);
  });
});

describe('hover card for a picture', () => {
  it('shows again when the same photo is reached from its picture instead of its dot', () => {
    const show = vi.fn();
    const t = new HoverTracker(show, vi.fn());
    t.move(1, 0);
    t.move(1, 0);
    t.move(1, 0, 56);
    expect(show.mock.calls.map((c) => c[0])).toEqual([
      { id: 1, shift: 0, lift: 0 },
      { id: 1, shift: 0, lift: 56 },
    ]);
  });
});

describe('one hover owner across picture, dot, cluster and empty map', () => {
  /** A map container whose bubbled pointer moves are routed the way MapView routes them. */
  function setup(hit: Parameters<typeof routeMove>[1] = null) {
    const log: string[] = [];
    const tracker = new HoverTracker(
      (t) => log.push(`show ${t.id} lift ${t.lift}`),
      () => log.push('hide'),
    );
    const owner = new ThumbHoverOwner();
    const container = document.createElement('div');
    document.body.append(container);
    const { el, img } = buildThumbElement('blob:a', {
      enter: () => {
        owner.enter(1);
        tracker.move(1, 0, 56);
      },
      leave: () => {
        owner.release();
        tracker.leave();
      },
      select: () => {},
    });
    container.append(el);
    let current = hit;
    container.addEventListener('mousemove', (e) => {
      routeMove(overThumbnail(e.target), current, {
        overPicture: () => log.push('over picture'),
        cluster: () => {
          owner.release();
          tracker.leave();
          log.push('cluster');
        },
        point: (id) => {
          owner.release();
          tracker.move(id, 0);
        },
        nothing: () => {
          owner.release();
          tracker.leave();
        },
      });
    });
    return { log, tracker, owner, el, img, container, setHit: (h: typeof hit) => (current = h) };
  }
  const move = (t: Element) => t.dispatchEvent(new MouseEvent('mousemove', { bubbles: true }));

  it('keeps the card while moves bubble from the picture and its image, over any feature beneath', () => {
    const s = setup({ kind: 'cluster', clusterId: 9, count: 4, lon: 0, lat: 0 });
    s.el.dispatchEvent(new MouseEvent('mouseenter'));
    move(s.el);
    move(s.img);
    move(s.img);
    expect(s.log).toEqual(['show 1 lift 56', 'over picture', 'over picture', 'over picture']);
    expect(s.owner.dropped(1)).toBe(true);
  });

  it('hands over to a dot, a cluster or empty map once the pointer is off the picture', () => {
    const s = setup({ kind: 'point', id: 2 });
    s.el.dispatchEvent(new MouseEvent('mouseenter'));
    s.el.dispatchEvent(new MouseEvent('mouseleave'));
    move(s.container);
    expect(s.log).toEqual(['show 1 lift 56', 'hide', 'show 2 lift 0']);
    s.setHit({ kind: 'cluster', clusterId: 3, count: 2, lon: 0, lat: 0 });
    move(s.container);
    s.setHit(null);
    move(s.container);
    expect(s.log.slice(3)).toEqual(['hide', 'cluster']);
  });

  it('shows again on returning to the picture, and Escape holds the card away until the pointer leaves it', () => {
    const s = setup();
    s.el.dispatchEvent(new MouseEvent('mouseenter'));
    s.tracker.dismiss();
    move(s.img);
    s.el.dispatchEvent(new MouseEvent('mouseenter'));
    expect(s.log).toEqual(['show 1 lift 56', 'hide', 'over picture']);
    s.el.dispatchEvent(new MouseEvent('mouseleave'));
    s.el.dispatchEvent(new MouseEvent('mouseenter'));
    expect(s.log.slice(3)).toEqual(['show 1 lift 56']);
  });
});

describe('ThumbHoverOwner', () => {
  it('drops the card only for the picture that owns it, and only once', () => {
    const o = new ThumbHoverOwner();
    expect(o.dropped(1)).toBe(false);
    o.enter(1);
    expect(o.dropped(2)).toBe(false);
    expect(o.dropped(1)).toBe(true);
    expect(o.dropped(1)).toBe(false);
    o.enter(3);
    o.release();
    expect(o.dropped(3)).toBe(false);
  });
});

describe('hoverCardAnchor', () => {
  const need = 170;
  it('keeps the dot behaviour: above with room, below otherwise', () => {
    expect(hoverCardAnchor(300, 0, need)).toEqual({ y: 300, below: false });
    expect(hoverCardAnchor(169, 0, need)).toEqual({ y: 169, below: true });
  });

  it('puts a picture card above the picture with room and under the picture\'s lower edge without', () => {
    const lift = 56; // a 48 px picture and its 8 px gap
    expect(hoverCardAnchor(226, lift, need)).toEqual({ y: 170, below: false });
    const flip = hoverCardAnchor(225, lift, need);
    expect(flip.below).toBe(true);
    // The card's top is 14 px under y, and the picture's lower edge is 8 px above the dot.
    const cardTop = flip.y + 14;
    const pictureBottom = 225 - 8;
    expect(cardTop).toBeGreaterThan(pictureBottom);
  });

  it('follows a larger picture when the page root size is larger', () => {
    const big = hoverCardAnchor(240, 72 + 8, need);
    expect(big).toEqual({ y: 224, below: true });
    expect(big.y + 14).toBeGreaterThan(240 - 8);
  });
});

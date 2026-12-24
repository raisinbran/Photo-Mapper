import { describe, expect, it } from 'vitest';
import { gridIndex, noSelection, pick, prune, selectAll } from './photoSelect';

const order = [10, 20, 30, 40, 50];
const plain = { toggle: false, range: false };
const toggle = { toggle: true, range: false };
const range = { toggle: false, range: true };

describe('pick', () => {
  it('selects one, toggles others, and selects a range from the anchor', () => {
    let s = pick(noSelection, order, 20, plain);
    expect([...s.ids]).toEqual([20]);
    s = pick(s, order, 40, toggle);
    expect([...s.ids]).toEqual([20, 40]);
    s = pick(s, order, 20, range);
    expect([...s.ids]).toEqual([20, 30, 40]);
    expect(s.anchor).toBe(40);
  });
});

describe('prune', () => {
  it('drops photos that are no longer listed', () => {
    const s = prune(selectAll(order), [30, 40]);
    expect([...s.ids]).toEqual([30, 40]);
    expect(s.focus).toBeNull();
  });
  it('returns the same object when nothing changed', () => {
    const s = selectAll(order);
    expect(prune(s, order)).toBe(s);
  });
});

describe('gridIndex', () => {
  it('moves by one and by a row, and stays put at the edges', () => {
    expect(gridIndex('ArrowRight', 0, 10, 4, 3)).toBe(1);
    expect(gridIndex('ArrowDown', 1, 10, 4, 3)).toBe(5);
    expect(gridIndex('ArrowDown', 7, 10, 4, 3)).toBe(7);
    expect(gridIndex('ArrowUp', 2, 10, 4, 3)).toBe(2);
    expect(gridIndex('End', 2, 10, 4, 3)).toBe(9);
    expect(gridIndex('a', 2, 10, 4, 3)).toBeNull();
  });
});

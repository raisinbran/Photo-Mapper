import { describe, expect, it } from 'vitest';
import { activeDescendant, nextIndex } from './listnav';

describe('nextIndex', () => {
  it('starts at the first row when nothing in the list is selected', () => {
    expect(nextIndex('ArrowDown', -1, 10, 5)).toBe(0);
    expect(nextIndex('ArrowUp', -1, 10, 5)).toBe(0);
    expect(nextIndex('PageDown', -1, 10, 5)).toBe(4);
  });

  it('clamps at both ends', () => {
    expect(nextIndex('ArrowUp', 0, 10, 5)).toBe(0);
    expect(nextIndex('ArrowDown', 9, 10, 5)).toBe(9);
    expect(nextIndex('PageDown', 8, 10, 5)).toBe(9);
    expect(nextIndex('End', 2, 10, 5)).toBe(9);
    expect(nextIndex('Home', 7, 10, 5)).toBe(0);
  });

  it('ignores other keys and empty lists', () => {
    expect(nextIndex('Enter', 3, 10, 5)).toBeNull();
    expect(nextIndex('ArrowDown', 0, 0, 5)).toBeNull();
  });
});

describe('activeDescendant', () => {
  it('is set only while the selected row is rendered', () => {
    expect(activeDescendant(5, 0, 20)).toBe(5);
    expect(activeDescendant(25, 0, 20)).toBeNull(); // scrolled away
    expect(activeDescendant(20, 0, 20)).toBeNull(); // last is exclusive
    expect(activeDescendant(-1, 0, 20)).toBeNull(); // selection not in this scope
  });
});

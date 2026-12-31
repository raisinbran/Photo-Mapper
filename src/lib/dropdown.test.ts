// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { installDropdowns } from './dropdown';

let remove: () => void;
let select: HTMLSelectElement;
const changed = vi.fn();

beforeEach(() => {
  document.body.innerHTML = `<label>Sort <select>
    <option value="a">Alpha</option>
    <option value="b" disabled>Bravo</option>
    <optgroup label="More"><option value="c">Charlie</option><option value="d">Delta</option></optgroup>
  </select></label>`;
  select = document.querySelector('select')!;
  select.addEventListener('change', () => changed(select.value));
  remove = installDropdowns();
});
afterEach(() => {
  remove();
  changed.mockReset();
});

const press = (key: string, on: Element = document.activeElement!) => {
  const e = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
  on.dispatchEvent(e);
  return e;
};
const mouse = () => {
  const e = new MouseEvent('mousedown', { button: 0, bubbles: true, cancelable: true });
  select.dispatchEvent(e);
  return e;
};
const list = () => document.querySelector('[role="listbox"]');
const rows = () => [...document.querySelectorAll<HTMLElement>('[role="option"]')];

it('opens its own named list in place of the system one, with the chosen item marked and focused', () => {
  expect(mouse().defaultPrevented).toBe(true);
  expect(list()!.getAttribute('aria-label')).toBe('Sort');
  expect(rows().map((r) => r.textContent)).toEqual(['Alpha', 'Bravo', 'Charlie', 'Delta']);
  expect(list()!.textContent).toContain('More');
  expect(document.activeElement).toBe(rows()[0]);
  expect(rows()[0].getAttribute('aria-selected')).toBe('true');
  mouse();
  expect(list()).toBeNull();
});

it('picks with a click and fires change once, only when the choice differs', () => {
  mouse();
  rows()[3].click();
  expect(changed.mock.calls).toEqual([['d']]);
  expect(list()).toBeNull();
  expect(document.activeElement).toBe(select);
  mouse();
  rows()[3].click();
  expect(changed).toHaveBeenCalledTimes(1);
  mouse();
  rows()[1].click();
  expect(list()).not.toBeNull();
  expect(changed).toHaveBeenCalledTimes(1);
});

it('works from the keyboard, passing over a disabled item', () => {
  select.focus();
  expect(press('ArrowDown').defaultPrevented).toBe(true);
  press('ArrowDown');
  expect(document.activeElement!.textContent).toBe('Charlie');
  press('Enter');
  expect(select.value).toBe('c');
  press('Enter');
  press('d');
  press('Enter');
  expect(select.value).toBe('d');
});

it('keeps Escape to itself and closes when something else is pressed', () => {
  const behind = vi.fn();
  window.addEventListener('keydown', behind);
  mouse();
  press('Escape');
  expect(list()).toBeNull();
  expect(behind).not.toHaveBeenCalled();
  mouse();
  document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }));
  expect(list()).toBeNull();
  window.removeEventListener('keydown', behind);
});

it('leaves a list box and a disabled dropdown to the browser', () => {
  select.disabled = true;
  expect(mouse().defaultPrevented).toBe(false);
  select.disabled = false;
  select.size = 6;
  expect(mouse().defaultPrevented).toBe(false);
  expect(list()).toBeNull();
});

it('opens and closes on F4, as Windows does, and leaves Alt+F4 to the window', () => {
  select.focus();
  const altF4 = () => {
    const e = new KeyboardEvent('keydown', { key: 'F4', altKey: true, bubbles: true, cancelable: true });
    document.activeElement!.dispatchEvent(e);
    return e;
  };
  expect(altF4().defaultPrevented).toBe(false);
  expect(list()).toBeNull();
  expect(press('F4').defaultPrevented).toBe(true);
  expect(list()).not.toBeNull();
  expect(altF4().defaultPrevented).toBe(false);
  press('F4');
  expect(list()).toBeNull();
  expect(document.activeElement).toBe(select);
});

describe('dropdown separators and greyed choices', () => {
  it('draws a line where the list has one, and says why a greyed choice is greyed', () => {
    document.body.innerHTML =
      '<select aria-label="Map"><option>Aerial</option><hr><option disabled data-tip="Unset: add your key in Settings.">Street</option></select>';
    document.querySelector('select')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    const list = document.querySelector('.pm-dropdown')!;
    expect([...list.children].map((el) => el.getAttribute('role'))).toEqual(['option', 'separator', 'option']);
    const greyed = list.children[2] as HTMLElement;
    greyed.dispatchEvent(new PointerEvent('pointerenter'));
    expect(document.querySelector('.pm-tooltip.open')?.textContent).toBe('Unset: add your key in Settings.');
    remove();
    expect(document.querySelector('.pm-tooltip.open')).toBeNull();
  });
});

describe('greyed choices from the keyboard', () => {
  it('reaches one that says why, and cannot pick it', () => {
    document.body.innerHTML =
      '<select aria-label="Map"><option>Aerial</option><option disabled data-tip="Unset: add your key in Settings.">Street</option></select>';
    const map = document.querySelector('select')!;
    const press = (key: string) =>
      (document.activeElement ?? map).dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    map.focus();
    press('Enter');
    press('ArrowDown');
    expect(document.activeElement?.textContent).toBe('Street');
    press('Enter');
    expect(map.selectedIndex).toBe(0);
    remove();
  });
});

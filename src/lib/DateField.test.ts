// @vitest-environment happy-dom
import { expect, it } from 'vitest';
import { render } from '../test/dom';
import { box } from '../test/reactive.svelte';
import DateField from './DateField.svelte';

it('shows the date in the chosen format, and keeps the old one when the typing is no date', async () => {
  const value = box('2026-03-05');
  const m = render(DateField, {
    get value() { return value.value; },
    set value(v: string) { value.value = v; },
    format: 'MM/DD/YYYY', label: 'From',
  } as never);
  const text = m.target.querySelector<HTMLInputElement>('input[type="text"]')!;
  const type = async (t: string) => {
    text.value = t;
    text.dispatchEvent(new Event('change', { bubbles: true }));
    await m.settle();
  };
  try {
    expect(text.value).toBe('03/05/2026');
    await type('4/9/2026');
    expect(value.value).toBe('2026-04-09');
    expect(text.value).toBe('04/09/2026');
    await type('soon');
    expect(value.value).toBe('2026-04-09');
    expect(text.value).toBe('soon');
    expect(m.target.querySelector('[role="alert"]')?.textContent?.trim()).toBe('Use MM/DD/YYYY.');
    await type('');
    expect(value.value).toBe('');
    expect(m.target.querySelector('[role="alert"]')).toBeNull();
  } finally {
    m.destroy();
  }
});

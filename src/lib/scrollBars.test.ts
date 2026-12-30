// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest';
import { installScrollBars } from './scrollBars';

let stop = () => {};
afterEach(() => stop());

function scroller(el: Element) {
  Object.defineProperty(el, 'scrollHeight', { value: 500 });
  Object.defineProperty(el, 'clientHeight', { value: 100 });
}

describe('scroll bars', () => {
  it('shows while the pointer is anywhere in the card, and hides when it leaves', () => {
    document.body.innerHTML = '<section class="card"><h1>Title</h1><ul></ul></section><p>outside</p>';
    const list = document.querySelector('ul')!;
    scroller(list);
    stop = installScrollBars();
    document.querySelector('h1')!.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }));
    expect(list.hasAttribute('data-scroll-bar')).toBe(true);
    document.querySelector('p')!.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }));
    expect(list.hasAttribute('data-scroll-bar')).toBe(false);
  });

  it('stays when moving onto the scroll bar reports leaving for nothing', () => {
    document.body.innerHTML = '<ul></ul>';
    const list = document.querySelector('ul')!;
    scroller(list);
    Object.defineProperty(list, 'clientWidth', { value: 92 });
    list.getBoundingClientRect = () => ({ left: 0, right: 100 }) as DOMRect;
    document.elementFromPoint = () => list;
    stop = installScrollBars();
    list.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }));
    list.dispatchEvent(new PointerEvent('pointerout', { bubbles: true, clientX: 96 }));
    expect(list.hasAttribute('data-scroll-bar')).toBe(true);
    list.dispatchEvent(new PointerEvent('pointerout', { bubbles: true, clientX: 140 }));
    expect(list.hasAttribute('data-scroll-bar')).toBe(false);
  });
});

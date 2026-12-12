// @vitest-environment happy-dom
import { afterEach, expect, it } from 'vitest';
import { render } from '../test/dom';
import Icon from './Icon.svelte';
import { ICONS, type IconName } from './icons';

let mounted: ReturnType<typeof render> | undefined;
afterEach(() => mounted?.destroy());

it('draws the path for the named icon and hides it from assistive tech', () => {
  const name = Object.keys(ICONS)[0] as IconName;
  mounted = render(Icon, { name });
  const svg = mounted.target.querySelector('svg');
  expect(svg?.getAttribute('aria-hidden')).toBe('true');
  expect(svg?.querySelector('path')?.getAttribute('d')).toBe(ICONS[name]);
});

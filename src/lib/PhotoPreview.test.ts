// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render } from '../test/dom';
import PhotoPreview from './PhotoPreview.svelte';
import { api } from './api';

vi.mock('./api', () => ({ api: { thumbnail: vi.fn() } }));

const thumbnail = vi.mocked(api.thumbnail);
let mounted: ReturnType<typeof render> | undefined;

beforeEach(() => {
  URL.createObjectURL = vi.fn(() => 'blob:preview');
  URL.revokeObjectURL = vi.fn();
});

afterEach(() => {
  mounted?.destroy();
  mounted = undefined;
  vi.clearAllMocks();
});

describe('PhotoPreview', () => {
  it('shows the picture once the preview loads', async () => {
    thumbnail.mockResolvedValue(new ArrayBuffer(3));
    mounted = render(PhotoPreview, { id: 1, rev: null, label: 'IMG_1' });
    expect(mounted.target.querySelector('[aria-busy="true"]')).not.toBeNull();
    await mounted.settle();
    const img = mounted.target.querySelector('img');
    expect(img?.getAttribute('alt')).toBe('Preview of IMG_1');
    expect(img?.getAttribute('src')).toBe('blob:preview');
    expect(mounted.target.querySelector('[aria-busy="true"]')).toBeNull();
  });

  it('says so when the preview fails to load', async () => {
    thumbnail.mockRejectedValue('file missing');
    mounted = render(PhotoPreview, { id: 2, rev: null, label: 'IMG_2' });
    await mounted.settle();
    expect(mounted.target.querySelector('img')).toBeNull();
    expect(mounted.target.textContent).toContain('No preview: file missing');
  });
});

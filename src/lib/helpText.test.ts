import { describe, expect, it } from 'vitest';
import manual from '../../docs/help.md?raw';
import { chapters, search } from './helpText';

describe('help text', () => {
  it('splits into chapters, keeping nested lists and marks', () => {
    const [intro, one] = chapters('# T\r\n\r\nHello [there](x.md).\r\n\r\n## Do it\r\n\r\n1. **First** step\r\n   - with `code`\r\n2. Second\r\n');
    expect(intro).toMatchObject({ title: 'Overview', blocks: [{ kind: 'paragraph', spans: [{ text: 'Hello there.' }] }] });
    expect(one).toMatchObject({
      id: 'help-do-it',
      blocks: [
        {
          kind: 'list',
          ordered: true,
          items: [
            { spans: [{ text: 'First', style: 'bold' }, { text: ' step' }], more: [{ kind: 'list', ordered: false }] },
            { spans: [{ text: 'Second' }] },
          ],
        },
      ],
    });
  });

  it('reads the whole manual without leaving Markdown marks on screen', () => {
    const all = chapters(manual);
    expect(all.length).toBe(1 + manual.split('\n').filter((l) => l.startsWith('## ')).length);
    expect(new Set(all.map((c) => c.id)).size).toBe(all.length);
    const text = JSON.stringify(all);
    expect(text).not.toMatch(/\*\*|\]\(|`/);
  });

  it('finds chapters by their words', () => {
    const all = chapters(manual);
    expect(search(all, 'relink').map((c) => c.title)).toContain('Back up, restore and relink');
    expect(search(all, 'zzzz')).toEqual([]);
    expect(search(all, ' ')).toEqual(all);
  });
});

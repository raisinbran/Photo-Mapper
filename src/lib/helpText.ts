/**
 * Reads the parts of Markdown that `docs/help.md` uses into data the Help page can draw, without
 * ever turning text into HTML.
 */
export type Span = { text: string; style?: 'bold' | 'code' };
export type Block =
  | { kind: 'heading' | 'paragraph'; spans: Span[] }
  | { kind: 'list'; ordered: boolean; items: { spans: Span[]; more: Block[] }[] };
export type Chapter = { id: string; title: string; blocks: Block[] };

/** Links become their words: the page can't open them. */
export function spans(text: string): Span[] {
  const plain = text.replace(/\[([^\]]+)\]\([^)]*\)/g, '$1');
  return plain
    .split(/(\*\*[^*]+\*\*|`[^`]+`)/)
    .filter((part) => part !== '')
    .map((part): Span => {
      if (part.startsWith('**') && part.endsWith('**') && part.length > 4) return { text: part.slice(2, -2), style: 'bold' };
      if (part.startsWith('`') && part.endsWith('`') && part.length > 2) return { text: part.slice(1, -1), style: 'code' };
      return { text: part };
    });
}

const ITEM = /^( *)([-*]|\d+\.) +(.*)$/;

export function blocks(lines: string[]): Block[] {
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (line.trim() === '') {
      i++;
      continue;
    }
    const first = ITEM.exec(line);
    if (first) {
      const indent = first[1].length;
      const ordered = /\d/.test(first[2]);
      const items: { spans: Span[]; more: Block[] }[] = [];
      let m: RegExpExecArray | null;
      while (i < lines.length && (m = ITEM.exec(lines[i])) && m[1].length === indent && /\d/.test(m[2]) === ordered) {
        const text = m[3];
        const inside: string[] = [];
        // Deeper lines, and blank lines followed by one, belong to this item.
        for (i++; i < lines.length; i++) {
          const next = lines.slice(i).find((l) => l.trim() !== '');
          if (next === undefined || next.length - next.trimStart().length <= indent) break;
          inside.push(lines[i]);
        }
        items.push({ spans: spans(text), more: blocks(inside) });
        while (i < lines.length && lines[i].trim() === '' && ITEM.test(lines[i + 1] ?? '')) i++;
      }
      out.push({ kind: 'list', ordered, items });
      continue;
    }
    const heading = /^ *#{3,} +(.*)$/.exec(line);
    if (heading) {
      out.push({ kind: 'heading', spans: spans(heading[1]) });
      i++;
      continue;
    }
    const text = [line.trim()];
    for (i++; i < lines.length && lines[i].trim() !== '' && !ITEM.test(lines[i]) && !/^ *#/.test(lines[i]); i++) text.push(lines[i].trim());
    out.push({ kind: 'paragraph', spans: spans(text.join(' ')) });
  }
  return out;
}

/** One chapter for the opening text and one for each `##` heading. */
export function chapters(markdown: string): Chapter[] {
  // Git on Windows can check the file out with \r\n.
  const [intro, ...rest] = markdown.replaceAll('\r\n', '\n').trim().split(/\n(?=## )/);
  const chapter = (title: string, body: string): Chapter => ({
    id: `help-${title.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')}`,
    title,
    blocks: blocks(body.split('\n')),
  });
  return [
    chapter('Overview', intro.replace(/^# .*\n/, '')),
    ...rest.map((part) => {
      const [heading, ...body] = part.split('\n');
      return chapter(heading.slice(3).trim(), body.join('\n'));
    }),
  ];
}

const words = (list: Block[]): string =>
  list
    .map((b) =>
      b.kind === 'list' ? b.items.map((i) => `${i.spans.map((s) => s.text).join('')} ${words(i.more)}`).join(' ') : b.spans.map((s) => s.text).join(''),
    )
    .join(' ');

/** The chapters whose title or text holds `term`. */
export function search(all: Chapter[], term: string): Chapter[] {
  const t = term.trim().toLocaleLowerCase();
  return t === '' ? all : all.filter((c) => `${c.title} ${words(c.blocks)}`.toLocaleLowerCase().includes(t));
}

// Draws the list of every dropdown itself, straight under its button. macOS places a native list so
// that the chosen item covers the button, which puts the list off to one side (owner, 2026-12-25).
// A thin line stands where the select has an <hr>, and an option with `data-tip` shows it as a
// tooltip. The <select> stays: it keeps the value, the name and the screen-reader role, and picking here
// fires its usual input and change events. A list box with `size` or `multiple` is left alone.

import { tooltip } from './tooltip';

/** Space between the button and its list, and between the list and the window's edge. */
const GAP = 4;
const EDGE = 8;
/** How long typed letters keep adding to the same search. */
const TYPE_MS = 700;

type Open = { select: HTMLSelectElement; list: HTMLElement; rows: HTMLElement[]; tips: { destroy(): void }[] };

const dropdownOf = (t: EventTarget | null): HTMLSelectElement | null =>
  t instanceof HTMLSelectElement && !t.disabled && !t.multiple && !(t.size > 1) ? t : null;

/** The select's name: its own, or the words of the label around it. */
function nameOf(select: HTMLSelectElement): string {
  const own = select.getAttribute('aria-label');
  if (own) return own;
  const label = select.labels?.[0];
  if (!label) return '';
  return [...label.childNodes]
    .filter((n) => !(n instanceof Element && (n === select || n.contains(select))))
    .map((n) => n.textContent?.trim() ?? '')
    .join(' ')
    .trim();
}

export function installDropdowns(doc: Document = document): () => void {
  const view = doc.defaultView!;
  let open: Open | null = null;
  let typed = '';
  let typedAt = 0;

  function close(refocus: boolean) {
    if (!open) return;
    const { select, list, tips } = open;
    open = null;
    for (const t of tips) t.destroy();
    list.remove();
    select.removeAttribute('aria-expanded');
    if (refocus && select.isConnected) select.focus({ preventScroll: true });
  }

  function choose(row: HTMLElement) {
    if (!open || row.getAttribute('aria-disabled') === 'true') return;
    const { select, rows } = open;
    const index = rows.indexOf(row);
    close(true);
    if (!select.isConnected || select.disabled || index < 0 || index === select.selectedIndex) return;
    select.selectedIndex = index;
    select.dispatchEvent(new Event('input', { bubbles: true }));
    select.dispatchEvent(new Event('change', { bubbles: true }));
  }

  // A greyed choice that says why can be reached, to hear it, and still not picked.
  const usable = () =>
    open!.rows.filter((r) => r.getAttribute('aria-disabled') !== 'true' || r.hasAttribute('aria-description'));

  function show(select: HTMLSelectElement) {
    close(false);
    const list = doc.createElement('div');
    list.className = 'pm-dropdown';
    list.setAttribute('role', 'listbox');
    list.setAttribute('aria-label', nameOf(select));
    const rows: HTMLElement[] = [];
    const tips: Open['tips'] = [];
    // `select.options` is in selectedIndex order, groups included.
    let last: Element | null = null;
    for (const option of select.options) {
      const parent = option.parentElement;
      // The <hr> just before an option, or before the group it opens.
      const lead = parent === select ? option : last?.parentElement === parent ? null : parent;
      if (lead?.previousElementSibling?.tagName === 'HR') {
        const line = list.appendChild(doc.createElement('div'));
        line.className = 'pm-separator';
        line.setAttribute('role', 'separator');
      }
      if (parent !== last?.parentElement && parent instanceof HTMLOptGroupElement) {
        const head = list.appendChild(doc.createElement('div'));
        head.className = 'pm-group';
        head.setAttribute('role', 'presentation');
        head.textContent = parent.label;
      }
      last = option;
      const row = list.appendChild(doc.createElement('div'));
      row.className = 'pm-option';
      row.setAttribute('role', 'option');
      row.tabIndex = -1;
      row.textContent = option.label || option.textContent;
      row.setAttribute('aria-selected', String(option.index === select.selectedIndex));
      if (option.disabled || (parent instanceof HTMLOptGroupElement && parent.disabled))
        row.setAttribute('aria-disabled', 'true');
      const tip = option.dataset.tip;
      if (tip) {
        row.setAttribute('aria-description', tip);
        tips.push(tooltip(row, tip));
      }
      row.addEventListener('click', () => choose(row));
      row.addEventListener('pointermove', () => row.focus({ preventScroll: true }));
      rows.push(row);
    }
    doc.body.append(list);
    open = { select, list, rows, tips };
    select.setAttribute('aria-expanded', 'true');

    const at = select.getBoundingClientRect();
    list.style.minWidth = `${at.width}px`;
    const below = view.innerHeight - at.bottom - GAP - EDGE;
    const above = at.top - GAP - EDGE;
    const under = list.offsetHeight <= below || below >= above;
    list.style.maxHeight = `${Math.max(0, under ? below : above)}px`;
    list.style.left = `${Math.max(EDGE, Math.min(at.left, view.innerWidth - list.offsetWidth - EDGE))}px`;
    list.style.top = `${under ? at.bottom + GAP : at.top - GAP - list.offsetHeight}px`;

    typed = '';
    const current = rows[select.selectedIndex] ?? rows[0];
    current?.focus({ preventScroll: true });
    current?.scrollIntoView?.({ block: 'nearest' });
  }

  function move(key: string) {
    const rows = usable();
    const at = rows.indexOf(doc.activeElement as HTMLElement);
    const to = key === 'Home' ? 0 : key === 'End' ? rows.length - 1 : at + (key === 'ArrowDown' ? 1 : -1);
    const row = rows[Math.min(rows.length - 1, Math.max(0, to))];
    row?.focus({ preventScroll: true });
    row?.scrollIntoView?.({ block: 'nearest' });
  }

  function search(key: string, now: number) {
    typed = now - typedAt > TYPE_MS ? key.toLowerCase() : typed + key.toLowerCase();
    typedAt = now;
    const row = usable().find((r) => r.textContent!.toLowerCase().startsWith(typed));
    row?.focus({ preventScroll: true });
    row?.scrollIntoView?.({ block: 'nearest' });
  }

  function onmousedown(e: MouseEvent) {
    const select = dropdownOf(e.target);
    if (!select || e.button !== 0) return;
    e.preventDefault();
    if (open?.select === select) return close(true);
    select.focus({ preventScroll: true });
    show(select);
  }

  function onpointerdown(e: Event) {
    if (open && e.target !== open.select && !open.list.contains(e.target as Node)) close(false);
  }

  function onkeydown(e: KeyboardEvent) {
    // Alt+F4 is the window's own.
    if (e.ctrlKey || e.metaKey || (e.altKey && e.key === 'F4')) return;
    if (!open) {
      const select = dropdownOf(e.target);
      // F4 is how Windows opens a dropdown.
      if (!select || !['Enter', ' ', 'ArrowDown', 'ArrowUp', 'F4'].includes(e.key)) return;
      e.preventDefault();
      e.stopPropagation();
      return show(select);
    }
    // Tab carries on from the button to the next control.
    if (e.key === 'Tab') return close(true);
    // Every other key belongs to the list: Escape closes it and nothing behind it.
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape' || e.key === 'F4') close(true);
    else if (e.key === 'Enter' || (e.key === ' ' && !typed)) {
      const row = doc.activeElement as HTMLElement;
      if (open.rows.includes(row)) choose(row);
    } else if (['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)) {
      typed = '';
      move(e.key);
    } else if (e.key.length === 1) search(e.key, e.timeStamp);
  }

  // The list is placed once, so anything that moves its button puts it away.
  const onscroll = (e: Event) => open && !open.list.contains(e.target as Node) && close(false);
  const away = () => close(false);

  doc.addEventListener('mousedown', onmousedown, true);
  doc.addEventListener('pointerdown', onpointerdown, true);
  doc.addEventListener('keydown', onkeydown, true);
  doc.addEventListener('scroll', onscroll, true);
  view.addEventListener('resize', away);
  view.addEventListener('blur', away);
  return () => {
    close(false);
    doc.removeEventListener('mousedown', onmousedown, true);
    doc.removeEventListener('pointerdown', onpointerdown, true);
    doc.removeEventListener('keydown', onkeydown, true);
    doc.removeEventListener('scroll', onscroll, true);
    view.removeEventListener('resize', away);
    view.removeEventListener('blur', away);
  };
}

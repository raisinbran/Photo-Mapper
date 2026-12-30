// One shared themed tooltip: opens without delay on hover and focus, closes on leave, blur,
// Escape or click. Use as `use:tooltip={'Text'}` on the control it describes. The bubble has a
// pointer aimed at the middle of the control, after the Scribe tooltip.
let tip: HTMLDivElement | null = null;
let label: Text;
let seq = 0;

function element(): HTMLDivElement {
  if (!tip) {
    tip = document.createElement('div');
    tip.className = 'pm-tooltip';
    tip.setAttribute('role', 'tooltip');
    tip.id = 'pm-tooltip';
    label = document.createTextNode('');
    const arrow = document.createElement('span');
    arrow.className = 'pm-arrow';
    arrow.setAttribute('aria-hidden', 'true');
    tip.append(label, arrow);
    document.body.append(tip);
  }
  return tip;
}

/** Space between the control and the bubble; the pointer sits in it. */
const GAP = 8;
/** The window edge the bubble keeps away from. */
const EDGE = 8;
/** The closest the pointer's middle comes to a corner of the bubble. */
const CORNER = 10;

const clamp = (v: number, min: number, max: number) => Math.min(Math.max(v, min), max);

/** `side` is `right` for a control in a column, where a bubble below would cover the next one. */
export function tooltip(node: HTMLElement, text: string, side: 'below' | 'right' = 'below') {
  let current = text;
  const id = `pm-tip-${++seq}`;
  // A wrapper's tooltip describes the button inside it.
  const described = () => node.querySelector('button, input, select') ?? node;
  const show = () => {
    // No text, no bubble: a wrapper's tooltip is only for while its control is greyed.
    if (!current) return;
    const el = element();
    element();
    label.data = current;
    el.dataset.owner = id;
    el.classList.add('open');
    const r = node.getBoundingClientRect();
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    const cx = r.left + r.width / 2;
    const cy = r.top + r.height / 2;
    let left: number;
    let top: number;
    if (side === 'right') {
      left = r.right + GAP;
      top = clamp(cy - h / 2, EDGE, window.innerHeight - h - EDGE);
      el.dataset.side = 'right';
    } else {
      left = clamp(cx - w / 2, EDGE, window.innerWidth - w - EDGE);
      const below = r.bottom + GAP + h < window.innerHeight;
      top = below ? r.bottom + GAP : r.top - GAP - h;
      el.dataset.side = below ? 'below' : 'above';
    }
    el.style.left = `${left}px`;
    el.style.top = `${top}px`;
    const along = side === 'right' ? cy - top : cx - left;
    const size = side === 'right' ? h : w;
    el.style.setProperty('--arrow-pos', `${clamp(along, Math.min(CORNER, size / 2), size - Math.min(CORNER, size / 2))}px`);
    described().setAttribute('aria-describedby', el.id);
  };
  const hide = () => {
    if (tip?.dataset.owner === id) tip.classList.remove('open');
    described().removeAttribute('aria-describedby');
  };
  const onKey = (e: KeyboardEvent) => e.key === 'Escape' && hide();
  // A greyed control takes no focus, so what wraps it does, and the reason is not hover-only.
  const reach = () =>
    queueMicrotask(() => {
      if (node.matches('button, input, select')) return;
      const greyed =
        current !== '' &&
        node.querySelector(':disabled') !== null &&
        node.querySelector('button:enabled, input:enabled, select:enabled') === null;
      if (greyed) {
        node.tabIndex = 0;
        node.setAttribute('role', 'group');
        node.setAttribute('aria-label', current);
      } else if (node.getAttribute('role') === 'group' && node.tabIndex === 0) {
        for (const a of ['tabindex', 'role', 'aria-label']) node.removeAttribute(a);
      }
    });
  reach();
  // The control can be greyed or freed without the words changing.
  const watch = new MutationObserver(reach);
  watch.observe(node, { subtree: true, childList: true, attributes: true, attributeFilter: ['disabled'] });
  node.addEventListener('pointerenter', show);
  node.addEventListener('pointerleave', hide);
  node.addEventListener('focusin', show);
  node.addEventListener('focusout', hide);
  // A keyboard press on a focused control keeps the bubble, so a change in what it says shows.
  const onClick = () => {
    hide();
    setTimeout(() => {
      if (node.isConnected && described().matches(':focus-visible')) show();
    }, 0);
  };
  node.addEventListener('click', onClick);
  node.addEventListener('keydown', onKey);
  return {
    update(next: string) {
      current = next;
      // An open bubble says the new text at once, and so does its description.
      if (!next) hide();
      else if (tip?.dataset.owner === id && tip.classList.contains('open')) show();
      reach();
    },
    destroy() {
      watch.disconnect();
      hide();
      node.removeEventListener('pointerenter', show);
      node.removeEventListener('pointerleave', hide);
      node.removeEventListener('focusin', show);
      node.removeEventListener('focusout', hide);
      node.removeEventListener('click', onClick);
      node.removeEventListener('keydown', onKey);
    },
  };
}

/** For a control in a column: `use:tooltipRight={'Text'}`. */
export const tooltipRight = (node: HTMLElement, text: string) => tooltip(node, text, 'right');

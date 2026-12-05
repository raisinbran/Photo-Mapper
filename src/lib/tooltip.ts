// One shared themed tooltip: opens without delay on hover and focus, closes on leave, blur,
// Escape or click. Use as `use:tooltip={'Text'}` on the control it describes.
let tip: HTMLDivElement | null = null;
let seq = 0;

function element(): HTMLDivElement {
  if (!tip) {
    tip = document.createElement('div');
    tip.className = 'pm-tooltip';
    tip.setAttribute('role', 'tooltip');
    tip.id = 'pm-tooltip';
    document.body.append(tip);
  }
  return tip;
}

export function tooltip(node: HTMLElement, text: string) {
  let current = text;
  const id = `pm-tip-${++seq}`;
  const show = () => {
    const el = element();
    el.textContent = current;
    el.dataset.owner = id;
    el.classList.add('open');
    const r = node.getBoundingClientRect();
    const w = el.offsetWidth;
    const left = Math.min(window.innerWidth - w - 8, Math.max(8, r.left + r.width / 2 - w / 2));
    const below = r.bottom + 6 + el.offsetHeight < window.innerHeight;
    el.style.left = `${left}px`;
    el.style.top = `${below ? r.bottom + 6 : r.top - 6 - el.offsetHeight}px`;
    node.setAttribute('aria-describedby', el.id);
  };
  const hide = () => {
    if (tip?.dataset.owner === id) tip.classList.remove('open');
    node.removeAttribute('aria-describedby');
  };
  const onKey = (e: KeyboardEvent) => e.key === 'Escape' && hide();
  node.addEventListener('pointerenter', show);
  node.addEventListener('pointerleave', hide);
  node.addEventListener('focusin', show);
  node.addEventListener('focusout', hide);
  node.addEventListener('click', hide);
  node.addEventListener('keydown', onKey);
  return {
    update(next: string) {
      current = next;
    },
    destroy() {
      hide();
      node.removeEventListener('pointerenter', show);
      node.removeEventListener('pointerleave', hide);
      node.removeEventListener('focusin', show);
      node.removeEventListener('focusout', hide);
      node.removeEventListener('click', hide);
      node.removeEventListener('keydown', onKey);
    },
  };
}

// The small picture drawn above a photo's dot. It is decorative for assistive technology (the list
// and the dot give the same access), but a pointer can hover it for the larger preview or click it
// to select the photo.

export type ThumbHandlers = {
  enter: () => void;
  leave: () => void;
  select: () => void;
};

export function buildThumbElement(url: string, h: ThumbHandlers): { el: HTMLDivElement; img: HTMLImageElement } {
  const el = document.createElement('div');
  el.className = 'pm-thumb';
  el.setAttribute('aria-hidden', 'true');
  const img = document.createElement('img');
  img.alt = '';
  img.src = url;
  el.append(img);
  el.addEventListener('mouseenter', h.enter);
  el.addEventListener('mouseleave', h.leave);
  el.addEventListener('click', (e) => {
    // The map's own click handling must not also run for this click.
    e.stopPropagation();
    h.select();
  });
  return { el, img };
}

/** Whole worlds, in degrees, between a photo's stored longitude and the copy its picture is drawn on. */
export const thumbShift = (storedLon: number, drawnLon: number): number => drawnLon - storedLon;

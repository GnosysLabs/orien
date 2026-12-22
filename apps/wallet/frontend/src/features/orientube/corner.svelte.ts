// The corner the small player was last dragged to, on this computer: top right until then.
const key = 'orien-tube-place';

export function corners() {
  let saved = '';
  try { saved = localStorage.getItem(key) ?? ''; } catch { /* the usual corner */ }
  let right = $state(!saved.includes('left')), bottom = $state(saved.includes('bottom'));
  const keep = () => { try { localStorage.setItem(key, (bottom ? 'bottom' : 'top') + ' ' + (right ? 'right' : 'left')); } catch { /* only for now */ } };
  return {
    get right() { return right; }, set right(to) { right = to; keep(); },
    get bottom() { return bottom; }, set bottom(to) { bottom = to; keep(); },
  };
}

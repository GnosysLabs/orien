// A chat may have hundreds of variable-height rows. Find the first visible
// message without measuring the whole conversation on each scroll event.
export function readingPosition(viewport: HTMLElement) {
  const list = viewport.firstElementChild as HTMLElement;
  const rows = list.children;
  const top = viewport.getBoundingClientRect().top;
  let lo = 0, hi = rows.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (rows[mid]!.getBoundingClientRect().bottom <= top) lo = mid + 1;
    else hi = mid;
  }

  // Day dividers and author bylines can disappear when two pages join.
  const row = rows[lo]?.classList.contains('day') ? rows[lo + 1] : rows[lo];
  const anchor = row?.querySelector('.bubble') ?? row;
  if (!anchor) return;
  const offset = () => anchor.getBoundingClientRect().top - list.getBoundingClientRect().top;
  const before = offset();
  const height = list.offsetHeight;
  return () => anchor.isConnected ? offset() - before : list.offsetHeight - height;
}

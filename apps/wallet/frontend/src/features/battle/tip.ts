// A small tooltip for the battle screens: shown on hover or keyboard focus
// (and on a tap, for a few seconds), placed above the element and kept on
// screen. It is moved to the wallet's root, so no scroller clips it; on a
// 1.x phone, to the root of the 2.0 page it is on (.v1-shop), whose layer
// sits over the old app and the add-on's host.

export function tip(node: HTMLElement, text: string | null | undefined) {
  let current = text, bubble: HTMLDivElement | undefined, timer: ReturnType<typeof setTimeout> | undefined;
  function show() {
    if (!current) return;
    hide();
    bubble = document.createElement('div');
    bubble.className = 'battle-tip';
    bubble.setAttribute('role', 'tooltip');
    bubble.textContent = current;
    Object.assign(bubble.style, {
      position: 'fixed', zIndex: '80', maxWidth: '260px', padding: '7px 10px', borderRadius: '9px', pointerEvents: 'none',
      background: 'var(--rail, var(--surface))', color: 'var(--ink)', border: '1px solid var(--stroke)', font: '500 12.5px/1.4 system-ui, -apple-system, sans-serif',
      boxShadow: '0 8px 24px #0006', overflowWrap: 'break-word', left: '0', top: '0', visibility: 'hidden',
    });
    (node.closest('.v1-shop') ?? node.closest('.orien') ?? document.body).append(bubble);
    const box = node.getBoundingClientRect(), own = bubble.getBoundingClientRect(), edge = 8;
    const left = Math.min(Math.max(edge, box.left + box.width / 2 - own.width / 2), innerWidth - own.width - edge);
    const above = box.top - own.height - 6;
    bubble.style.left = left + 'px';
    bubble.style.top = (above > edge ? above : box.bottom + 6) + 'px';
    bubble.style.visibility = 'visible';
  }
  function hide() {
    clearTimeout(timer);
    bubble?.remove();
    bubble = undefined;
  }
  function touch(event: PointerEvent) {
    if (event.pointerType !== 'touch') return;
    show();
    timer = setTimeout(hide, 2600);
  }
  const mouse = (event: PointerEvent) => { if (event.pointerType !== 'touch') show(); };
  // A finger "leaves" as soon as it lifts: a tapped tip stays for its few seconds.
  const leave = (event: PointerEvent) => { if (event.pointerType !== 'touch') hide(); };
  node.addEventListener('pointerenter', mouse);
  node.addEventListener('pointerleave', leave);
  node.addEventListener('pointerup', touch);
  node.addEventListener('focus', show);
  node.addEventListener('blur', hide);
  return {
    update(next: string | null | undefined) { current = next; if (bubble) { if (next) show(); else hide(); } },
    destroy() {
      hide();
      node.removeEventListener('pointerenter', mouse);
      node.removeEventListener('pointerleave', leave);
      node.removeEventListener('pointerup', touch);
      node.removeEventListener('focus', show);
      node.removeEventListener('blur', hide);
    },
  };
}

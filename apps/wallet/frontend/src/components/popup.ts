type Popup = {
  trigger: HTMLElement; close: () => void; align?: 'start' | 'end';
  position?: (panel: HTMLElement, trigger: HTMLElement) => void;
};

export function menuKey(event: KeyboardEvent & { currentTarget: HTMLButtonElement }) {
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault();
    event.currentTarget.click();
  }
}

// Move a popup to the end of the wallet's root, outside every scrolling panel.
// A fixed popup left inside a chat transcript gets clipped at the transcript's
// edges in the Mac app's WebView, so its top hides under the chat header (or
// its bottom behind the composer). The root still carries the theme and
// language, so the popup looks the same. On a 1.x phone a 2.0 page (.v1-shop)
// is its own full-screen layer over the old app: the popup stays in it, or it
// would sit behind the page.
export function lift(panel: HTMLElement) {
  (panel.closest('.v1-shop') ?? panel.closest('.orien') ?? document.body).append(panel);
  return { destroy() { panel.remove(); } };
}

// Whether the person is scrolling something outside `inside` themselves. A chat
// also scrolls on its own, to stay at the newest message whenever someone
// types or sends: that must never close what the person has open.
export function handScroll(inside: (node: Node) => boolean) {
  let last = -Infinity;
  const keys = ['PageUp', 'PageDown', 'Home', 'End', 'ArrowUp', 'ArrowDown', ' '];
  function moved(event: Event) {
    if (event instanceof KeyboardEvent && !keys.includes(event.key)) return;
    if (event.target instanceof Node && !inside(event.target)) last = performance.now();
  }
  const events = ['wheel', 'touchmove', 'keydown'];
  for (const name of events) document.addEventListener(name, moved, { capture: true, passive: true });
  return {
    recent: () => performance.now() - last < 400,
    stop() { for (const name of events) document.removeEventListener(name, moved, true); },
  };
}

// Keep popups in the wallet's theme and outside the scrolling panel's clipping area.
export function popup(panel: HTMLElement, { trigger, close, align = 'start', position }: Popup) {
  const menu = panel.getAttribute('role') === 'menu';
  function place() {
    if (position) return position(panel, trigger);
    const rect = trigger.getBoundingClientRect();
    const edge = 8, gap = 5;
    const above = rect.top - gap - edge;
    const below = window.innerHeight - rect.bottom - gap - edge;
    panel.style.setProperty('--trigger-width', rect.width + 'px');
    const up = below < Math.min(320, panel.scrollHeight + 2) && above > below;
    panel.style.maxHeight = Math.min(320, up ? above : below) + 'px';
    const left = align === 'end' ? rect.right - panel.offsetWidth : rect.left;
    panel.style.left = Math.max(edge, Math.min(left, window.innerWidth - panel.offsetWidth - edge)) + 'px';
    panel.style.top = (up ? rect.top - gap - panel.offsetHeight : rect.bottom + gap) + 'px';
  }

  function outside(event: Event) {
    if (event.target instanceof Node && !panel.contains(event.target) && !trigger.contains(event.target)) close();
  }
  const hand = handScroll(node => panel.contains(node));
  function scroll(event: Event) {
    // A text box scrolling its own words stays where it is.
    if (event.target === trigger) return;
    if (!(event.target instanceof Node) || !event.target.contains(trigger)) return;
    if (hand.recent()) close();
    // It scrolled on its own: a menu keeps to its button. The emoji picker
    // holds still, so nothing moves under the mouse mid-choice.
    else if (!position) place();
  }
  function keys(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      close();
      trigger.focus({ preventScroll: true });
    } else if (menu && ['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) {
      event.preventDefault();
      event.stopPropagation();
      const items = Array.from(panel.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:enabled'));
      if (!items.length) return;
      const index = items.findIndex(item => item === document.activeElement);
      const next = event.key === 'Home' ? 0 : event.key === 'End' ? items.length - 1
        : event.key === 'ArrowDown' ? index + 1 : index <= 0 ? items.length - 1 : index - 1;
      items[next % items.length]?.focus();
    }
  }

  place();
  const observer = new ResizeObserver(place);
  observer.observe(trigger);
  observer.observe(panel);
  if (menu) panel.querySelector<HTMLElement>('[role="menuitem"]:enabled')?.focus({ preventScroll: true });
  document.addEventListener('pointerdown', outside, true);
  document.addEventListener('focusin', outside, true);
  document.addEventListener('keydown', keys, true);
  document.addEventListener('scroll', scroll, true);
  window.addEventListener('resize', place);
  if (position) window.visualViewport?.addEventListener('resize', place);
  window.addEventListener('blur', close);
  return {
    destroy() {
      hand.stop();
      observer.disconnect();
      document.removeEventListener('pointerdown', outside, true);
      document.removeEventListener('focusin', outside, true);
      document.removeEventListener('keydown', keys, true);
      document.removeEventListener('scroll', scroll, true);
      window.removeEventListener('resize', place);
      if (position) window.visualViewport?.removeEventListener('resize', place);
      window.removeEventListener('blur', close);
    },
  };
}

// Both chat viewers center a single image in a full-screen surface. Keep the
// image under the pinch midpoint, and leave stationary long presses to Photos.
export function photoGestures(surface: HTMLElement, close: () => void) {
  let image: HTMLImageElement | null = null;
  let scale = 1, x = 0, y = 0;
  let width = 0, height = 0, imageWidth = 0, imageHeight = 0;
  let origin: ReturnType<typeof point> | undefined;
  let base = { scale, x, y };
  let dragging = false, dismissible = false;
  let suppressUntil = 0;

  function point(touches: TouchList) {
    const a = touches[0]!, b = touches[1] ?? a;
    return {
      x: (a.clientX + b.clientX) / 2 - width / 2,
      y: (a.clientY + b.clientY) / 2 - height / 2,
      distance: touches.length > 1 ? Math.max(1, Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY)) : 0,
      time: performance.now(),
    };
  }

  function paint(settle = false) {
    if (!image) return;
    image.style.transition = settle && !matchMedia('(prefers-reduced-motion: reduce)').matches
      ? 'transform 180ms ease-out, opacity 180ms ease-out' : 'none';
    image.style.transform = `translate3d(${x}px, ${y}px, 0) scale(${scale})`;
    image.style.opacity = dismissible ? String(Math.max(.4, 1 - y / height)) : '';
  }

  function reset() {
    origin = undefined;
    scale = 1;
    x = y = 0;
    if (image) {
      image.style.transform = image.style.transition = image.style.opacity = '';
      image = null;
    }
  }

  function start(e: TouchEvent) {
    // A pan from the edge belongs to the picture, not the chat's Back gesture.
    e.stopPropagation();
    if (!origin) {
      image = surface.querySelector('img');
      if (!image) return;
      width = surface.clientWidth;
      height = surface.clientHeight;
      imageWidth = image.clientWidth;
      imageHeight = image.clientHeight;
      dragging = false;
      suppressUntil = 0;
      dismissible = scale === 1;
    }
    if (e.touches.length > 1) {
      dragging = true;
      dismissible = false;
    }
    base = { scale, x, y };
    origin = point(e.touches);
  }

  function bound(offset: number, room: number) {
    const limit = Math.max(0, room / 2);
    return Math.max(-limit, Math.min(limit, offset));
  }

  function move(e: TouchEvent) {
    if (!origin || !image || !e.touches.length) return;
    const now = point(e.touches);
    const dx = now.x - origin.x, dy = now.y - origin.y;
    if (!dragging && Math.hypot(dx, dy) < 6) return;
    dragging = true;
    if (e.cancelable) e.preventDefault();
    if (dismissible) {
      y = dy > Math.abs(dx) ? dy : 0;
    } else {
      if (origin.distance && now.distance) scale = Math.min(5, Math.max(1, base.scale * now.distance / origin.distance));
      const ratio = scale / base.scale;
      x = bound(now.x - (origin.x - base.x) * ratio, imageWidth * scale - width);
      y = bound(now.y - (origin.y - base.y) * ratio, imageHeight * scale - height);
    }
    paint();
  }

  function end(e: TouchEvent) {
    if (!origin) return;
    if (e.touches.length && e.type !== 'touchcancel') {
      // Re-anchor the remaining finger without turning a pinch into a dismissal.
      start(e);
      return;
    }
    const elapsed = performance.now() - origin.time;
    origin = undefined;
    if (!dragging) return;
    suppressUntil = performance.now() + 500;
    if (dismissible && e.type === 'touchend' && (y > Math.min(110, height * .15) || (y > 45 && elapsed < 220))) {
      close();
      return;
    }
    if (scale === 1) x = y = 0;
    paint(true);
  }

  function click(e: MouseEvent) {
    // Some WebViews synthesize a click after finger-up even after a pinch.
    if (performance.now() < suppressUntil) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }

  surface.addEventListener('touchstart', start, { passive: true });
  surface.addEventListener('touchmove', move, { passive: false });
  surface.addEventListener('touchend', end);
  surface.addEventListener('touchcancel', end);
  surface.addEventListener('click', click, true);
  window.addEventListener('resize', reset);
  return {
    destroy() {
      surface.removeEventListener('touchstart', start);
      surface.removeEventListener('touchmove', move);
      surface.removeEventListener('touchend', end);
      surface.removeEventListener('touchcancel', end);
      surface.removeEventListener('click', click, true);
      window.removeEventListener('resize', reset);
      reset();
    },
  };
}

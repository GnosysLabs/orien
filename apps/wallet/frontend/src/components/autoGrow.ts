import { tick } from 'svelte';

// Keep the initial row count as the minimum. Remeasure after bound values
// change (including a loaded profile) and when a different width wraps text.
export function autoGrow(field: HTMLTextAreaElement, _value: string) {
  let width = 0;
  function fit() {
    width = field.clientWidth;
    field.style.height = 'auto';
    if (field.scrollHeight > field.clientHeight) {
      const border = field.offsetHeight - field.clientHeight;
      field.style.height = field.scrollHeight + border + 'px';
    }
  }

  // Defer writes caused by a resize until WebKit finishes its layout pass.
  let frame = 0;
  const observer = new ResizeObserver(() => {
    if (field.clientWidth !== width) {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(fit);
    }
  });
  observer.observe(field);
  void tick().then(fit);
  return {
    update() { void tick().then(fit); },
    destroy() { observer.disconnect(); cancelAnimationFrame(frame); },
  };
}

// Looks hold still while they can't be seen: what people wear keeps moving in
// rows scrolled out of sight too, and in a long chat, the feed or the shop
// that is hundreds of animations drawing every frame for nobody. A resting
// row carries `data-rest` (looks.css pauses what's inside); back in sight,
// everything carries on from where it stopped.
let observer: IntersectionObserver | undefined;

/** Rests everything that moves inside `node` while it's off screen. */
export function rests(node: HTMLElement) {
  if (typeof IntersectionObserver !== 'function') return;
  observer ??= new IntersectionObserver(entries => {
    for (const { target, isIntersecting } of entries) target.toggleAttribute('data-rest', !isIntersecting);
  }, { rootMargin: '100px' });
  observer.observe(node);
  return { destroy: () => observer!.unobserve(node) };
}

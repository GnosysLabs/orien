import { tick } from 'svelte';

/** Sets the biggest words that fit their box, whatever the language: long German
 *  words shrink before they would ever break. Measured on the page, so any script works. */
export function fit(node: HTMLElement, options: { text: string; max: number }) {
  let current = options;
  const SMALLEST = 26;
  function run() {
    const box = node.parentElement!;
    const fits = (size: number) => {
      node.style.fontSize = size + 'px';
      return node.offsetHeight <= box.clientHeight && node.scrollWidth <= box.clientWidth;
    };
    node.style.overflowWrap = 'normal';
    let low = SMALLEST, high = current.max;
    if (fits(high)) return;
    while (high - low > 1) {
      const middle = (low + high) / 2;
      if (fits(middle)) low = middle; else high = middle;
    }
    if (!fits(low)) node.style.overflowWrap = 'anywhere';
  }
  run();
  // The caption font may still be loading when a meme first shows.
  void document.fonts?.load('40px "Orien Meme"').then(run, () => {});
  return { update(next: typeof options) { current = next; void tick().then(run); } /* Once the new words are in. */ };
}

<script lang="ts">
  import { onMount } from 'svelte';

  // Resting the mouse on a reaction pill (anything marked data-zoom-emoji)
  // shows the emoji enlarged, with who reacted when that is known. It never
  // takes the mouse, so clicking the pill works as before.
  let shown = $state<{ emoji: string; who: string; top: number; left: number }>();
  let timer = 0, current: HTMLElement | null = null;
  const mark = (target: EventTarget | null) => (target instanceof Element ? target.closest<HTMLElement>('[data-zoom-emoji]') : null);
  function hide() { clearTimeout(timer); shown = undefined; current = null; }
  onMount(() => {
    if (!matchMedia('(hover: hover)').matches) return;
    const over = (event: MouseEvent) => {
      const anchor = mark(event.target);
      if (anchor === current) return;
      hide();
      if (!anchor) return;
      current = anchor;
      timer = window.setTimeout(() => {
        const rect = anchor.getBoundingClientRect(), width = 150, gap = 8;
        const left = Math.min(Math.max(gap, rect.left + rect.width / 2 - width / 2), innerWidth - width - gap);
        const top = rect.top - 108 < gap ? rect.bottom + 6 : rect.top - 108;
        shown = { emoji: anchor.dataset.zoomEmoji!, who: anchor.dataset.zoomWho ?? '', top, left };
      }, 250);
    };
    document.addEventListener('mouseover', over);
    document.addEventListener('pointerdown', hide, true);
    document.addEventListener('scroll', hide, { capture: true, passive: true });
    return () => { clearTimeout(timer); document.removeEventListener('mouseover', over); document.removeEventListener('pointerdown', hide, true); document.removeEventListener('scroll', hide, true); };
  });
</script>

{#if shown}
  <div class="zoom" role="tooltip" style:top="{shown.top}px" style:left="{shown.left}px">
    <span class="big">{shown.emoji}</span>
    {#if shown.who}<small>{shown.who}</small>{/if}
  </div>
{/if}

<style>
  .zoom { position: fixed; z-index: 30; width: 150px; min-height: 100px; padding: 10px 8px; display: grid; justify-items: center; align-content: center; gap: 6px;
    text-align: center; pointer-events: none; border: 1px solid var(--stroke); border-radius: 14px; background: var(--rail); box-shadow: 0 10px 30px #0004; }
  .big { font-size: 48px; line-height: 1.1; }
  small { color: var(--dim); font-size: 12px; line-height: 1.35; overflow-wrap: anywhere; }
</style>

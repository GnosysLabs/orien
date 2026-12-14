<script lang="ts">
  import { onMount } from 'svelte';
  import { feed } from './feed.svelte.ts';
  import Profile from './Profile.svelte';
  import { problem, type Profile as Account, type Social } from '../../services/community.ts';

  // Resting the mouse on a person's picture or name (anything marked
  // data-mp-name) opens their small profile beside it, as in 1.x. It stays
  // while the mouse is on the card or the mark, and a click still opens the card.
  type Loaded = { profile: Account; social: Social };
  const f = feed();
  const known = new Map<string, Promise<Loaded>>();
  let shown = $state<{ name: string; data?: Loaded; failed?: string; top: number; left: number }>();
  let card = $state<HTMLDivElement>();
  let wait = 0, leave = 0, current = '';

  function load(name: string) {
    const key = name.toLowerCase();
    let found = known.get(key);
    if (!found) {
      found = (async () => {
        // Outside the Community page (the chats) the feed has no board yet; read it once.
        if (!f.board) { const board = await f.call({ kind: 'board' }); if (!board || !('you' in board)) throw 'unavailable'; f.board = board; }
        const profile = await f.call({ kind: 'profile', name });
        return { profile, social: await f.call({ kind: 'social', id: profile.account.id }) };
      })();
      found.catch(() => known.delete(key));
      known.set(key, found);
      setTimeout(() => known.delete(key), 120_000);
    }
    return found;
  }
  const mark = (target: EventTarget | null) => (target instanceof Element ? target.closest<HTMLElement>('[data-mp-name]') : null);
  function close() { clearTimeout(wait); clearTimeout(leave); shown = undefined; current = ''; }
  function open(anchor: HTMLElement) {
    const name = anchor.dataset.mpName!;
    current = name;
    const rect = anchor.getBoundingClientRect();
    shown = { name, top: rect.bottom + 6, left: rect.left };
    load(name).then(data => { if (current === name && shown) { shown.data = data; place(rect); } },
      e => { if (current === name && shown) shown.failed = problem(e); });
    place(rect);
  }
  function place(rect: DOMRect) {
    queueMicrotask(() => requestAnimationFrame(() => {
      if (!shown || !card) return;
      const width = card.offsetWidth, height = card.offsetHeight, gap = 8;
      shown.left = Math.min(Math.max(gap, rect.left), innerWidth - width - gap);
      shown.top = rect.bottom + 6 + height > innerHeight - gap ? Math.max(gap, rect.top - height - 6) : rect.bottom + 6;
    }));
  }
  onMount(() => {
    // Only where a mouse can hover, and never on a narrow window (it taps instead).
    if (!matchMedia('(hover: hover)').matches) return;
    const over = (event: MouseEvent) => {
      if (card?.contains(event.target as Node)) { clearTimeout(leave); return; }
      const anchor = mark(event.target);
      if (!anchor || innerWidth < 560 || f.dialog) {
        clearTimeout(wait);
        if (shown) { clearTimeout(leave); leave = window.setTimeout(close, 260); }
        return;
      }
      clearTimeout(leave);
      if (shown && shown.name === anchor.dataset.mpName) return;
      clearTimeout(wait);
      wait = window.setTimeout(() => open(anchor), shown ? 120 : 350);
      void load(anchor.dataset.mpName!).catch(() => {});
    };
    const dismiss = (event: Event) => { if (shown && !card?.contains(event.target as Node)) close(); };
    document.addEventListener('mouseover', over);
    document.addEventListener('pointerdown', dismiss, true);
    document.addEventListener('scroll', dismiss, { capture: true, passive: true });
    document.addEventListener('keydown', event => { if (event.key === 'Escape') close(); });
    return () => {
      clearTimeout(wait); clearTimeout(leave);
      document.removeEventListener('mouseover', over);
      document.removeEventListener('pointerdown', dismiss, true);
      document.removeEventListener('scroll', dismiss, true);
    };
  });
  $effect(() => { if (f.dialog) close(); });
</script>

{#if shown}
  <div class="hover" role="dialog" aria-label={shown.name} bind:this={card} style:top="{shown.top}px" style:left="{shown.left}px"
    onmouseleave={() => { clearTimeout(leave); leave = window.setTimeout(close, 260); }}>
    {#if shown.data}<Profile {...shown.data} mini/>
    {:else if shown.failed}<p role="alert">{shown.failed}</p>
    {:else}<p role="status">…</p>{/if}
  </div>
{/if}

<style>
  .hover { position: fixed; z-index: 7; width: 320px; max-width: calc(100vw - 16px); max-height: calc(100vh - 16px); overflow: auto;
    padding: 14px 16px 16px; border: 1px solid var(--stroke); border-radius: 16px; background: var(--rail);
    box-shadow: 0 14px 44px #0005; overscroll-behavior: contain; }
  p { margin: 6px 0; color: var(--dim); font-size: 13px; }
</style>

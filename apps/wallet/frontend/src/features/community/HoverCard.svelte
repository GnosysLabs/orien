<script lang="ts">
  import { onMount } from 'svelte';
  import { feed } from './feed.svelte.ts';
  import Profile from './Profile.svelte';
  import { type Profile as Account, type Social } from '../../services/community.ts';

  // Resting the mouse on a person's picture or name (anything marked
  // data-mp-name) opens their small profile beside it, as in 1.x. It stays
  // while the mouse is on the card or the mark, and a click still opens the card.
  // Nothing shows until the profile, counts and pictures are all in, so the
  // card never pops in half empty. Loading starts the moment the mouse lands.
  type Loaded = { profile: Account; social: Social };
  const f = feed();
  const known = new Map<string, Promise<Loaded>>();
  let shown = $state<{ name: string; data: Loaded; top: number; left: number; placed?: boolean }>();
  let card = $state<HTMLDivElement>();
  let wait = 0, leave = 0, current = '';
  let board: Promise<unknown> | undefined;

  // Outside the Community page (the chats) the feed has no board yet; read it once, early.
  function ready() {
    if (f.board) return Promise.resolve();
    board ??= f.client.request(null, { kind: 'board' }).then(b => {
      if (!b || !('you' in b)) throw 'unavailable';
      f.board ??= b;
    });
    board.catch(() => board = undefined);
    return board;
  }
  // Fetch a picture and wait until it can paint, but never hold the card long for one.
  const settle = (file?: string | null) => file ? Promise.race([
    f.picture(file).then(src => { const img = new Image(); img.src = src; return img.decode(); }).catch(() => {}),
    new Promise(done => setTimeout(done, 1500)),
  ]) : undefined;
  function load(name: string, id?: number) {
    const key = name.toLowerCase();
    let found = known.get(key);
    if (!found) {
      found = (async () => {
        await ready();
        // When the face already carries the account id, read counts alongside the profile.
        const early = id ? f.call({ kind: 'social', id }) : undefined;
        early?.catch(() => {});
        const profile = await f.call({ kind: 'profile', name });
        const pictures = Promise.all([settle(profile.account.picture), settle(profile.account.banner)]);
        const social = early && profile.account.id === id ? await early : await f.call({ kind: 'social', id: profile.account.id });
        await pictures;
        return { profile, social };
      })();
      found.catch(() => known.delete(key));
      known.set(key, found);
      setTimeout(() => { if (known.get(key) === found) known.delete(key); }, 60_000);
    }
    return found;
  }
  const idOf = (anchor: HTMLElement) => Number(anchor.dataset.mpId) || undefined;
  const mark = (target: EventTarget | null) => (target instanceof Element ? target.closest<HTMLElement>('[data-mp-name]') : null);
  function close() { clearTimeout(wait); clearTimeout(leave); shown = undefined; current = ''; }
  function open(anchor: HTMLElement) {
    const name = anchor.dataset.mpName!;
    current = name;
    load(name, idOf(anchor)).then(data => {
      // Only if the mouse is still there; a failed read simply shows nothing.
      if (current !== name || !anchor.isConnected) return;
      const rect = anchor.getBoundingClientRect();
      shown = { name, data, top: rect.bottom + 6, left: rect.left };
      place(rect);
    }, () => { if (current === name) current = ''; });
  }
  function place(rect: DOMRect) {
    // Measure while invisible, then show it in its final spot.
    queueMicrotask(() => requestAnimationFrame(() => {
      if (!shown || !card) return;
      const width = card.offsetWidth, height = card.offsetHeight, gap = 8;
      shown.left = Math.min(Math.max(gap, rect.left), innerWidth - width - gap);
      shown.top = rect.bottom + 6 + height > innerHeight - gap ? Math.max(gap, rect.top - height - 6) : rect.bottom + 6;
      // One more frame lets the pictures (already fetched) take their place first.
      const placing = shown;
      requestAnimationFrame(() => { if (shown === placing) shown.placed = true; });
    }));
  }
  onMount(() => {
    // Only where a mouse can hover, and never on a narrow window (it taps instead).
    if (!matchMedia('(hover: hover)').matches) return;
    void ready().catch(() => {});
    const over = (event: MouseEvent) => {
      if (card?.contains(event.target as Node)) { clearTimeout(leave); return; }
      const anchor = mark(event.target);
      if (!anchor || innerWidth < 560 || f.dialog) {
        clearTimeout(wait);
        if (shown) { clearTimeout(leave); leave = window.setTimeout(close, 260); }
        else current = '';
        return;
      }
      clearTimeout(leave);
      if ((shown ?? current) && (shown?.name ?? current) === anchor.dataset.mpName) return;
      clearTimeout(wait);
      wait = window.setTimeout(() => open(anchor), shown ? 120 : 350);
      void load(anchor.dataset.mpName!, idOf(anchor)).catch(() => {});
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
  <div class="hover" role="dialog" aria-label={shown.name} bind:this={card} class:placed={shown.placed} style:top="{shown.top}px" style:left="{shown.left}px"
    onmouseleave={() => { clearTimeout(leave); leave = window.setTimeout(close, 260); }}>
    <Profile {...shown.data} mini/>
  </div>
{/if}

<style>
  .hover { position: fixed; z-index: 7; width: 320px; max-width: calc(100vw - 16px); max-height: calc(100vh - 16px); overflow: auto;
    padding: 0; border: 1px solid var(--stroke); border-radius: 16px; background: var(--rail);
    box-shadow: 0 14px 44px #0005; overscroll-behavior: contain; visibility: hidden; opacity: 0; }
  /* Tall enough for the whole card: no scroll box, so a Rays shop frame's wings or tail can
     stand out past its edge. The banner rounds its own corners (Profile.svelte). */
  @media (min-height: 600px) { .hover { overflow: visible; --card-corner: 15px; } }
  .placed { visibility: visible; opacity: 1; transition: opacity 0.12s ease-out; }
</style>

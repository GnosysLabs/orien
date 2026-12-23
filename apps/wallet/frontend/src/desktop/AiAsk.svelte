<script lang="ts">
  import { onMount } from 'svelte';
  import Bot from '@lucide/svelte/icons/bot';
  import Modal, { LEAVE } from '../components/Modal.svelte';
  import { askLines, askTitle } from '../features/settings/ai.ts';
  import { display } from '../preferences.svelte.ts';
  import type { Ask, AskHost } from '../services/ai.ts';

  /**
   * An AI app set to "Ask me" wants to do something (src-tauri/src/ai.rs):
   * what it is, in full, and the person's yes or no. Questions queue in
   * order. One the native side gave up on goes away by itself.
   *
   * It can come up while the person is typing or clicking elsewhere, so a
   * stray key never says yes: focus is on the dialog, not on a button, Enter
   * does nothing there, and for the first moment a click does nothing.
   */
  let { host, wait = false }: { host: AskHost; /** A password is being typed: the question holds until that is over. */ wait?: boolean } = $props();
  const view = display();
  const { t, tr } = view;
  const SETTLE = 450;

  let queue = $state.raw<Ask[]>([]);
  // The last question, kept on screen while it fades.
  let held = $state.raw<Ask>();
  let sending = $state(false);
  let frame = $state<HTMLDivElement>();
  const ask = $derived(queue[0] ?? held);
  const leaving = $derived(!queue.length && !!held);
  const lines = $derived(ask ? askLines(ask.act) : []);
  let shownAt = 0;
  $effect(() => { if (queue[0] && !wait) shownAt = performance.now(); });

  function drop(gone: (item: Ask) => boolean) {
    const last = queue[0];
    const rest = queue.filter(item => !gone(item));
    if (rest.length === queue.length) return;
    queue = rest;
    if (rest.length || !last) return;
    held = last;
    setTimeout(() => { held = undefined; }, LEAVE);
  }

  onMount(() => {
    let alive = true;
    const pause = (ms: number) => new Promise(done => setTimeout(done, ms));
    void (async () => {
      let after = 0;
      while (alive) {
        const next = await host.next(after).catch(() => undefined);
        if (!alive) break;
        if (next === undefined) await pause(1500);
        else if (next) { after = next.id; queue = [...queue, next]; }
      }
    })();
    const watch = setInterval(async () => {
      if (!queue.length || sending) return;
      const seen = queue;
      const open = await host.open().catch(() => null);
      // Only those that were there before the look: a newer one isn't in its answer.
      if (open && alive) drop(item => seen.includes(item) && !open.includes(item.id));
    }, 1000);
    return () => { alive = false; clearInterval(watch); };
  });

  async function answer(allow: boolean) {
    const current = queue[0];
    if (!current || sending) return;
    sending = true;
    try { await host.answer(current.id, allow).catch(() => {}); }
    finally { sending = false; drop(item => item.id === current.id); }
  }
  const click = (allow: boolean) => { if (performance.now() - shownAt > SETTLE) void answer(allow); };

  // A dialog of the page may be open underneath, listening for the same keys.
  function keys(event: KeyboardEvent) {
    if (!queue.length || !frame?.contains(document.activeElement)) return;
    if (event.key === 'Escape') {
      event.preventDefault(); event.stopPropagation();
      void answer(false);
    } else if (event.key === 'Tab') {
      event.preventDefault(); event.stopPropagation();
      const buttons = [...frame.querySelectorAll<HTMLButtonElement>('footer button:enabled')];
      const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
      buttons[at < 0 ? (event.shiftKey ? buttons.length - 1 : 0) : (at + 1) % buttons.length]?.focus();
    } else if (event.key === 'Enter' && event.repeat) event.preventDefault();
  }
  // The next question takes the same card: focus leaves the button just pressed.
  $effect(() => { if (queue[0] && !wait) frame?.focus({ preventScroll: true }); });
</script>

<svelte:window onkeydowncapture={keys}/>

{#if ask && !wait}
  <!-- An app set up by hand may have no name yet: "Another app". -->
  {@const title = askTitle(tr(ask.app), ask.act, view)}
  <Modal {title} close={() => click(false)} busy={sending} bare z={58} size="md" {leaving} bind:frame>
    <div class="ask">
      <header>
        <span class="glyph" aria-hidden="true"><Bot size={18}/></span>
        <div>
          <h2>{title}</h2>
          <p>{t('Nothing happens unless you allow it.')}</p>
        </div>
      </header>
      <dl>
        {#each lines as line}<div class:strong={line.strong}><dt>{t(line.label)}</dt><dd>{line.value}</dd></div>{/each}
      </dl>
      <footer>
        <button type="button" class="no" disabled={sending} onclick={() => click(false)}>{t('Don’t allow')}</button>
        <button type="button" class="yes" disabled={sending} onclick={() => click(true)}>{t('Allow')}</button>
      </footer>
    </div>
  </Modal>
{/if}

<style>
  .ask { display: flex; flex-direction: column; min-height: 0; }
  header { flex: none; display: flex; gap: 14px; align-items: flex-start; padding: 24px 24px 20px; }
  .glyph { flex: none; display: grid; place-items: center; width: 34px; height: 34px; margin-top: 1px;
    border: 1px solid var(--divider); border-radius: 9px; color: var(--quiet); }
  h2 { font-size: 16.5px; line-height: 1.3; font-weight: 640; letter-spacing: -.02em; overflow-wrap: anywhere; text-wrap: balance; }
  header p { margin-top: 4px; color: var(--dim); font-size: 13px; line-height: 1.5; }
  /* Edge-to-edge hairlines between bands; text keeps its padding. */
  dl { flex: none; }
  dl div { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: baseline; gap: 2px 20px; padding: 13px 24px; border-top: 1px solid var(--divider); }
  dt { color: var(--dim); font-size: 13px; }
  dd { margin-left: auto; text-align: right; font-size: 14.5px; font-weight: 520; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .strong dd { font-size: 17px; font-weight: 640; letter-spacing: -.01em; }
  footer { flex: none; display: grid; grid-template-columns: 1fr 1fr; border-top: 1px solid var(--divider); }
  footer button { min-height: 50px; padding: 10px 14px; font-size: 14px; }
  .no { color: var(--quiet); border-right: 1px solid var(--divider); }
  .yes { font-weight: 600; }
  footer button:enabled:hover, footer button:focus-visible { background: var(--surface); }
  .no:enabled:hover, .no:focus-visible { color: var(--ink); }
  .yes:enabled:hover, .yes:focus-visible { color: var(--accent); }
</style>

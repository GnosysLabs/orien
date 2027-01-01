<script lang="ts" module>
  // When one dialog closes, the time, so a dialog that replaces it straight
  // away (the next step, a keyed swap) keeps the backdrop still instead of
  // fading the blur out and back in.
  let closedAt = -Infinity;
  const HANDOFF = 150;
  /** How long `leaving` takes; unmount the dialog after it. */
  export const LEAVE = 180;
</script>

<script lang="ts">
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../preferences.svelte.ts';

  /**
   * The one dialog shell for the wallet: backdrop, frame, header, focus trap,
   * Esc, Enter-to-submit and motion. Content goes in the body; the footer is
   * for the primary action and a quiet secondary one. `popover` anchors a small
   * menu to a clicked button instead of centring a card. `leaving` fades the
   * backdrop and card out; unmount the dialog LEAVE ms later. `firm` is for a
   * question that a stray click must not answer: beside the card it does nothing.
   */
  let { title, subtitle, close, busy = false, size = 'md', z = 12, bare = false, popover = false, firm = false, anchor, label, submit,
    leaving = false, preparing, header, children, footer, frame = $bindable() }: {
    title: string; subtitle?: string; close: () => void; busy?: boolean; leaving?: boolean;
    z?: number; size?: 'sm' | 'md' | 'lg' | 'xl' | 'wide' | 'fit'; bare?: boolean; popover?: boolean; firm?: boolean; anchor?: { left: number; top: number; right: number; bottom: number };
    label?: string; submit?: () => void; preparing?: string;
    header?: Snippet; children: Snippet; footer?: Snippet; frame?: HTMLDivElement;
  } = $props();
  const { t } = display();
  let place = $state<{ top: number; left: number }>();
  // Took over from a dialog that just closed, or came back from leaving:
  // the backdrop is already there, so it must not fade in again.
  let steady = $state(false);
  // A delayed handoff keeps the backdrop but needs a full entrance for the new card.
  const staged = untrack(() => !!preparing);
  $effect(() => { if (leaving) steady = true; });

  function position() {
    if (!popover || !frame) return;
    const gap = 8, width = frame.offsetWidth, height = frame.offsetHeight;
    if (!anchor) { place = { top: (innerHeight - height) / 2, left: (innerWidth - width) / 2 }; return; }
    const left = Math.min(Math.max(gap, anchor.left), innerWidth - width - gap);
    const below = anchor.bottom + 6;
    place = { left, top: below + height > innerHeight - gap ? Math.max(gap, anchor.top - height - 6) : below };
  }
  function dismiss() { if (!busy) close(); }
  function keyboard(event: KeyboardEvent) {
    if (!frame || leaving) return;
    if (event.key === 'Escape') {
      event.preventDefault(); event.stopPropagation();
      dismiss();
    } else if (event.key === 'Enter' && submit && !event.shiftKey && !event.isComposing) {
      const target = event.target;
      if (target instanceof HTMLInputElement && target.type !== 'checkbox' && frame.contains(target)) {
        event.preventDefault();
        submit();
      }
    } else if (event.key === 'Tab') {
      const items = [...frame.querySelectorAll<HTMLElement>(
        'button:enabled, input:enabled, textarea:enabled, select:enabled, a[href], summary, [tabindex="0"]')]
        .filter(item => item.tabIndex >= 0 && !item.closest('[inert]') && (item.offsetParent !== null || item === document.activeElement));
      const first = items[0], last = items[items.length - 1];
      if (!items.length) { event.preventDefault(); frame.focus(); }
      else if (event.shiftKey && (document.activeElement === first || document.activeElement === frame)) { event.preventDefault(); last?.focus(); }
      else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first?.focus(); }
      else if (!frame.contains(document.activeElement)) { event.preventDefault(); first?.focus(); }
    }
  }
  onMount(() => {
    if (!popover && performance.now() - closedAt < HANDOFF) steady = true;
    const before = document.activeElement;
    document.addEventListener('keydown', keyboard, true);
    position();
    addEventListener('resize', position);
    void tick().then(() => {
      if (!frame || frame.contains(document.activeElement)) return;
      (frame.querySelector<HTMLElement>('[data-autofocus], input:enabled, textarea:enabled, footer .primary:enabled') ?? frame).focus({ preventScroll: true });
    });
    return () => {
      document.removeEventListener('keydown', keyboard, true);
      removeEventListener('resize', position);
      if (!popover) closedAt = performance.now();
      if (before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true });
    };
  });
</script>

<div class="layer" class:popover class:steady class:leaving style:z-index={z} inert={leaving}>
  {#if firm}
    <!-- The keyboard stays where it was, too. -->
    <div class="veil" aria-hidden="true" onmousedown={event => event.preventDefault()}></div>
  {:else}
    <button class="veil" class:clear={popover} tabindex="-1" aria-label={t('Close')} onclick={dismiss}></button>
  {/if}
  <div class="frame {size}" class:bare class:popover class:staged class:preparing={!!preparing} role="dialog" aria-modal="true" aria-label={label ?? title}
    aria-busy={busy} tabindex="-1" bind:this={frame}
    style:top={place ? place.top + 'px' : undefined} style:left={place ? place.left + 'px' : undefined}
    style:visibility={popover && !place ? 'hidden' : undefined}>
    {#if preparing}
      <div class="waiting"><span role="status">{preparing}</span>
        <button class="icon close" aria-label={t('Close')} onclick={dismiss}><X size={17}/></button>
      </div>
    {:else}
      {#if header}
        {@render header()}
      {:else if !bare && !popover}
        <header>
          <div class="heading">
            <h2>{title}</h2>
            {#if subtitle}<p>{subtitle}</p>{/if}
          </div>
          <button class="icon close" aria-label={t('Close')} disabled={busy} onclick={dismiss}><X size={17}/></button>
        </header>
      {/if}
      <div class="body">{@render children()}</div>
      {#if footer}<footer>{@render footer()}</footer>{/if}
    {/if}
  </div>
</div>

<style>
  .layer { position: fixed; inset: 0; display: grid; place-items: center; padding: 16px; }
  .layer.popover { display: block; padding: 0; }
  .veil { position: absolute; inset: 0; width: 100%; height: 100%; cursor: default;
    background: color-mix(in srgb, #000 56%, transparent); -webkit-backdrop-filter: blur(7px) saturate(1.1); backdrop-filter: blur(7px) saturate(1.1); }
  .veil.clear { background: transparent; -webkit-backdrop-filter: none; backdrop-filter: none; }
  .frame { position: relative; display: flex; flex-direction: column; outline: none; width: min(440px, 100%); min-width: 0; max-height: min(720px, calc(100dvh - 32px));
    background: var(--panel); color: var(--ink); border: 1px solid var(--stroke); border-radius: 22px; font-size: 13.5px;
    box-shadow: 0 1px 0 color-mix(in srgb, #fff 6%, transparent) inset, 0 30px 80px -12px #0009, 0 8px 24px -8px #0006; overscroll-behavior: contain; }
  .frame.sm { width: min(360px, 100%); }
  .frame.lg { width: min(560px, 100%); }
  .frame.xl { width: min(720px, 100%); }
  .frame.wide { width: min(1020px, 100%); }
  .frame.fit { width: fit-content; max-width: 100%; }
  .frame.popover { position: fixed; width: max-content; min-width: 200px; max-width: calc(100vw - 16px); max-height: none; padding: 6px;
    border-radius: 16px; box-shadow: 0 14px 40px -8px #0008, 0 3px 10px #0004; }
  .frame.popover .body { padding: 0; gap: 0; overflow: visible; }
  .frame.bare { padding: 0; overflow: hidden; }
  .frame.bare .body { display: flex; flex-direction: column; gap: 0; padding: 0; overflow: hidden; }
  header { display: flex; align-items: flex-start; gap: 12px; padding: 22px 22px 6px 26px; }
  .heading { flex: 1; min-width: 0; display: grid; gap: 3px; }
  h2 { font-size: 19px; line-height: 1.25; font-weight: 640; letter-spacing: -.025em; }
  .heading p { color: var(--dim); font-size: 13px; line-height: 1.45; }
  .close { flex: none; width: 32px; height: 32px; min-height: 32px; min-width: 32px; margin: -2px -6px 0 0; padding: 0; border-radius: 50%;
    background: var(--surface); color: var(--quiet); }
  .body { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; align-content: start; padding: 14px 26px 26px; overflow-y: auto; min-height: 0; }
  footer { display: grid; gap: 8px; padding: 0 26px 24px; margin-top: -4px; }
  /* The primary action is full width; a quiet text action sits below it. */
  footer :global(.action) { width: 100%; min-height: 46px; border-radius: 13px; font-size: 14.5px; font-weight: 560; }
  footer :global(.action.primary) { background: var(--ink); color: var(--background); border-color: transparent; }
  footer :global(.action.primary:enabled:hover) { background: var(--accent); color: var(--background); }
  footer :global(.action.primary:disabled) { opacity: .4; }
  footer :global(.action:not(.primary)) { border-color: transparent; background: none; color: var(--quiet); min-height: 40px; font-weight: 500; }
  footer :global(.action:not(.primary):enabled:hover) { color: var(--ink); background: var(--surface); }
  /* A leave/forget/remove action: a filled pastel red button, not grey text.
     --danger is pastel on dark themes; the text takes the page colour like primary. */
  footer :global(.action.danger:not(.primary)) { min-height: 46px; font-weight: 600; color: var(--background); background: var(--danger, #ff9d9d); border-color: transparent; }
  footer :global(.action.danger:not(.primary):enabled:hover) { color: var(--background); background: color-mix(in srgb, var(--danger, #ff9d9d) 86%, white); }
  footer :global(.action.danger:not(.primary):disabled) { opacity: .45; }
  footer :global(.pair) { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .frame :global(:is(.field, input, textarea):focus-visible) { border-color: var(--accent); }

  @media (prefers-reduced-motion: no-preference) {
    .veil:not(.clear) { animation: fade .22s ease-out both; }
    .frame { animation: rise .24s cubic-bezier(.2, .8, .2, 1) both; }
    .frame.popover { animation: pop .14s ease-out both; transform-origin: top left; }
  }
  /* A step or swap: the backdrop holds still and only the card settles. */
  .steady .veil:not(.clear) { animation: none; }
  .leaving { pointer-events: none; }
  @media (prefers-reduced-motion: no-preference) {
    .steady .frame:not(.popover, .staged) { animation: swap .18s cubic-bezier(.2, .8, .2, 1) both; }
    .layer.leaving .veil:not(.clear) { animation: leave .18s ease-in both; }
    .layer.leaving .frame { animation: leave .16s ease-in both; }
  }
  @keyframes fade { from { opacity: 0; } }
  @keyframes swap { from { transform: scale(.985); } }
  @keyframes leave { to { opacity: 0; } }
  @keyframes rise { from { opacity: 0; transform: translateY(8px) scale(.97); } }
  @keyframes pop { from { opacity: 0; transform: scale(.96); } }
  @media (max-width: 560px) {
    .layer:not(.popover) { align-items: end; padding: 0; }
    .frame:not(.popover) { width: 100%; max-height: calc(100dvh - 24px - env(safe-area-inset-top)); border-radius: 24px 24px 0 0; border-width: 0; }
    .frame:not(.popover) footer { padding-bottom: calc(22px + env(safe-area-inset-bottom)); }
    @media (prefers-reduced-motion: no-preference) {
      .frame:not(.popover) { animation: sheet .28s cubic-bezier(.2, .8, .2, 1) both; }
    }
  }
  @keyframes sheet { from { transform: translateY(40px); opacity: 0; } }
  /* Dim immediately, then run the normal entrance once the content is sized. */
  .layer .frame.preparing { animation:none; background:none; border:0; box-shadow:none; align-items:center; }
  .waiting { display:flex; align-items:center; gap:18px; background:var(--panel); border-radius:18px; padding:14px 20px; animation:fade 0s .4s both; }
  @media (prefers-reduced-motion:no-preference) {
    .waiting { animation-duration:.15s; }
  }
</style>

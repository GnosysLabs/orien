<script lang="ts">
  // The one sheet a website's request opens in: who asks, what for, and the two buttons.
  import type { Snippet } from 'svelte';
  import BadgeCheck from '@lucide/svelte/icons/badge-check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import X from '@lucide/svelte/icons/x';
  import ConnectMark from './Mark.svelte';
  import { display } from '../../preferences.svelte.ts';

  let { label, title, name, verified, back, close, children, more, actions }: {
    label: string; title?: string;
    /** The website or shop. A website also says whether WalletConnect knows it. */
    name?: string; verified?: boolean;
    /** Escape, and the phone's back. */
    back: () => void;
    /** Shows a corner button, for when there are no others. */
    close?: () => void;
    children?: Snippet; more?: Snippet; actions?: Snippet;
  } = $props();
  const { t } = display();
  let dialog: HTMLDialogElement;
  let body: HTMLElement;
  let details = $state(false);

  export function show() {
    if (dialog.open) return;
    dialog.showModal();
    // Not on the first button: nothing is picked until the person picks it.
    dialog.focus();
  }
  export function hide() { dialog?.close(); }
  export function shown() { return !!dialog?.open; }
  /** A new question starts at its top, with its details tucked away. */
  export function reset() { details = false; body?.scrollTo(0, 0); }
</script>

<dialog bind:this={dialog} class="wc-sheet" aria-label={label} tabindex="-1" data-no-i18n
  oncancel={event => { event.preventDefault(); back(); }}>
  {#if close}<button class="wc-close" aria-label={t('Close')} onclick={close}><X size={18}/></button>{/if}
  <section bind:this={body}>
    <div class="wc-who">
      {#if name}
        <span class="wc-tile" aria-hidden="true">{[...name][0]?.toUpperCase()}<i><ConnectMark size={17}/></i></span>
      {:else}<span class="wc-tile wc-plain"><ConnectMark size={32}/></span>{/if}
      {#if title}<h2>{title}</h2>{/if}
      {#if name}
        <strong class="wc-site" class:wc-unknown={verified === false}>
          {#if verified}<BadgeCheck size={17} role="img" aria-label={t('Domain matched by WalletConnect Verify')}/>
          {:else if verified === false}<TriangleAlert size={16} aria-hidden="true"/>{/if}
          <bdi>{name}</bdi>
        </strong>
      {/if}
    </div>
    {#if verified === false}<p class="wc-warning">{t('Unverified website. Only continue if you recognize this exact domain.')}</p>{/if}
    {@render children?.()}
    {#if more}
      <button class="wc-more" aria-expanded={details} onclick={() => details = !details}>
        {details ? t('Hide details') : t('Show details')}<ChevronDown size={15}/>
      </button>
      {#if details}<div class="wc-details">{@render more()}</div>{/if}
    {/if}
  </section>
  {#if actions}<div class="wc-actions">{@render actions()}</div>{/if}
</dialog>

<style>
  /* Only names every theme has, in 2.0 and in 1.x: without one of them the sheet would be see-through. */
  dialog { --wc-brand:#439cff; --wc-fill:color-mix(in srgb, var(--ink) 8%, var(--panel)); position:fixed; inset:0; margin:auto; padding:0; width:min(400px, calc(100vw - 24px)); max-width:none; max-height:calc(100% - 52px - env(safe-area-inset-top) - env(safe-area-inset-bottom)); overflow:hidden; outline:none;
    background:var(--panel); border:1px solid var(--stroke); color:var(--ink); border-radius:24px; box-shadow:0 30px 80px -12px #0009, 0 8px 24px -8px #0006; font:15px/1.45 system-ui,sans-serif; text-align:start; }
  dialog[open] { display:flex; flex-direction:column; }
  dialog::backdrop { background:#04070ea8; -webkit-backdrop-filter:blur(7px); backdrop-filter:blur(7px); }
  section { display:block; overflow:auto; padding:30px 24px 24px; overflow-wrap:anywhere; overscroll-behavior:contain; }
  .wc-who { display:grid; justify-items:center; gap:12px; margin:0 0 22px; text-align:center; }
  .wc-tile { position:relative; display:grid; place-items:center; width:60px; height:60px; border-radius:18px; background:var(--wc-fill); border:1px solid var(--stroke); font:650 25px/1 system-ui; color:var(--ink); }
  .wc-tile i { position:absolute; right:-9px; bottom:-7px; display:grid; place-items:center; width:27px; height:27px; border-radius:50%; background:var(--wc-brand); color:#fff; border:3px solid var(--panel); box-sizing:border-box; }
  .wc-tile i :global(svg) { width:14px; }
  .wc-plain { color:var(--wc-brand); }
  dialog h2 { font:660 20px/1.25 system-ui; margin:6px 0 0; letter-spacing:-.4px; color:var(--ink); }
  .wc-site { display:inline-flex; align-items:center; gap:7px; max-width:100%; box-sizing:border-box; padding:7px 13px; border-radius:18px; background:var(--wc-fill); font:600 14.5px/1.35 system-ui; }
  .wc-site :global(svg) { flex:none; color:var(--good); }
  .wc-unknown :global(svg) { color:#e39732; }
  .wc-site bdi { min-width:0; }
  .wc-actions { display:grid; grid-auto-flow:column; grid-auto-columns:minmax(0,1fr); gap:10px; flex-shrink:0; padding:16px 24px 24px; }
  section:has(+ .wc-actions) { padding-bottom:4px; }

  dialog :global(p) { color:var(--dim); font-size:14px; line-height:1.5; margin:0 0 14px; text-align:center; text-wrap:pretty; }
  dialog :global(.wc-warning) { color:var(--ink); background:color-mix(in srgb, #fba829 13%, var(--panel)); border-radius:14px; padding:11px 14px; font-size:13.5px; }
  /* One fact a line: its name, then what it is. Long ones go under their name. */
  dialog :global(.wc-rows) { margin:0 0 14px; padding:0 15px; border-radius:16px; background:var(--wc-fill); }
  dialog :global(.wc-rows > div) { display:flex; flex-wrap:wrap; justify-content:space-between; align-items:center; gap:3px 14px; padding:12px 0; font-size:14px; }
  dialog :global(.wc-rows > div + div) { border-top:1px solid color-mix(in srgb, var(--ink) 11%, transparent); }
  dialog :global(.wc-rows dt) { color:var(--dim); margin:0; }
  dialog :global(.wc-rows dd) { display:flex; align-items:center; gap:7px; min-width:0; margin:0; font-weight:600; color:var(--ink); font-variant-numeric:tabular-nums; }
  dialog :global(.wc-rows dd svg) { flex:none; color:var(--dim); }
  dialog :global(.wc-rows .wc-long) { display:block; }
  dialog :global(.wc-rows .wc-long dd) { display:block; margin-top:3px; font-weight:450; }
  dialog :global(:is(pre,code)) { display:block; margin:0; padding:0; background:none; color:var(--ink); font:13px/1.5 ui-monospace,monospace; white-space:pre-wrap; overflow-wrap:anywhere; user-select:text; -webkit-user-select:text; direction:ltr; text-align:left; }
  dialog :global(pre) { background:var(--wc-fill); border-radius:14px; padding:13px 15px; margin:0 0 14px; }
  dialog :global(.wc-amount) { display:block; margin:0 0 20px; font:680 30px/1.2 system-ui; letter-spacing:-.8px; text-align:center; font-variant-numeric:tabular-nums; }
  dialog :global(button), dialog :global(input:not([hidden])) { display:flex; justify-content:center; align-items:center; gap:8px; min-width:0; width:100%; box-sizing:border-box; border:0; border-radius:14px; background:var(--wc-fill); color:var(--ink); padding:11px 14px; min-height:46px; font:600 14.5px/1.3 system-ui; cursor:pointer; }
  dialog :global(input:not([hidden])) { border:1px solid var(--stroke); font:16px system-ui; cursor:text; margin:0 0 14px; }
  dialog :global(:is(button,input):focus-visible) { outline:2px solid var(--wc-brand); outline-offset:2px; }
  dialog :global(button:disabled) { opacity:.45; cursor:default; }
  dialog :global(button.wc-primary) { background:var(--wc-brand); color:#051427; }
  @media (hover:hover) { dialog :global(button:not(:disabled):hover) { filter:brightness(1.12); } }
  dialog button.wc-more { width:auto; min-height:36px; margin:0 auto 6px; padding:6px 12px; gap:5px; background:none; color:var(--dim); font-size:13.5px; font-weight:550; }
  .wc-more[aria-expanded=true] :global(svg) { transform:rotate(180deg); }
  .wc-details { padding-top:4px; }
  .wc-details :global(p) { font-size:13px; }
  dialog button.wc-close { position:absolute; z-index:1; top:14px; right:14px; width:32px; min-height:32px; padding:0; border-radius:50%; color:var(--dim); }
</style>

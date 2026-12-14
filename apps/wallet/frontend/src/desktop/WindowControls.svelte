<script module lang="ts">
  export interface DesktopWindow {
    isDecorated(): Promise<boolean>;
    isMaximized(): Promise<boolean>;
    minimize(): Promise<void>;
    toggleMaximize(): Promise<void>;
    close(): Promise<void>;
  }
</script>

<script lang="ts">
  import { display } from '../preferences.svelte.ts';
  import { onMount } from 'svelte';

  const { window: main }: { window: DesktopWindow } = $props();
  const { t } = display();
  let maximized = $state(false);
  const action = $derived(t(maximized ? 'Restore' : 'Maximize'));

  async function refresh() {
    maximized = await main.isMaximized();
  }
  onMount(() => { void refresh(); });
</script>

<svelte:window onresize={refresh}/>
<div class="controls" role="group" aria-label={t("Window controls")}>
  <button aria-label={t("Minimize")} title={t("Minimize")} onclick={() => main.minimize()}>
    <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M1 6.5h10"/></svg>
  </button>
  <button aria-label={action} title={action} onclick={() => main.toggleMaximize().then(refresh)}>
    <svg viewBox="0 0 12 12" aria-hidden="true">
      {#if maximized}
        <path d="M3.5 3.5v-2h7v7h-2"/><rect x="1.5" y="3.5" width="7" height="7" rx=".6"/>
      {:else}
        <rect x="1.5" y="1.5" width="9" height="9" rx="1"/>
      {/if}
    </svg>
  </button>
  <button class="close" aria-label={t("Close")} title={t("Close")} onclick={() => main.close()}>
    <svg viewBox="0 0 12 12" aria-hidden="true"><path d="m1.5 1.5 9 9m0-9-9 9"/></svg>
  </button>
</div>

<style>
  .controls { position: absolute; inset: 0 0 auto auto; z-index: 4; display: flex; align-items: center; height: 49px; color: var(--dim); }
  .controls::before { content: ''; width: 1px; height: 16px; background: var(--stroke); }
  button { display: grid; place-items: center; width: var(--window-button); height: 100%; cursor: default; }
  button:hover { background: var(--selected); color: var(--ink); }
  .close:hover { background: #c42b1c; color: white; }
  svg { width: 12px; height: 12px; fill: none; stroke: currentColor; stroke-width: 1.1; }
</style>

<script lang="ts">
  import { networkTabs } from '../../services/portfolio.ts';
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Asset, Unit } from '../../services/wallet.ts';
  import { assets, networkOf } from './panels.ts';

  let { choices, active, panelId, change, chain, switchChain }: {
    choices: readonly Asset[];
    active: Unit;
    chain?: number;
    switchChain?: (id: number) => void;
    panelId: string;
    change: (unit: Unit) => void;
  } = $props();

  const { t } = display();
  const networks = $derived(choices.filter(a => networkOf(a.unit) === a.unit));
  const selected = $derived(chain === -1 ? 'SOL' : chain ?? networkOf(active));
  function reveal(button: HTMLButtonElement) {
    button.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }
  const buttons = $state<HTMLButtonElement[]>([]);

  function navigate(event: KeyboardEvent, index: number) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const count = networks.length + (switchChain ? networkTabs.length : 0);
    let next: number;
    switch (event.key) {
      case 'ArrowLeft': next = (index + count - 1) % count; break;
      case 'ArrowRight': next = (index + 1) % count; break;
      case 'Home': next = 0; break;
      case 'End': next = count - 1; break;
      default: return;
    }
    event.preventDefault();
    buttons[next]?.focus();
    buttons[next]?.click();
  }
</script>

<div class="network-tabs" role="tablist" aria-label={t('Wallet networks')}>
  {#each networks as { unit }, index (unit)}
    <button class="network-tab" role="tab" id={panelId + '-' + unit} aria-controls={panelId}
      aria-selected={selected === unit} tabindex={selected === unit ? 0 : -1}
      aria-label={assets[unit]} title={assets[unit]} bind:this={buttons[index]}
      onkeydown={event => navigate(event, index)}
      onclick={e => { reveal(e.currentTarget); if (selected !== unit || chain === -1) change(unit); }}>
      <Mark {unit} size={19}/>
    </button>
  {/each}
  {#if switchChain}
    {#each networkTabs as item, i (item.id)}
      <button class="network-tab" role="tab" title={item.label} aria-label={item.label} aria-selected={selected === item.id} id={panelId + '-' + item.id}
        aria-controls={panelId} tabindex={selected === item.id ? 0 : -1}
        bind:this={buttons[networks.length + i]} onkeydown={event => navigate(event, networks.length + i)}
        onclick={e => { reveal(e.currentTarget); if (selected !== item.id) switchChain?.(item.id); }}>
        <Mark unit={item.logo} size={19}/>
      </button>
    {/each}
  {/if}
</div>

<style>
  .network-tabs {
    display: flex; align-self: stretch; width: max-content; max-width: 100%; min-width: 0; min-height: 44px;
    overflow-x: auto; scrollbar-width: none; overscroll-behavior-x: contain;
  }
  .network-tabs::-webkit-scrollbar { display: none; }
  .network-tabs > .network-tab {
    flex: 0 1 52px; width: 52px; min-width: 44px; padding: 0 12px;
    display: grid; place-items: center; position: relative; color: var(--dim);
  }
  .network-tab:hover, .network-tab:focus-visible { color: var(--ink); background: var(--surface); }
  .network-tab[aria-selected="true"] { color: var(--active-ink, var(--ink)); }
  .network-tab[aria-selected="true"]::after {
    content: ''; position: absolute; bottom: 0; left: 8px; right: 8px;
    height: 2px; background: var(--accent); border-radius: 2px 2px 0 0;
  }
  .network-tab:first-child { margin-inline-start: auto; }
  .network-tab:last-child { margin-inline-end: auto; }
  @media (max-width: 660px) {
    .network-tabs { order: 1; flex-basis: 100%; }
  }
</style>

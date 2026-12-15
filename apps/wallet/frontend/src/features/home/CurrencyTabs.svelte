<script lang="ts">
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Asset, Unit } from '../../services/wallet.ts';
  import { assets, networkOf } from './panels.ts';

  let { choices, active, panelId, change }: {
    choices: readonly Asset[];
    active: Unit;
    panelId: string;
    change: (unit: Unit) => void;
  } = $props();

  const { t } = display();
  const networks = $derived(choices.filter(a => networkOf(a.unit) === a.unit));
  const selected = $derived(networkOf(active));
  const buttons = $state<HTMLButtonElement[]>([]);

  function navigate(event: KeyboardEvent, index: number) {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const count = networks.length;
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

<div role="tablist" aria-label={t('Wallet networks')}>
  {#each networks as { unit }, index (unit)}
    <button role="tab" id={panelId + '-' + unit} aria-controls={panelId}
      aria-selected={selected === unit} tabindex={selected === unit ? 0 : -1}
      title={assets[unit]} bind:this={buttons[index]}
      onkeydown={event => navigate(event, index)}
      onclick={() => { if (selected !== unit) change(unit); }}>
      <Mark {unit} size={17}/>{unit === 'SOL' ? assets.SOL : unit}
    </button>
  {/each}
</div>

<style>
  [role="tablist"] { display: flex; align-self: stretch; gap: 14px; }
  button {
    display: inline-flex; gap: 7px; align-items: center; justify-content: center;
    position: relative; padding: 0 8px; color: var(--dim); font-size: 13px;
    font-weight: 530; letter-spacing: .005em; outline-offset: -4px;
  }
  button:hover { color: var(--ink); }
  button[aria-selected="true"] { color: var(--active-ink, var(--ink)); }
  button[aria-selected="true"]::after {
    content: ''; position: absolute; bottom: -1px; left: 3px; right: 3px;
    height: 2px; background: var(--accent); border-radius: 2px 2px 0 0;
  }
  button:first-child[aria-selected="true"]::after { left: var(--tab-leading-inset, 3px); }
  @media (max-width: 660px) {
    [role="tablist"] { order: 1; flex-basis: 100%; gap: 0; }
    button { flex: 1; }
  }
</style>

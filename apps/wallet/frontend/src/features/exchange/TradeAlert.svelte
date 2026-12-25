<script lang="ts">
  import { onMount } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Toast from '../../components/Toast.svelte';
  import { display } from '../../preferences.svelte.ts';

  /**
   * What the exchange, or a stopped validator, has to say while the wallet is
   * in front on a Mac, which shows no notification then: the app (alerts.rs)
   * sends it here instead, already in the person's language. The newest three
   * stay for a while. `open` goes to the Exchange, `stake` to Staking.
   */
  let { open, stake }: { open: () => void; stake: () => void } = $props();
  const { t } = display();
  const KEEP = 12_000;
  let alerts = $state<{ id: number; text: string; open: () => void }[]>([]);
  let next = 0;

  const close = (id: number) => { alerts = alerts.filter(a => a.id !== id); };
  onMount(() => {
    const timers = new Set<ReturnType<typeof setTimeout>>();
    const told = (event: Event, open: () => void) => {
      const text = (event as CustomEvent<unknown>).detail;
      if (typeof text !== 'string' || !text) return;
      const id = next++;
      alerts = [...alerts, { id, text, open }].slice(-3);
      const timer = setTimeout(() => { timers.delete(timer); close(id); }, KEEP);
      timers.add(timer);
    };
    const trade = (event: Event) => told(event, open);
    const stopped = (event: Event) => told(event, stake);
    window.addEventListener('orien-exchange-alert', trade);
    window.addEventListener('orien-staking-alert', stopped);
    return () => {
      window.removeEventListener('orien-exchange-alert', trade);
      window.removeEventListener('orien-staking-alert', stopped);
      timers.forEach(clearTimeout);
    };
  });
</script>

{#if alerts.length}
  <Toast>
    <div class="alerts" role="status">
      {#each alerts as alert (alert.id)}
        <div class="alert">
          <button class="say" onclick={() => { close(alert.id); alert.open(); }}>{alert.text}</button>
          <button class="icon" aria-label={t('Close')} onclick={() => close(alert.id)}><X size={14}/></button>
        </div>
      {/each}
    </div>
  </Toast>
{/if}

<style>
  .alerts { display: grid; gap: 8px; justify-items: center; }
  .alert { display: flex; align-items: center; gap: 6px; max-width: min(460px, 100vw - 32px); padding: 4px 6px 4px 0;
    border: 1px solid var(--stroke); border-radius: 7px; background: var(--rail); color: var(--ink); box-shadow: 0 4px 15px #0003; }
  .say { padding: 7px 4px 7px 14px; text-align: left; font-size: 13px; line-height: 1.45; }
</style>

<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { errorText, shown, type Found } from '../../services/exchange.ts';
  import { toUnits } from '../../services/staking.ts';
  import { exchangeFailure } from './copy.ts';
  import type { ExchangeSession } from './session.svelte.ts';

  let { session }: { session: ExchangeSession } = $props();
  const { t, format } = display();
  let busy = $state(false);
  let asking = $state(false);
  let password = $state('');
  let issue = $state('');
  let found = $state.raw<Found>();

  const some = (text: string) => (toUnits(text) ?? 0n) > 0n;
  async function run() {
    busy = true; issue = ''; found = undefined;
    try { found = await session.service.findFunds(asking ? password : null); password = ''; void session.refresh(); }
    catch (error) {
      const failure = exchangeFailure(errorText(error), t);
      if (failure.ask) asking = true;
      issue = failure.text;
    } finally { busy = false; }
  }
</script>

<section>
  <h2>{t('Find my funds')}</h2>
  <p>{t("Checks this wallet's one-time payment addresses for SOL left over and sends it back to the refund address.")}</p>
  {#if asking}
    <label><span>{t('Wallet password')}</span>
      <input type="password" bind:value={password} autocomplete="current-password" disabled={busy}
        onkeydown={e => { if (e.key === 'Enter') void run(); }}/></label>
  {/if}
  <button class="action" disabled={busy} onclick={run}>{#if busy}<span class="spinner"></span>{:else}{t('Find my funds')}{/if}</button>
  {#if found}
    <p class="result" role="status">
      {#if some(found.returnedSol)}{format('Found {0} SOL and sent {1} SOL back to {2}.', shown(found.foundSol), shown(found.returnedSol), found.to ?? '—')}
      {:else if some(found.foundSol)}{format('Found {0} SOL. It could not be sent back yet. Try again in a moment.', shown(found.foundSol))}
      {:else}{format('Nothing left over. {0} addresses checked.', found.scanned)}{/if}
    </p>
  {/if}
  {#if issue}<p class="result" role="alert">{issue}</p>{/if}
</section>

<style>
  section { display: grid; gap: 10px; justify-items: start; margin-top: 28px; padding-top: 20px; border-top: 1px solid var(--stroke); }
  h2 { margin: 0; font-size: 13px; font-weight: 560; }
  p { margin: 0; color: var(--dim); font-size: 12.5px; line-height: 1.55; max-width: 560px; }
  .result { padding: 10px 12px; background: var(--surface); border-radius: 8px; color: var(--quiet); overflow-wrap: anywhere; }
  label { display: grid; gap: 5px; font-size: 12.5px; color: var(--quiet); }
  input { padding: 9px 10px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 8px; color: var(--ink); font: inherit; outline: none; }
  input:focus { border-color: var(--accent); }
  .action { min-height: 36px; }
  .spinner { width: 14px; height: 14px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; display: inline-block; animation: spin .7s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>

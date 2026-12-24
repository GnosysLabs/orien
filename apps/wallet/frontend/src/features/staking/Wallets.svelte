<script lang="ts">
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import { display } from '../../preferences.svelte.ts';
  import type { Held } from '../../services/earnings.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, grouped } from '../../services/staking.ts';
  import { stakingTime } from './copy.ts';
  import type { EarningsSession } from './earnings.svelte.ts';
  import Face from './Face.svelte';
  import type { StakingSession } from './session.svelte.ts';

  /** Your stakes, wallet by wallet, once more than the open wallet has some. */
  let { session, figures, current, here, picture, unstake }: {
    session: StakingSession; figures: EarningsSession; current: string;
    /** The wallets on this device, which can unstake. */
    here: readonly string[]; picture?: Messenger['picture'];
    /** Unstakes from the wallet that holds the stake, opening it first when it's another one. */
    unstake?: (wallet: string, validator: string) => void;
  } = $props();
  const { t, format, settings } = display();
  const { when } = stakingTime(t, format);
  const mask = (text: string) => settings.hidden ? '••••' : text;
  const units = (text: string) => mask(brief(grouped(BigInt(text))));
  const groups = $derived(figures.others(current) ? figures.held() : []);
</script>

{#snippet stake(validator: string, amount: string, note: string)}
  {@const who = session.who(validator)}
  <Face name={who.name} file={who.picture} load={picture} size={32} personal={who.personal}/>
  <div><b>{who.name}</b><small>{note}</small></div>
  <span>{units(amount)} <small>ORN</small></span>
{/snippet}
{#snippet wallet(address: string, name: string, held: Held)}
  {@const local = here.includes(address)}
  <h3><b>{name}</b>{#if !local && held.behind.length}<small>{t('Unstake on the device that has this wallet.')}</small>{/if}</h3>
  <ul>
    {#if BigInt(held.own) > 0n}<li>{@render stake(address, held.own, t('Your own stake'))}</li>{/if}
    {#each held.behind as b (b.validator)}
      <li>{@render stake(b.validator, b.units, t('Staked'))}
        {#if unstake && local}<button class="action" onclick={() => unstake(address, b.validator)}>{t('Unstake')}</button>{/if}</li>
    {/each}
    {#each held.returning as r}
      <li>{@render stake(r.validator, r.units, t('Coming back') + ' · ' + when(r.hours))}</li>
    {/each}
  </ul>
{/snippet}

{#if groups.length}
  <section aria-label={t('Your stakes')}>
    <h2>{t('Your stakes')}</h2>
    {#each groups as { address, held } (address)}{@render wallet(address, figures.name(address), held)}{/each}
  </section>
{/if}
{#if figures.unread(current).length}
  <p class="note"><CircleAlert size={15}/><span>{format('Couldn’t read {0}, so the total leaves it out.', figures.unread(current).join(', '))}</span></p>
{/if}
{#if figures.partial}
  <p class="note"><CircleAlert size={15}/><span>{t('Couldn’t load the wallets linked to your profile, so the total may leave some out.')}</span></p>
{/if}

<style>
  section { padding-top: 20px; }
  h2 { margin: 0; font-size: 13px; font-weight: 560; }
  h3 { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 12px; margin: 16px 0 0; font-size: 12.5px; }
  h3 b { min-width: 0; overflow-wrap: anywhere; font-weight: 560; color: var(--quiet); }
  ul { list-style: none; margin: 4px 0 0; padding: 0; }
  li { display: flex; align-items: center; gap: 12px; min-height: 57px; padding-block: 9px; border-bottom: 1px solid var(--divider); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  li div { flex: 1; min-width: 0; display: grid; }
  li b { overflow-wrap: anywhere; font-weight: 560; }
  li > span { flex: none; font-variant-numeric: tabular-nums; }
  li > button { flex: none; }
  small { color: var(--dim); font-size: 12px; font-weight: 440; }
  .note { display: flex; align-items: flex-start; gap: 8px; margin: 14px 0 0; color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  .note :global(svg) { flex: none; margin-top: 2px; color: #f2c57c; }
  /* The calculator beside it says the same there. */
  @container (min-width: 860px) { .note { display: none; } }
</style>

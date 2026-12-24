<script lang="ts">
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import { display } from '../../preferences.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, grouped } from '../../services/staking.ts';
  import { stakingTime } from './copy.ts';
  import type { EarningsSession } from './earnings.svelte.ts';
  import Face from './Face.svelte';
  import type { StakingSession } from './session.svelte.ts';

  /** Your stakes in every wallet, a line each, once more than the open wallet has some. */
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

{#snippet about(validator: string, beside: string[], amount: string, end?: string)}
  {@const who = session.who(validator)}
  <span class="pic"><Face name={who.name} file={who.picture} load={picture} size={22} personal={who.personal}/></span>
  <!-- An operator often gives its wallet the validator's name: once is enough. -->
  {@const notes = beside.filter(text => text !== who.name)}
  <span class="who"><b>{who.name}</b> <small>{notes.join(' · ')}{#if end}<i>{notes.length ? ' · ' : ''}{end}</i>{/if}</small></span>
  <span class="sum">{units(amount)} <small>ORN</small></span>
{/snippet}

{#snippet end(text: string)}<span class="end"><small>{text}</small></span>{/snippet}

{#if groups.length}
  <section aria-label={t('Your stakes')}>
    <h2>{t('Your stakes')}</h2>
    <ul>
      {#each groups as { address, held } (address)}
        {@const name = figures.name(address)}
        {#if BigInt(held.own) > 0n}
          <li>{@render about(address, [name], held.own, t('Your validator'))}{@render end(t('Your validator'))}</li>
        {/if}
        {#each held.behind as b (b.validator)}
          {#if !here.includes(address)}
            <li>{@render about(b.validator, [name], b.units, t('On another device'))}{@render end(t('On another device'))}</li>
          {:else}
            <li>{@render about(b.validator, [name], b.units)}<span class="end">
              {#if unstake}<button class="action" onclick={() => unstake(address, b.validator)}>{t('Unstake')}</button>{/if}</span></li>
          {/if}
        {/each}
        {#each held.returning as r}
          <li>{@render about(r.validator, [name, t('Coming back')], r.units, when(r.hours))}{@render end(when(r.hours))}</li>
        {/each}
      {/each}
    </ul>
  </section>
{/if}
{#if figures.unread(current).length}
  <p class="note"><CircleAlert size={15}/><span>{format('Couldn’t read {0}, so the total leaves it out.', figures.unread(current).join(', '))}</span></p>
{/if}
{#if figures.partial}
  <p class="note"><CircleAlert size={15}/><span>{t('Couldn’t load the wallets linked to your profile, so the total may leave some out.')}</span></p>
{/if}

<style>
  section { padding-top: 20px; container: stakes / inline-size; }
  h2 { margin: 0 0 6px; font-size: 13px; font-weight: 560; }
  /* A table, so the amounts line up whatever ends the line. */
  ul { display: table; width: calc(100% + 2 * var(--gutter, 0px)); margin: 0 calc(var(--gutter, 0px) * -1); padding: 0; list-style: none; border-spacing: 0; }
  li { display: table-row; }
  li > span { display: table-cell; height: 40px; padding: 5px 0; vertical-align: middle; border-bottom: 1px solid var(--divider); }
  .pic { width: 1px; padding-left: var(--gutter, 0px); }
  .pic > :global(*) { vertical-align: middle; }
  li > .who { padding-inline: 10px 12px; overflow-wrap: anywhere; }
  .who b { margin-right: 6px; font-weight: 560; }
  .sum { width: 1px; white-space: nowrap; text-align: right; font-variant-numeric: tabular-nums; }
  li > .end { width: 1px; padding-inline: 16px var(--gutter, 0px); text-align: right; white-space: nowrap; }
  .end .action { min-height: 28px; height: 28px; padding: 0 11px; font-size: 12px; }
  i { display: none; font-style: normal; }
  small { color: var(--dim); font-size: 12px; font-weight: 440; }
  /* A phone has no room for the last column's words: they go under the name. */
  @container stakes (max-width: 480px) {
    ul { display: block; margin-bottom: 16px; }
    li { display: flex; align-items: center; min-height: 48px; padding-inline: var(--gutter, 0px); border-bottom: 1px solid var(--divider); }
    li > .pic, li > .who, li > .sum, li > .end { flex: none; width: auto; height: auto; border: 0; padding: 5px 0; }
    li > .who { flex: 1; min-width: 0; padding-inline: 10px 12px; }
    .who > * { display: block; margin: 0; line-height: 1.35; }
    i { display: inline; }
    .end small { display: none; }
    .end .action { margin-left: 12px; }
  }
  @container stakes (max-width: 310px) { .sum small { display: none; } }
  .note { display: flex; align-items: flex-start; gap: 8px; margin: 14px 0 0; color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  .note :global(svg) { flex: none; margin-top: 2px; color: #f2c57c; }
  /* The calculator beside it says the same there. */
  @container (min-width: 860px) { .note { display: none; } }
</style>

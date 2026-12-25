<script lang="ts">
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Clock from '@lucide/svelte/icons/clock';
  import { display } from '../../preferences.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { stakeLines, topStakes, type ReturnLine } from '../../services/earnings.ts';
  import { brief, grouped } from '../../services/staking.ts';
  import { stakingTime } from './copy.ts';
  import type { EarningsSession } from './earnings.svelte.ts';
  import Face from './Face.svelte';
  import type { StakingSession } from './session.svelte.ts';

  /** Your stakes in every wallet, a line each, once more than the open wallet has some. A long list shows the biggest until it is opened. */
  let { session, figures, current, here, picture, unstake }: {
    session: StakingSession; figures: EarningsSession; current: string;
    /** The wallets on this device, which can unstake. */
    here: readonly string[]; picture?: Messenger['picture'];
    /** Unstakes from the wallet that holds the stake, opening it first when it's another one. */
    unstake?: (wallet: string, validator: string) => void;
  } = $props();
  const { t, format, settings } = display();
  const { when, next } = stakingTime(t, format);
  const mask = (text: string) => settings.hidden ? '••••' : text;
  const units = (amount: bigint) => mask(brief(grouped(amount)));
  const { stakes, returning } = $derived(stakeLines(figures.others(current) ? figures.held() : []));
  const top = $derived(topStakes(stakes));
  let all = $state(false);
  let back = $state(false);
</script>

{#snippet about(validator: string, beside: string[], amount: bigint, end?: string)}
  {@const who = session.who(validator)}
  <span class="pic"><Face name={who.name} file={who.picture} load={picture} size={22} personal={who.personal}/></span>
  <!-- An operator often gives its wallet the validator's name: once is enough. -->
  {@const notes = beside.filter(text => text !== who.name)}
  <span class="who"><b>{who.name}</b> <small>{notes.join(' · ')}{#if end}<i>{notes.length ? ' · ' : ''}{end}</i>{/if}</small></span>
  <span class="sum">{units(amount)} <small>ORN</small></span>
{/snippet}

{#snippet end(text: string)}<span class="end"><small>{text}</small></span>{/snippet}

{#snippet coming(r: ReturnLine, notes: string[])}
  <li>{@render about(r.validator, notes, r.units, when(r.hours))}{@render end(when(r.hours))}</li>
{/snippet}

{#if stakes.length || returning.length}
  <section aria-label={t('Your stakes')}>
    <h2>{t('Your stakes')}</h2>
    <ul>
      {#each all ? stakes : top as s (s.wallet + s.validator + s.own)}
        {@const note = s.own ? t('Your validator') : here.includes(s.wallet) ? undefined : t('On another device')}
        <li>{@render about(s.validator, [figures.name(s.wallet)], s.units, note)}
          {#if note}{@render end(note)}{:else}<span class="end">
            {#if unstake}<button class="action" onclick={() => unstake(s.wallet, s.validator)}>{t('Unstake')}</button>{/if}</span>{/if}</li>
      {/each}
      <!-- The whole line opens; its button is what the keyboard and screen readers use. -->
      {#if top.length < stakes.length}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <li class="fold" class:open={all} onclick={() => all = !all}>
          <span class="pic"></span>
          <span class="who"><button aria-expanded={all}>{all ? t('Show less') : format('Show all {0}', stakes.length)}</button></span>
          <span class="sum"></span><span class="end"><ChevronDown size={15}/></span>
        </li>
      {/if}
      {#if returning.length === 1}
        {@render coming(returning[0]!, [figures.name(returning[0]!.wallet), t('Coming back')])}
      {:else if returning.length}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <li class="fold" class:open={back} onclick={() => back = !back}>
          <span class="pic"><Clock size={16}/></span>
          <span class="who"><button aria-expanded={back}>{t('Coming back')} ({returning.length})</button> <small><i>{next(returning[0]!.hours)}</i></small></span>
          <span class="sum">{units(returning.reduce((sum, r) => sum + r.units, 0n))} <small>ORN</small></span>
          <span class="end"><small>{next(returning[0]!.hours)}</small><ChevronDown size={15}/></span>
        </li>
        {#if back}
          {#each returning as r}{@render coming(r, [figures.name(r.wallet)])}{/each}
        {/if}
      {/if}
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
  .fold { cursor: pointer; }
  .fold button { padding: 0; font-size: inherit; font-weight: 560; color: inherit; text-align: left; }
  .fold .pic { text-align: center; color: var(--dim); }
  .fold .pic > :global(svg) { display: inline-block; }
  .fold .end > :global(svg) { display: inline-block; margin-left: 8px; vertical-align: middle; color: var(--dim); transition: transform .15s; }
  .fold.open .end > :global(svg) { transform: rotate(180deg); }
  .fold:hover :is(button, .end > :global(svg)) { color: var(--ink); }
  i { display: none; font-style: normal; }
  small { color: var(--dim); font-size: 12px; font-weight: 440; }
  /* A phone has no room for the last column's words: they go under the name. */
  @container stakes (max-width: 480px) {
    ul { display: block; margin-bottom: 16px; }
    li { display: flex; align-items: center; min-height: 48px; padding-inline: var(--gutter, 0px); border-bottom: 1px solid var(--divider); }
    li > .pic, li > .who, li > .sum, li > .end { flex: none; width: auto; height: auto; border: 0; padding: 5px 0; }
    li > .pic { width: 22px; }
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

<script lang="ts">
  import { untrack } from 'svelte';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Dropdown from '../../components/Dropdown.svelte';
  import Skeleton from '../../components/Skeleton.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { estimate, holdings, spans, stakingPool, type Holding } from '../../services/earnings.ts';
  import { shortAddress, type ExplorerRead } from '../../services/explorer.ts';
  import type { WalletManager } from '../../services/management.ts';
  import { money, ornPrice, worthMoney, worthOf } from '../../services/market.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, toUnits } from '../../services/staking.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import type { ExchangeSession } from '../exchange/session.svelte.ts';
  import { EarningsSession, ornOf } from './earnings.svelte.ts';
  import { crowdedMessage } from './copy.ts';
  import Face from './Face.svelte';
  import type { StakingSession } from './session.svelte.ts';

  /** What an amount would earn behind a validator, and what every wallet's stakes earn now. */
  let { session, snapshot, choices, read, manager, market, picture, picked = $bindable(), chosen = $bindable() }: {
    session: StakingSession; snapshot: Snapshot; choices: readonly string[]; read?: ExplorerRead; manager?: Pick<WalletManager, 'list'>;
    market?: Pick<ExchangeSession, 'money' | 'rates' | 'trades'>; picture?: Messenger['picture'];
    /** The validator asked for, and the one shown. */
    picked?: string; chosen?: string;
  } = $props();
  const { t, format, join, settings } = display();
  const figures = untrack(() => new EarningsSession(session.stakes, read, manager));
  // Read with the page: each minute, and right after staking.
  $effect(() => { void session.dir; const now = session.now; untrack(() => void figures.load(snapshot, now)); });

  const listed = $derived(session.dir?.validators ?? []);
  const pool = $derived(figures.overview && session.dir ? stakingPool(figures.overview, listed, figures.last) : null);
  const hidden = $derived(settings.hidden);
  const mask = (text: string) => hidden ? '••••' : text;

  let text = $state('1,000');
  const amount = $derived(Number(toUnits(text) ?? 0n) / 1e9);
  // Until one is picked: where this wallet already stakes, or whoever pays most for the amount.
  const validator = $derived.by(() => {
    if (picked && choices.includes(picked)) return picked;
    const held = choices.find(account => session.behind(account));
    if (held || !pool) return held ?? choices[0];
    const pays = (account: string) => estimate(pool, account, 1_000)?.hourly ?? 0;
    return [...choices].sort((a, b) => pays(b) - pays(a))[0];
  });
  $effect(() => { chosen = validator; });
  const options = $derived(choices.map(value => ({ value, label: session.who(value).name + ' · ' + (session.rate(value) ?? '—') + '%' })));
  const guess = $derived(pool && validator ? estimate(pool, validator, amount) : null);
  const crowded = $derived(guess && validator ? session.crowded(validator, toUnits(text) ?? 0n) : null);
  const held = $derived(validator ? session.behind(validator) : undefined);

  const rows = $derived(pool && figures.positions
    ? holdings(pool, listed, figures.wallets.map(w => w.address), figures.positions) : []);
  const total = $derived(rows.reduce((sum, row) => sum + row.hourly, 0));
  const walletName = (address: string) => figures.wallets.find(w => w.address === address)?.name || shortAddress(address);
  const unread = $derived(figures.wallets.filter(w => figures.positions?.[w.address] === null).map(w => walletName(w.address)));
  let all = $state(false);
  const most = 5;
  const shown = $derived(all || rows.length <= most ? rows : rows.slice(0, most));

  function worth(orn: number) {
    if (!market) return null;
    const value = worthOf('ORN', orn, market.money, market.rates, ornPrice(market.trades));
    return value === null ? null : '≈ ' + money(value, worthMoney(market.money, market.rates), settings.language);
  }
  function idle(row: Holding) {
    const member = pool?.members.find(m => m.account === row.validator);
    if (!member) return t("It isn't one of this hour's validators, so your ORN behind it earn nothing right now.");
    return member.out ? t('Voting power suspended.') : '';
  }
</script>

{#snippet pay(hourly: number | null, secret = false)}
  <dl>
    {#each spans as [label, hours]}
      {@const orn = hourly === null ? null : brief(ornOf(hourly * hours))}
      {@const value = hourly === null ? null : worth(hourly * hours)}
      <div>
        <dt>{t(label)}</dt>
        {#if orn === null}<dd><Skeleton width="92px" height="18px"/></dd>
        {:else}<dd><b>{secret ? mask(orn) : orn} <small>ORN</small></b>{#if value}<small>{secret ? mask(value) : value}</small>{/if}</dd>{/if}
      </div>
    {/each}
  </dl>
{/snippet}

<section class:both={rows.length} aria-label={t('Earnings calculator')}>
  <div class="part">
    <h2>{t('Earnings calculator')}</h2>
    {#if (figures.failed || session.dirProblem) && !pool}
      <p role="status">{t("Earnings can't be worked out right now. Try again in a moment.")}</p>
    {:else if validator || !session.dir}
      <div class="fields">
        <label class="amount">
          <input bind:value={text} inputmode="decimal" autocomplete="off" spellcheck="false" aria-label={t('Amount')} placeholder="0"/>
          <span>ORN</span>
        </label>
        {#if validator}<Dropdown label={t('Validator')} value={validator} {options} onchange={value => picked = value}/>
        {:else}<Skeleton height="38px"/>{/if}
      </div>
      {@render pay(guess ? guess.hourly : pool ? 0 : null)}
      {#if validator}
        <p>{join(format("After the validator's {0}% commission.", session.rate(validator) ?? '—'),
          held && format('Added to the {0} ORN you already have there.', mask(brief(held.amount))))}</p>
      {/if}
      {#if crowded}
        <p class="note"><CircleAlert size={15}/><span>{crowdedMessage(crowded, t, format)}</span></p>
      {/if}
    {:else}<p>{t('No validators to stake behind yet.')}</p>{/if}
  </div>
  {#if rows.length}
    <div class="part">
      <h2>{t('What you earn now')}</h2>
      {@render pay(total, true)}
      <ul>
        {#each shown as row (row.wallet + row.validator + row.kind)}
          {@const who = session.who(row.validator)}
          {@const why = idle(row)}
          <li>
            <Face name={who.name} file={who.picture} load={picture} size={32} personal={who.personal}/>
            <div>
              <b>{who.name}</b>
              <small>{walletName(row.wallet)}</small>
              <small>{row.kind === 'commission'
                ? format('Commission on {0} ORN staked behind you', mask(brief(ornOf(row.amount))))
                : row.kind === 'own' ? format('{0} ORN of your own stake', mask(brief(ornOf(row.amount))))
                : format('{0} ORN', mask(brief(ornOf(row.amount))))}</small>
              {#if why}<small class="why">{why}</small>{/if}
            </div>
            <span class="get"><b>{mask(brief(ornOf(row.hourly * 24)))}</b><small>{t('Per day')}</small></span>
          </li>
        {/each}
      </ul>
      {#if rows.length > most}<button class="more" onclick={() => all = !all}>{all ? t('Show less') : t('Show more')}</button>{/if}
      {#if unread.length}<p class="note"><CircleAlert size={15}/><span>{format('Couldn’t read {0}, so the total leaves it out.', unread.join(', '))}</span></p>{/if}
      {#if figures.partial}<p class="note"><CircleAlert size={15}/><span>{t('Couldn’t load the wallets linked to your profile, so the total may leave some out.')}</span></p>{/if}
    </div>
  {/if}
  {#if pool}<p class="fine">{t("At today's rate. It goes down as more people stake, so it isn't a promise.")}</p>{/if}
</section>

<style>
  section { display: grid; gap: 22px; align-content: start; }
  .part { display: grid; gap: 14px; align-content: start; min-width: 0; }
  /* Lines reach both edges of the sidebar, or of the page. */
  .part + .part, .fine { border-top: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding: 22px var(--gutter, 0px) 0; }
  /* On a tab of its own there can be room for both side by side. */
  @container (min-width: 640px) and (max-width: 859.98px) {
    .both { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
    .both .part + .part { border-top: 0; border-left: 1px solid var(--stroke); margin: -22px 0; padding: 22px 0 22px 22px; }
    .both .fine { grid-column: 1 / -1; }
  }
  h2 { margin: 0; font-size: 13px; font-weight: 560; }
  .fields { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 210px), 1fr)); gap: 10px; }
  .amount { display: flex; align-items: center; gap: 8px; min-height: 38px; padding: 0 12px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 8px; cursor: text; }
  .amount:focus-within { border-color: var(--accent); }
  .amount input { flex: 1; min-width: 0; width: 100%; padding: 0; background: none; border: 0; outline: none; color: var(--ink); font: inherit; font-size: 15px; font-weight: 560; font-variant-numeric: tabular-nums; }
  .amount span { color: var(--dim); font-size: 12.5px; }
  dl { display: grid; margin: 0; }
  dl div { display: flex; align-items: baseline; justify-content: space-between; gap: 14px; padding-block: 9px; border-top: 1px solid var(--divider); }
  dl div:first-child { border-top: 0; padding-top: 0; }
  dl div:last-child { padding-bottom: 0; }
  dt { color: var(--dim); }
  dd { display: grid; gap: 1px; margin: 0; text-align: right; font-variant-numeric: tabular-nums; }
  dd b { font-size: 17px; font-weight: 520; letter-spacing: -.02em; }
  dd b small { letter-spacing: 0; font-weight: 440; }
  p { margin: 0; color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  small { color: var(--dim); font-size: 12px; }
  .note { display: flex; align-items: flex-start; gap: 8px; }
  .note :global(svg) { flex: none; margin-top: 2px; color: #f2c57c; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: flex-start; gap: 12px; padding-block: 11px; border-top: 1px solid var(--divider); }
  li:last-child { padding-bottom: 0; }
  li div { flex: 1; min-width: 0; display: grid; gap: 1px; }
  li b { font-weight: 560; overflow-wrap: anywhere; }
  li div small { line-height: 1.45; overflow-wrap: anywhere; }
  .why { color: var(--quiet); }
  .get { flex: none; display: grid; gap: 1px; text-align: right; font-variant-numeric: tabular-nums; }
  .more { justify-self: start; color: var(--ink); font-size: 12px; font-weight: 600; }
</style>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import Info from '@lucide/svelte/icons/info';
  import Store from '@lucide/svelte/icons/store';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Volume from '@lucide/svelte/icons/volume-2';
  import Muted from '@lucide/svelte/icons/volume-x';
  import Phrase from '../../components/Phrase.svelte';
  import Ray from '../../components/Ray.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Rays } from '../../services/community.ts';
  import { shortAddress } from '../../services/explorer.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sample from '../looks/Sample.svelte';
  import { byId } from '../looks/looks.ts';
  import { feed } from './feed.svelte.ts';
  import { chime } from './rewards.ts';

  let { rays, dismiss, cash = false }: { rays: Rays; dismiss: Snippet; cash?: boolean } = $props();
  const f = feed();
  const { t, tr, format, lookName, settings } = display();
  let history: HTMLDivElement;
  let explaining = $state(false);
  // svelte-ignore state_referenced_locally (Opened on Cash out once; the person toggles it after.)
  let cashing = $state(cash);
  const balance = $derived(rays.balance + rays.pending);
  const room = $derived(rays.cash_out);
  let amount = $state(0);
  // Start at the most that can go, and keep within it.
  $effect(() => { if (room) amount = Math.min(Math.max(amount || room.most, room.min), Math.max(room.most, room.min)); });
  const hold = $derived(rays.hold_days ?? 3);
  const days = $derived(new Intl.DateTimeFormat(settings.language, { weekday: 'short', hour: 'numeric', minute: '2-digit' }));
  const at = (time?: number | null) => time ? days.format(new Date(time * 1000)) : '';
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  // What each kind of Ray was for, with {0} standing for who did it.
  const labels = $derived<Record<string, string>>({
    got_reaction: t('{0} reacted to your post'), got_reply: t('{0} replied to your post'), got_repost: t('{0} reposted your post'),
    got_follow: t('{0} followed you'), chat_reply: t('{0} replied to you in chat'), chat_reaction: t('{0} reacted to your message'),
    post: t('{0} posted'), reply: t('{0} replied'), streak: t('7-day streak'),
  });
  type Row =
    | { type: 'event'; row: Rays['events'][number] }
    | { type: 'payout'; row: Rays['payouts'][number] }
    | { type: 'shop'; row: NonNullable<Rays['shop']>[number] };
  const rows = $derived(([
    ...rays.events.map(row => ({ type: 'event', row }) as Row),
    ...rays.payouts.map(row => ({ type: 'payout', row }) as Row),
    ...(rays.shop ?? []).map(row => ({ type: 'shop', row }) as Row),
  ]).sort((a, b) => b.row.at - a.row.at).map(entry => ({ ...entry, date: new Date(entry.row.at * 1000) })));

  async function cashOut() {
    if (await f.cashOut(amount)) { cashing = false; f.toast(format('{0} ORN is on its way to your wallet.', numbers.format(amount / rays.rate))); }
  }

  function day(date: Date) {
    const now = new Date(f.now * 1000);
    if (date.toDateString() === now.toDateString()) return t('Today');
    const year = now.getFullYear();
    now.setDate(now.getDate() - 1);
    if (date.toDateString() === now.toDateString()) return t('Yesterday');
    return date.toLocaleDateString(settings.language, {
      month: 'short', day: 'numeric', year: date.getFullYear() === year ? undefined : 'numeric',
    });
  }

  function toggleChime() {
    f.sound = !f.sound;
    try { localStorage.setItem('rays-chime', f.sound ? 'on' : 'off'); } catch { /* Optional */ }
    chime(f.sound);
  }
</script>

<header>
  <div class="top">
    <h2><Ray size={35}/><span>{numbers.format(balance)}</span> Rays</h2>
    <button class="icon" title={t('How Rays work')} aria-label={t('How Rays work')} aria-expanded={explaining}
      onclick={() => { explaining = !explaining; if (explaining) history.scrollTop = 0; }}><Info size={16}/></button>
    <button class="icon sound" title={f.sound ? t('Chime on') : t('Chime off')} aria-label={t('Rays chime')}
      aria-pressed={f.sound} onclick={toggleChime}>
      {#if f.sound}<Volume size={16}/>{:else}<Muted size={16}/>{/if}
    </button>
    {@render dismiss()}
  </div>
  <p>{rays.reason ? tr(rays.reason) : rays.pending
    ? rays.settles ? format('{0} ready · {1} on hold until {2}', numbers.format(rays.balance), numbers.format(rays.pending), at(rays.settles))
      : format('{0} ready · {1} on hold', numbers.format(rays.balance), numbers.format(rays.pending))
    : format('{0} ready to spend or cash out', numbers.format(rays.balance))}</p>
  <div class="spend">
    <button class="action" onclick={() => f.openShop()}><Store size={15}/>{t('Shop')}</button>
    <button class="action" aria-expanded={cashing} onclick={() => { cashing = !cashing; if (cashing) history.scrollTop = 0; }}><Wallet size={15}/>{t('Cash out')}</button>
  </div>
</header>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need focus here to scroll the activity.) -->
<div class="history" bind:this={history} role="region" aria-label={t('Activity')} tabindex="0">
  {#if cashing && room}
    <section class="cash">
      <h3>{t('Cash out')}</h3>
      {#if !room.wallet}
        <p>{t('Link and verify a wallet to cash out. Rays go only to your verified wallet.')}</p>
      {:else if room.next}
        <p>{format('You can cash out once a day. Next from {0}.', at(room.next))}</p>
      {:else if room.reopens}
        <p>{format('Everyone’s cash-out budget for the week is used up. It opens again {0}.', at(room.reopens))}</p>
      {:else if room.most < room.min}
        <p>{room.week_used >= room.week_max ? format('You’ve cashed out {0} Rays in the last 7 days, the most there is.', room.week_max)
          : format('Cash out from {0} ready Rays. You have {1}.', room.min, numbers.format(Math.max(0, room.settled)))}</p>
      {:else}
        <div class="pick">
          <input type="range" min={room.min} max={room.most} step="1" bind:value={amount} aria-label={t('Rays to cash out')}
            style:--level="{room.most > room.min ? (amount - room.min) / (room.most - room.min) * 100 : 100}%"/>
          <span class="sum"><b>{amount}</b> Rays <span>{numbers.format(amount / rays.rate)} ORN</span></span>
        </div>
        <button class="action primary" disabled={f.pending.cash || amount < room.min || amount > room.most} onclick={cashOut}>
          {f.pending.cash ? t('Sending…') : format('Cash out {0} Rays', amount)}
        </button>
        {#if f.issue}<p role="alert" class="issue">{tr(f.issue)}</p>{/if}
      {/if}
      <p class="rules">{[room.wallet ? format('To {0}', shortAddress(room.wallet)) : '',
        format('{0} of {1} Rays in the last 7 days', numbers.format(room.week_used), room.week_max),
        format('from {0} Rays, once a day', room.min)].filter(Boolean).join(' · ')}</p>
    </section>
  {/if}
  {#if explaining}
    <section>
      <h3>{t('How Rays work')}</h3>
      <p>{t('Earn 3 Rays for a repost, 2 for a reply and 0.5 for a reaction on your posts. Group chat replies earn 0.5 and reactions earn 0.25.')}</p>
      <p>{t('Posting earns 1 Ray, replying earns 0.5, a new follower earns 1 and a seven-day streak earns 5.')}</p>
      <h3>{t('Limits')}</h3>
      <p>{format('Earn up to {0} Rays daily, including up to 5 from chat and 3 per person. Up to 3 posts and 10 replies count. Deleted activity doesn’t count.', rays.daily_cap)}</p>
      <h3>{t('Spending and cashing out')}</h3>
      <p>{format('New Rays are on hold for {0} days, then they’re ready. Spend ready Rays in the shop on your name’s colour, font and size, frames, chat bubbles, emblems and profile effects, or cash them out: {1} Rays equal 1 ORN.', hold, rays.rate)}</p>
      <p>{t('In the shop, click items to try them on together, then buy them with Rays or with ORN (1 ORN per Ray). You can also send them to someone as a gift.')}</p>
      <p>{format('Cash out from {0} Rays, once a day, up to {1} Rays in any 7 days, to your verified wallet. Rays spent in the shop aren’t paid out.', room?.min ?? rays.payout_min, room?.week_max ?? 250)}</p>
    </section>
  {/if}
  {#each rows as entry, i (entry.type + entry.row.id)}
    {@const date = entry.date}
    {#if date.toDateString() !== rows[i - 1]?.date.toDateString()}
      <h3 class="day">{day(date)}</h3>
    {/if}
    {#if entry.type === 'event'}
      {@const row = entry.row}
      {@const mine = row.kind === 'post' || row.kind === 'reply'}
      {@const person = mine ? f.you : row.from}
      {@const dropped = row.status === 'dropped'}
      <div class="event" class:dropped>
        {#if person}
          <Avatar name={person.name} file={person.picture} look={lookOf(person)} load={f.picture} size={36}/>
        {:else}
          <span class="symbol"><Ray size={21}/></span>
        {/if}
        <div class="description">
          <Phrase text={labels[row.kind] ?? '{0} ' + row.kind} values={[mine ? t('You') : person?.name || t('Someone')]} bold={[0]}/>
          <div class="meta">
            <time datetime={date.toISOString()}>{clock.format(date)}</time>
            {#if row.reason} · {tr(row.reason)}{:else if row.status === 'pending'} · {t('on hold')}{/if}
          </div>
        </div>
        <span class="amount" class:earned={!dropped}>{dropped ? t('Dropped') : '+' + numbers.format(row.rays)}</span>
      </div>
    {:else if entry.type === 'payout'}
      {@const row = entry.row}
      <div class="event">
        <span class="symbol"><Wallet size={17}/></span>
        <div class="description">
          <Phrase text={row.status === 'paid' ? t('Cashed out {0}') : t('Cashing out {0}')} values={[format('{0} ORN', row.orn)]} bold={[0]}/>
          <div class="meta"><time datetime={date.toISOString()}>{clock.format(date)}</time></div>
        </div>
        <span class="amount">−{numbers.format(row.rays)}</span>
      </div>
    {:else}
      {@const row = entry.row}
      {@const item = byId.get(row.item)}
      {@const what = item ? lookName(item.label) : t('an item')}
      <div class="event">
        {#if row.from}
          <Avatar name={row.from.name} file={row.from.picture} look={lookOf(row.from)} load={f.picture} size={36}/>
        {:else if item && f.you}
          <span class="symbol sample"><Sample {item} name={f.you.name} picture={f.you.picture} load={f.picture} size={36} text="Aa"/></span>
        {:else}
          <span class="symbol"><Store size={17}/></span>
        {/if}
        <div class="description">
          {#if row.from}<Phrase text={t('{0} gave you {1}')} values={[row.from.name, what]} bold={[0]}/>
          {:else if row.to}<Phrase text={t('You gave {0} {1}')} values={[row.to.name, what]} bold={[0]}/>
          {:else}<Phrase text={t('Bought {0}')} values={[what]} bold={[0]}/>{/if}
          <div class="meta"><time datetime={date.toISOString()}>{clock.format(date)}</time></div>
        </div>
        <span class="amount">{row.orn ? '−' + format('{0} ORN', row.orn) : row.rays ? '−' + numbers.format(row.rays) : row.from ? t('Gift') : t('Free')}</span>
      </div>
    {/if}
  {:else}
    <p class="empty">{t('No rewards yet')}</p>
  {/each}
</div>

<style>
  header { position: relative; z-index: 2; flex: none; padding: 22px 16px 20px 22px; border-bottom: 1px solid var(--divider);
    background: radial-gradient(ellipse 70% 160% at 0 0, #ffbd5014, transparent) var(--rail); }
  .top, .top h2, .event { display: flex; align-items: center; }
  .top { gap: 3px; }
  .top h2 { flex: 1; min-width: 0; flex-wrap: wrap; gap: 7px; font-size: 17px; letter-spacing: -.025em; }
  .top h2 span { font-size: 33px; font-weight: 600; line-height: 1.12; letter-spacing: -.045em; }
  .top .sound[aria-pressed=true] { color: var(--quiet); background: transparent; }
  .top .icon[aria-expanded=true], .top .sound[aria-pressed=true]:hover { background: var(--selected); color: var(--ink); }
  header p { margin: 6px 0 0 42px; color: var(--dim); font-size: 12.5px; }
  .spend { display: flex; gap: 6px; margin: 14px 0 0 42px; }
  .spend .action { gap: 6px; min-height: 30px; font-size: 12.5px; padding: 0 11px; }
  .spend [aria-expanded=true] { background: var(--selected); color: var(--ink); }
  .cash .pick { display: flex; align-items: center; gap: 14px; margin: 12px 0 10px; }
  .cash input { flex: 1; min-width: 0; height: 22px; cursor: pointer;
    background: linear-gradient(to right, #db9a3c var(--level), var(--selected) var(--level)) center / 100% 5px no-repeat; }
  .cash input::-webkit-slider-thumb { appearance: none; background: var(--ink); height: 15px; width: 15px; border-radius: 50%; }
  .cash input::-moz-range-thumb { border: 0; background: var(--ink); height: 15px; width: 15px; border-radius: 50%; }
  .sum { flex: none; font-size: 13px; color: var(--quiet); font-variant-numeric: tabular-nums; }
  .sum b { font-size: 19px; color: var(--ink); font-weight: 600; }
  .sum span { display: block; font-size: 11.5px; color: var(--dim); text-align: right; }
  .cash .primary { width: 100%; }
  .cash .rules { font-size: 11.5px; color: var(--dim); }
  .cash .issue { color: var(--ink); }
  .symbol.sample { overflow: hidden; font-size: 13px; }
  .history { min-height: 0; overflow-y: auto; contain: paint; overscroll-behavior: contain;
    --gutter: 24px; padding: 0 var(--gutter) 16px; }
  .history:focus-visible { box-shadow: inset 0 0 0 1px var(--accent); }
  section { margin-inline: calc(var(--gutter) * -1); padding: 18px var(--gutter); border-bottom: 1px solid var(--divider); }
  section p { margin-top: 6px; font-size: 13px; line-height: 1.5; color: var(--quiet); }
  section p + h3 { margin-top: 15px; }
  .history .day { position: sticky; top: 0; z-index: 1; background: var(--rail);
    margin-inline: calc(var(--gutter) * -1); padding: 16px var(--gutter) 6px;
    font-size: 12px; font-weight: 550; color: var(--dim); }
  .event { gap: 12px; padding: 9px 0; }
  .symbol { width: 36px; height: 36px; flex: none; display: grid; place-items: center; background: var(--surface); border-radius: 50%; }
  .description { flex: 1; min-width: 0; font-size: 13.5px; color: var(--quiet); line-height: 1.4; }
  .description :global(b) { color: var(--ink); font-weight: 570; }
  .meta { margin-top: 2px; font-size: 11.5px; color: var(--dim); }
  .history time { font-size: inherit; }
  .amount { flex: none; font-size: 13.5px; font-weight: 550; font-variant-numeric: tabular-nums; }
  .earned { color: #edc07a; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) .earned {
    color: #864d06;
  }
  .dropped .amount { color: var(--dim); font-size: 12px; font-weight: 450; }
  .history .empty { color: var(--dim); text-align: center; padding: 34px 0; }
  /* iPhone: 16 pt margins; bar buttons reach the edge. */
  :global(.phone) header { padding: 18px 6px 16px 16px; }
  :global(.phone) .spend .action { min-height: 36px; padding: 0 12px; }
  :global(.phone) .history { --gutter: 16px; }
</style>

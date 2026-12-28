<script lang="ts">
  import { grantNames } from '../crew/crew.ts';
  import type { Snippet } from 'svelte';
  import AppWindow from '@lucide/svelte/icons/app-window';
  import Info from '@lucide/svelte/icons/info';
  import Store from '@lucide/svelte/icons/store';
  import Sun from '@lucide/svelte/icons/sun';
  import Wallet from '@lucide/svelte/icons/wallet';
  import Volume from '@lucide/svelte/icons/volume-2';
  import Muted from '@lucide/svelte/icons/volume-x';
  import Megaphone from '@lucide/svelte/icons/megaphone';
  import Swords from '@lucide/svelte/icons/swords';
  import Trophy from '@lucide/svelte/icons/trophy';
  import Phrase from '../../components/Phrase.svelte';
  import Ray from '../../components/Ray.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Rays } from '../../services/community.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sample from '../looks/Sample.svelte';
  import { byId } from '../looks/looks.ts';
  import { feed } from './feed.svelte.ts';
  import { chime } from './rewards.ts';
  import Orien from '../pets/Orien.svelte';
  import { SUPER_PRICE } from '../../components/superBurst.ts';

  let { rays, dismiss }: { rays: Rays; dismiss: Snippet } = $props();
  const f = feed();
  const { t, tr, format, lookName, settings } = display();
  let history: HTMLDivElement;
  let explaining = $state(false);
  const balance = $derived(rays.balance);
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  // What each kind of Ray was for, with {0} standing for who did it.
  const labels = $derived<Record<string, string>>({
    got_reaction: t('{0} reacted to your post'), got_reply: t('{0} replied to your post'), got_repost: t('{0} reposted your post'),
    got_follow: t('{0} followed you'), chat_reply: t('{0} replied to you in chat'), chat_reaction: t('{0} reacted to your message'),
    post: t('{0} posted'), reply: t('{0} replied'), streak: t('7-day streak'),
    crew_goal: t('Crew goal met: {0}'), crew_invite: t('{0} qualified through your invite'),
    wheel: t('Lucky wheel'), battle: t('Adventure battles'), arena: t('Carnival Arena season reward'),
    trades_goal: t('Trades today'),
  });
  type Row =
    | { type: 'event'; row: Rays['events'][number] }
    | { type: 'payout'; row: Rays['payouts'][number] }
    | { type: 'shop'; row: NonNullable<Rays['shop']>[number] }
    | { type: 'pet'; row: NonNullable<Rays['pets']>[number] }
    | { type: 'super'; row: NonNullable<Rays['supers']>[number] }
    | { type: 'shout'; row: NonNullable<Rays['shouts']>[number] }
    | { type: 'spotlight'; row: NonNullable<Rays['spotlights']>[number] }
    | { type: 'app'; row: NonNullable<Rays['apps']>[number] };
  const rows = $derived(([
    ...rays.events.map(row => ({ type: 'event', row }) as Row),
    ...rays.payouts.map(row => ({ type: 'payout', row }) as Row),
    ...(rays.shop ?? []).map(row => ({ type: 'shop', row }) as Row),
    ...(rays.pets ?? []).map(row => ({ type: 'pet', row }) as Row),
    ...(rays.supers ?? []).map(row => ({ type: 'super', row }) as Row),
    ...(rays.shouts ?? []).map(row => ({ type: 'shout', row }) as Row),
    ...(rays.spotlights ?? []).map(row => ({ type: 'spotlight', row }) as Row),
    ...(rays.apps ?? []).map(row => ({ type: 'app', row }) as Row),
  ]).sort((a, b) => b.row.at - a.row.at).map(entry => ({ ...entry, date: new Date(entry.row.at * 1000) })));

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
  <p>{rays.reason ? tr(rays.reason) : format('{0} ready to spend', numbers.format(rays.balance))}</p>
  <div class="spend">
    <button class="action" onclick={() => f.openShop()}><Store size={15}/>{t('Shop')}</button>
  </div>
</header>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need focus here to scroll the activity.) -->
<div class="history" bind:this={history} role="region" aria-label={t('Activity')} tabindex="0">
  {#if explaining}
    <section>
      <h3>{t('How Rays work')}</h3>
      <p>{t('Earn 3 Rays for a repost, 2 for a reply and 0.5 for a reaction on your posts. Group chat replies earn 0.5 and reactions earn 0.25.')}</p>
      <p>{t('Posting earns 1 Ray, replying earns 0.5, a new follower earns 1 and a seven-day streak earns 5.')}</p>
      <h3>{t('Limits')}</h3>
      <p>{format('Earn up to {0} Rays daily, including up to 5 from chat and 3 per person. Up to 3 posts and 10 replies count.', rays.daily_cap)}</p>
      <h3>{t('Spending')}</h3>
      <p>{t('You can spend Rays as soon as you earn them.')}</p>
      <p>{format('A super reaction uses {0} Rays and plays a burst everyone sees.', rays.super_price ?? SUPER_PRICE)}</p>
      <p>{t('In the shop, click items to try them on together, then buy them with Rays. You can also send them to someone as a gift.')}</p>
      <p>{t('Apps can ask you to pay with Rays. They go to the app’s developer, and you say yes each time.')}</p>
    </section>
  {/if}
  {#each rows as entry, i (entry.type + entry.row.id + (entry.type === 'app' && entry.row.got ? '+' : ''))}
    {@const date = entry.date}
    {#if date.toDateString() !== rows[i - 1]?.date.toDateString()}
      <h3 class="day" data-sticky-header="rail">{day(date)}</h3>
    {/if}
    {#if entry.type === 'event'}
      {@const row = entry.row}
      {@const mine = row.kind === 'post' || row.kind === 'reply' || row.kind === 'crew_goal'}
      {@const wheel = row.kind === 'wheel'}
      {@const battle = row.kind === 'battle'}
      {@const arena = row.kind === 'arena'}
      {@const person = wheel || battle || arena ? undefined : mine ? f.you : row.from}
      {@const dropped = row.status === 'dropped'}
      <div class="event" class:dropped>
        {#if person}
          <Avatar name={person.name} file={person.picture} look={lookOf(person)} load={f.picture} size={36}/>
        {:else if wheel}
          <!-- Won on the lucky wheel in Messages: its little wheel. -->
          <span class="symbol"><svg class="wheel" viewBox="-52 -52 104 104" aria-hidden="true"><circle r="49" fill="#2a1d06"/><circle r="45.5" fill="none" stroke="#f2c94c" stroke-width="7"/><path d="M0 0L0 -40A40 40 0 0 1 34.64 -20Z" fill="#f2c94c"/><path d="M0 0L34.64 -20A40 40 0 0 1 34.64 20Z" fill="#e8404a"/><path d="M0 0L34.64 20A40 40 0 0 1 0 40Z" fill="#4f8cff"/><path d="M0 0L0 40A40 40 0 0 1 -34.64 20Z" fill="#3fbf7f"/><path d="M0 0L-34.64 20A40 40 0 0 1 -34.64 -20Z" fill="#a66bff"/><path d="M0 0L-34.64 -20A40 40 0 0 1 0 -40Z" fill="#0d0904"/><circle r="40" fill="none" stroke="#f7d774" stroke-width="1.5"/><circle r="9" fill="#f2c94c" stroke="#7a4f0e" stroke-width="1.5"/></svg></span>
        {:else if battle}
          <!-- Won in the Orienverse adventure, Back Through the Checkpoints. -->
          <span class="symbol battle"><Swords size={19}/></span>
        {:else if arena}
          <!-- The Carnival Arena's Rays for a finished season. -->
          <span class="symbol battle"><Trophy size={19}/></span>
        {:else}
          <span class="symbol"><Ray size={21}/></span>
        {/if}
        <div class="description">
          <Phrase text={labels[row.kind] ?? '{0} ' + row.kind} values={[row.kind === 'crew_goal' ? t(grantNames[(row.target % 10) - 1] ?? 'Crew') : mine ? t('You') : person?.name || t('Someone')]} bold={[0]}/>
          <div class="meta">
            <time datetime={date.toISOString()}>{clock.format(date)}</time>
            {#if row.reason} · {tr(row.reason)}{/if}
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
    {:else if entry.type === 'super'}
      {@const row = entry.row}
      <div class="event">
        <span class="symbol"><span class="super-mark"></span></span>
        <div class="description">
          <span>{format('Super reaction {0}', row.emoji)}</span>
          <div class="meta"><time datetime={date.toISOString()}>{clock.format(date)}</time></div>
        </div>
        <span class="amount">{row.rays ? '−' + numbers.format(row.rays) : t('Free')}</span>
      </div>
    {:else if entry.type === 'pet'}
      {@const row = entry.row}
      <div class="event">
        <span class="symbol"><Orien size={22} egg="still"/></span>
        <div class="description">
          {#if row.kind === 'adopt'}<span>{t('Adopted an Orien')}</span>
          {:else if row.kind === 'nest'}<span>{t('Started a nest')}</span>
          {:else if row.kind === 'house'}<span>{t('Bought an extra house')}</span>
          {:else}<Phrase text={t('Bought {0}')} values={[row.meals === 1 ? t('1 day of food') : format('{0} days of food', row.meals)]} bold={[0]}/>{/if}
          <div class="meta"><time datetime={date.toISOString()}>{clock.format(date)}</time></div>
        </div>
        <span class="amount">−{numbers.format(row.rays)}</span>
      </div>
    {:else if entry.type === 'shout'}
      {@const row = entry.row}
      {@const said = row.body}
      <div class="event">
        <span class="symbol shout"><Megaphone size={17}/></span>
        <div class="description">
          <span>{t('Shouted in the group chat')}</span>
          {#if said}<p class="said selectable" dir="auto">{said}</p>{/if}
          <div class="meta"><time datetime={date.toISOString()}>{clock.format(date)}</time></div>
        </div>
        <span class="amount">{row.rays ? '−' + numbers.format(row.rays) : t('Free')}</span>
      </div>
    {:else if entry.type === 'spotlight'}
      {@const row = entry.row}
      <div class="event">
        <span class="symbol lit"><Sun size={17}/></span>
        <div class="description">
          <span>{format('Spotlight · {0} h', row.hours)}</span>
          <div class="meta"><time datetime={date.toISOString()}>{clock.format(date)}</time></div>
        </div>
        <span class="amount">{row.rays ? '−' + numbers.format(row.rays) : t('Free')}</span>
      </div>
    {:else if entry.type === 'app'}
      {@const row = entry.row}
      <div class="event">
        <span class="symbol"><AppWindow size={17}/></span>
        <div class="description">
          <Phrase text={row.got ? t('Someone paid in {0}') : t('Paid in {0}')} values={[row.name]} bold={[0]}/>
          {#if row.item}<p class="said selectable" dir="auto">{row.item}</p>{/if}
          <div class="meta"><time datetime={date.toISOString()}>{clock.format(date)}</time></div>
        </div>
        <span class="amount" class:earned={row.got}>{(row.got ? '+' : '−') + numbers.format(row.rays)}</span>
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
  .symbol.sample { overflow: hidden; font-size: 13px; }
  .symbol .super-mark { font-size: 17px; }
  .symbol.lit { color: #db9a3c; }
  .history { min-height: 0; overflow-y: auto; contain: paint; overscroll-behavior: contain;
    --gutter: 24px; padding: 0 var(--gutter) 16px; }
  .history:focus-visible { box-shadow: inset 0 0 0 1px var(--accent); }
  section { margin-inline: calc(var(--gutter) * -1); padding: 18px var(--gutter); border-bottom: 1px solid var(--divider); }
  section p { margin-top: 6px; font-size: 13px; line-height: 1.5; color: var(--quiet); }
  section p + h3 { margin-top: 15px; }
  .history .day { margin-inline: calc(var(--gutter) * -1); padding: 16px var(--gutter) 6px;
    font-size: 12px; font-weight: 550; color: var(--dim); }
  .event { gap: 12px; padding: 9px 0; }
  .symbol { width: 36px; height: 36px; flex: none; display: grid; place-items: center; background: var(--surface); border-radius: 50%; }
  .symbol .wheel { width: 26px; height: 26px; display: block; }
  .symbol.battle { color: #1f2a52; background: linear-gradient(150deg, #e6eeff, #b9c9ff); }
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
  /* A shout's words, or what an app was paid for, in full under what it was. */
  .symbol.shout { color: #edc07a; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) .symbol.shout {
    color: #864d06;
  }
  .said { margin-top: 2px; font-size: 12.5px; color: var(--quiet); white-space: pre-wrap; overflow-wrap: anywhere; }
  .history .empty { color: var(--dim); text-align: center; padding: 34px 0; }
  /* iPhone: 16 pt margins; bar buttons reach the edge. */
  :global(.phone) header { padding: 18px 6px 16px 16px; }
  :global(.phone) .spend .action { min-height: 36px; padding: 0 12px; }
  :global(.phone) .history { --gutter: 16px; }
</style>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import Info from '@lucide/svelte/icons/info';
  import Volume from '@lucide/svelte/icons/volume-2';
  import Muted from '@lucide/svelte/icons/volume-x';
  import Ray from '../../components/Ray.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Rays } from '../../services/community.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { feed } from './feed.svelte.ts';
  import { chime } from './rewards.ts';

  let { rays, dismiss }: { rays: Rays; dismiss: Snippet } = $props();
  const f = feed();
  const { t, settings } = display();
  let history: HTMLDivElement;
  let explaining = $state(false);
  const balance = $derived(rays.balance + rays.pending);
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));
  const labels: Record<string, string> = {
    got_reaction: 'reacted to your post', got_reply: 'replied to your post', got_repost: 'reposted your post',
    got_follow: 'followed you', chat_reply: 'replied to you in chat', chat_reaction: 'reacted to your message',
    post: 'posted', reply: 'replied', streak: '7-day streak',
  };
  const rows = $derived([...rays.events, ...rays.payouts].sort((a, b) => b.at - a.at)
    .map(row => ({ row, date: new Date(row.at * 1000) })));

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
    <button class="icon" title="How Rays work" aria-label="How Rays work" aria-expanded={explaining}
      onclick={() => { explaining = !explaining; if (explaining) history.scrollTop = 0; }}><Info size={16}/></button>
    <button class="icon sound" title={f.sound ? 'Chime on' : 'Chime off'} aria-label={t('Rays chime')}
      aria-pressed={f.sound} onclick={toggleChime}>
      {#if f.sound}<Volume size={16}/>{:else}<Muted size={16}/>{/if}
    </button>
    {@render dismiss()}
  </div>
  <p>{rays.reason || (balance < rays.payout_min
    ? numbers.format(rays.payout_min - balance) + (rays.payout_min - balance === 1 ? ' Ray' : ' Rays') + ' to your next payout'
    : rays.estimate + ' ORN estimated for Sunday')}</p>
</header>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (Keyboard users need focus here to scroll the activity.) -->
<div class="history" bind:this={history} role="region" aria-label={t('Activity')} tabindex="0">
  {#if explaining}
    <section>
      <h3>How Rays work</h3>
      <p>Earn 3 Rays for a repost, 2 for a reply and 0.5 for a reaction on your posts. Group chat replies earn 0.5 and reactions earn 0.25.</p>
      <p>Posting earns 1 Ray, replying earns 0.5, a new follower earns 1 and a seven-day streak earns 5.</p>
      <h3>Limits and payouts</h3>
      <p>Earn up to {rays.daily_cap} Rays daily, including up to 5 from chat and 3 per person. Up to 3 posts and 10 replies count. Deleted activity doesn’t count.</p>
      <p>Payouts start at {rays.payout_min} Rays and run on Sundays at 00:00 UTC. {rays.rate} Rays equal 1 ORN.</p>
    </section>
  {/if}
  {#each rows as { row, date }, i (('kind' in row ? 'event' : 'payout') + row.id)}
    {@const mine = 'kind' in row && (row.kind === 'post' || row.kind === 'reply')}
    {@const person = mine ? f.you : 'kind' in row ? row.from : null}
    {@const dropped = row.status === 'dropped'}
    {#if date.toDateString() !== rows[i - 1]?.date.toDateString()}
      <h3 class="day">{day(date)}</h3>
    {/if}
    <div class="event" class:dropped>
      {#if person}
        <Avatar name={person.name} file={person.picture} load={f.picture} size={36}/>
      {:else}
        <span class="symbol"><Ray size={21}/></span>
      {/if}
      <div class="description">
        {#if 'kind' in row}
          {#if mine}<b>{t('You')}</b>
          {:else if row.kind !== 'streak'}<b>{person?.name || 'Someone'}</b>{/if}
          {labels[row.kind] || row.kind}
        {:else}
          {row.status === 'paid' ? 'Paid' : 'Paying'} <b>{row.orn} ORN</b>
        {/if}
        <div class="meta">
          <time datetime={date.toISOString()}>{clock.format(date)}</time>
          {#if 'kind' in row && row.reason} · {row.reason}{/if}
        </div>
      </div>
      <span class="amount" class:earned={'kind' in row && !dropped}>
        {dropped ? 'Dropped' : ('kind' in row ? '+' : '−') + numbers.format(row.rays)}
      </span>
    </div>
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
  .description b { color: var(--ink); font-weight: 570; }
  .meta { margin-top: 2px; font-size: 11.5px; color: var(--dim); }
  .history time { font-size: inherit; }
  .amount { flex: none; font-size: 13.5px; font-weight: 550; font-variant-numeric: tabular-nums; }
  .earned { color: #edc07a; }
  :global(.orien:is([data-theme="sakura"], [data-theme="riviera"], [data-theme="groove"], [data-theme="citrus"], [data-theme="drift"])) .earned {
    color: #864d06;
  }
  .dropped .amount { color: var(--dim); font-size: 12px; font-weight: 450; }
  .history .empty { color: var(--dim); text-align: center; padding: 34px 0; }
</style>

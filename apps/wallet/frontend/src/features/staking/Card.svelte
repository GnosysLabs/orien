<script lang="ts">
  import type { Snippet } from 'svelte';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Clock from '@lucide/svelte/icons/clock';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, failing, grouped, site, when } from '../../services/staking.ts';
  import Avatar from '../messages/Avatar.svelte';
  import type { StakingSession } from './session.svelte.ts';

  let { session, picture, account, amount, fresh, notes = [], yours = false, acts, openLink, own }: {
    session: StakingSession; picture?: Messenger['picture']; account: string; amount?: string | null; fresh?: string | null;
    notes?: string[]; yours?: boolean; acts?: Snippet; openLink?: (url: string) => void; own?: () => void;
  } = $props();
  const listed = $derived(session.listed(account));
  const who = $derived(session.who(account));
  const net = $derived(session.net(account));
  const size = $derived(listed ? BigInt(listed.own_stake || '0') + BigInt(listed.staked_behind || '0') : 0n);
  const reasons = $derived.by(() => {
    const list = (listed?.checks ?? []).filter(c => !c.ok).map(c => failing[c.id] ?? c.says);
    if (listed && !list.length && session.dir && !session.dir.open) list.push("Staking hasn't opened yet.");
    return [...list, ...notes];
  });
  const earned = $derived(amount || yours ? session.earned(account) : 0n);
  const rate = $derived(session.rate(account));
  let open = $state(false);
  let tall = $state(false);
  let words = $state<HTMLElement>();
  $effect(() => { who.bio; if (words) tall = words.scrollHeight > words.clientHeight + 1; });
</script>

<article class:off={listed ? !listed.stakeable : false}>
  <div class="who">
    <Avatar name={who.name} file={who.picture} load={picture} size={44}/>
    <div class="name">
      <b>{who.name}</b>
      <small class="bio" class:open bind:this={words}>{who.bio || (who.named ? '' : '')}</small>
      {#if who.bio && (tall || open)}<button class="more" onclick={() => open = !open}>{open ? 'Show less' : 'Show more'}</button>{/if}
      {#if !who.bio && who.operator}<small>Run by {who.operator}</small>{/if}
    </div>
    {#if amount}<div class="amount"><b>{brief(amount)}</b><small>ORN</small></div>{/if}
  </div>
  {#if listed || net}
    <dl>
      <div><dt>Commission</dt><dd>{listed && !listed.commission_set ? 'Not set' : (rate ?? '—') + '%'}</dd></div>
      {#if listed}<div><dt>Staked</dt><dd>{brief(grouped(size))}</dd></div><div><dt>Backers</dt><dd>{listed.backers}</dd></div>{/if}
      {#if earned > 0n}<div><dt>Earned</dt><dd>{brief(grouped(earned))}</dd></div>{/if}
    </dl>
  {/if}
  {#if who.website}
    <p class="site">Website <button class="link" title={who.website} onclick={() => openLink?.(who.website!)}>{site(who.website)}</button></p>
  {/if}
  {#if fresh}<p class="note"><Clock size={14}/><span>{brief(fresh)} ORN of this starts earning next hour.</span></p>{/if}
  {#if net?.raise}<p class="note warn"><CircleAlert size={14}/><span>Its commission rises to {net.raise.percent}% {when(net.raise.hours)}</span></p>{/if}
  {#if reasons.length}
    {#each reasons as reason}<p class="note warn"><CircleAlert size={14}/><span>{reason}</span></p>{/each}
  {:else if listed}
    <p class="note good"><CircleCheck size={14}/><span>Passes every check</span></p>
  {/if}
  {#if acts || own}
    <div class="acts">{#if own}<button class="action" onclick={own}>Manage</button>{/if}{@render acts?.()}</div>
  {/if}
</article>

<style>
  article { display: grid; gap: 12px; padding: 16px 18px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 10px; }
  article.off { opacity: .72; }
  .who { display: flex; align-items: flex-start; gap: 12px; }
  .name { min-width: 0; flex: 1; display: grid; gap: 2px; justify-items: start; }
  .name b { font-size: 14px; font-weight: 560; letter-spacing: -.01em; }
  .bio { color: var(--dim); font-size: 12.5px; line-height: 1.45; display: -webkit-box; line-clamp: 2; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; white-space: pre-wrap; }
  .bio.open { line-clamp: unset; -webkit-line-clamp: unset; }
  .bio:empty { display: none; }
  .more, .link { color: var(--accent); font-size: 12px; }
  .more:hover, .link:hover { text-decoration: underline; }
  .amount { text-align: right; flex: none; }
  .amount b { display: block; font-size: 18px; font-weight: 520; letter-spacing: -.03em; font-variant-numeric: tabular-nums; }
  small { color: var(--dim); font-size: 12px; }
  dl { display: flex; flex-wrap: wrap; gap: 8px 28px; margin: 0; }
  dt { color: var(--dim); font-size: 11.5px; }
  dd { margin: 2px 0 0; font-size: 13.5px; font-weight: 500; font-variant-numeric: tabular-nums; }
  .site { margin: 0; color: var(--dim); font-size: 12px; }
  .note { display: flex; align-items: flex-start; gap: 8px; margin: 0; color: var(--quiet); font-size: 12.5px; line-height: 1.45; }
  .note :global(svg) { flex: none; margin-top: 2px; color: var(--dim); }
  .note.good { color: var(--good); }
  .note.good :global(svg) { color: var(--good); }
  .warn :global(svg) { color: var(--quiet); }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; }
  .acts :global(.primary) { background: var(--ink); color: var(--background); }
  .acts :global(.primary:enabled:hover) { background: var(--accent); color: var(--background); }
</style>

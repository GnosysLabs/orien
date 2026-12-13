<script lang="ts">
  import type { Snippet } from 'svelte';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Clock from '@lucide/svelte/icons/clock';
  import User from '@lucide/svelte/icons/user-round';
  import Message from '@lucide/svelte/icons/message-circle';
  import Compass from '@lucide/svelte/icons/compass';
  import { onMount } from 'svelte';
  import type { MessageTarget } from '../messages/mailbox.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, failing, grouped, site, when } from '../../services/staking.ts';
  import Avatar from './Face.svelte';
  import type { StakingSession } from './session.svelte.ts';

  let { session, picture, account, amount, fresh, notes = [], yours = false, acts, openLink, own, profile, message, explore }: {
    session: StakingSession; picture?: Messenger['picture']; account: string; amount?: string | null; fresh?: string | null;
    notes?: string[]; yours?: boolean; acts?: Snippet; openLink?: (url: string) => void; own?: () => void;
    profile?: (name: string) => void; message?: (target: MessageTarget) => void; explore?: (address: string) => void;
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
  // The face opens a small menu: who runs it, and where to go from here.
  let menu = $state(false);
  let box = $state<HTMLElement>();
  const operator = $derived(listed?.operator?.name ? listed.operator : null);
  const items = $derived(!!(operator && (profile || (message && operator.id))) || !!explore);
  function outside(event: Event) { if (menu && event.target instanceof Node && !box?.contains(event.target)) menu = false; }
  function keys(event: KeyboardEvent) { if (menu && event.key === 'Escape') { event.stopPropagation(); menu = false; } }
  onMount(() => {
    document.addEventListener('pointerdown', outside, true);
    document.addEventListener('keydown', keys, true);
    return () => { document.removeEventListener('pointerdown', outside, true); document.removeEventListener('keydown', keys, true); };
  });
  function go(action: () => void) { menu = false; action(); }
  let tall = $state(false);
  let words = $state<HTMLElement>();
  $effect(() => { who.bio; if (words && !open) tall = words.scrollHeight > words.clientHeight + 1; });
</script>

<article class:off={listed ? !listed.stakeable : false}>
  <div class="who">
    <div class="face" bind:this={box}>
      {#if items}
        <button class="pic" aria-label={who.name} aria-haspopup="menu" aria-expanded={menu} onclick={() => menu = !menu}>
          <Avatar name={who.name} file={who.picture} load={picture} size={74}/>
        </button>
      {:else}<Avatar name={who.name} file={who.picture} load={picture} size={74}/>{/if}
      {#if menu}
        <div class="menu" role="menu">
          {#if operator}
            <div class="op"><Avatar name={operator.name!} file={operator.picture} load={picture} size={30}/><div><small>Run by</small><b>{operator.name}</b></div></div>
            {#if profile}<button role="menuitem" onclick={() => go(() => profile!(operator.name!))}><User size={15}/>View profile</button>{/if}
            {#if message && operator.id}<button role="menuitem" onclick={() => go(() => message!({ person: { id: operator.id!, name: operator.name!, picture: operator.picture } }))}><Message size={15}/>Message</button>{/if}
          {/if}
          {#if explore}<button role="menuitem" onclick={() => go(() => explore!(account))}><Compass size={15}/>View in Explorer</button>{/if}
        </div>
      {/if}
    </div>
    <div class="name">
      <b>{who.name}</b>
      {#if who.bio}
        <small class="bio" class:open bind:this={words}>{who.bio.replace(/\s+/g, " ").trim()}</small>
        {#if tall || open}<button class="more" onclick={() => open = !open}>{open ? 'Show less' : 'Show more'}</button>{/if}
      {:else if who.operator}<small>Run by {who.operator}</small>{/if}
    </div>
    {#if amount}<div class="amount"><b>{brief(amount)}</b><small>ORN</small></div>{/if}
  </div>
  {#if listed || net}
    <div class="nums">
      <span>Commission <b>{listed && !listed.commission_set ? 'Not set' : (rate ?? '—') + '%'}</b></span>
      {#if listed}<span>Staked <b>{brief(grouped(size))}</b></span><span>Backers <b>{listed.backers}</b></span>{/if}
      {#if earned > 0n}<span>Earned <b>{brief(grouped(earned))}</b></span>{/if}
      {#if who.website}<span class="web">Website <button class="link" title={who.website} onclick={() => openLink?.(who.website!)}>{site(who.website)}</button></span>{/if}
    </div>
  {/if}
  {#if fresh}<p class="note"><Clock size={15}/><span>{brief(fresh)} ORN of this starts earning next hour.</span></p>{/if}
  {#if net?.raise}<p class="note warn"><CircleAlert size={15}/><span>Its commission rises to {net.raise.percent}% {when(net.raise.hours)}</span></p>{/if}
  {#if reasons.length}
    <ul>{#each reasons as reason}<li><CircleAlert size={15}/><span>{reason}</span></li>{/each}</ul>
  {:else if listed}
    <p class="note good"><CircleCheck size={15}/><span>Passes every check</span></p>
  {/if}
  {#if acts || own}
    <div class="acts">{#if own}<button class="action" onclick={own}>Manage</button>{/if}{@render acts?.()}</div>
  {/if}
</article>

<style>
  article { display: flex; flex-direction: column; gap: 12px; min-width: 0; padding: 14px 16px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 18px; }
  article.off > :is(.who, .nums) { opacity: .55; }
  .who { display: flex; align-items: flex-start; gap: 14px; min-width: 0; }
  .face { position: relative; flex: none; }
  .pic { display: block; padding: 0; border-radius: 50%; }
  .pic:hover { filter: brightness(1.1); }
  .menu { position: absolute; left: 0; top: calc(100% + 6px); z-index: 6; min-width: 200px; padding: 5px; display: flex; flex-direction: column;
    background: var(--panel); border: 1px solid var(--stroke); border-radius: 10px; box-shadow: 0 8px 24px #0004; }
  .menu button { display: flex; align-items: center; gap: 9px; padding: 8px 10px; border-radius: 6px; font-size: 13px; text-align: left; color: var(--ink); }
  .menu button:hover { background: var(--surface); }
  .op { display: flex; align-items: center; gap: 9px; padding: 6px 8px 9px; margin-bottom: 4px; border-bottom: 1px solid var(--divider); }
  .op div { display: grid; min-width: 0; }
  .op small { color: var(--dim); font-size: 11.5px; }
  .op b { font-size: 13px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .name { min-width: 0; flex: 1; padding-top: 2px; }
  .name b { display: block; font-weight: 600; line-height: 1.3; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .name small { display: block; margin-top: 2px; color: var(--dim); font-size: 12.5px; line-height: 1.4; }
  .name small.bio { display: -webkit-box; line-clamp: 2; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .name small.bio.open { display: block; line-clamp: unset; -webkit-line-clamp: unset; }
  .more { display: block; margin-top: 3px; color: var(--ink); font-size: 12px; font-weight: 600; }
  .amount { flex: none; text-align: right; }
  .amount b { display: block; font-weight: 600; font-variant-numeric: tabular-nums; }
  .amount small { display: block; color: var(--dim); font-size: 12px; }
  .nums { display: flex; flex-wrap: wrap; gap: 4px 18px; font-size: 12.5px; color: var(--dim); }
  .nums > span { display: inline-flex; gap: 5px; white-space: nowrap; }
  .nums b { color: var(--ink); font-weight: 600; font-variant-numeric: tabular-nums; }
  .web { min-width: 0; max-width: 100%; }
  .link { min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--ink); font-weight: 600; text-decoration: underline; text-decoration-color: var(--stroke); text-underline-offset: 3px; }
  .link:hover { text-decoration-color: currentColor; }
  ul { display: grid; gap: 7px; margin: 0; padding: 0; list-style: none; }
  li, .note { display: flex; align-items: flex-start; gap: 8px; margin: 0; font-size: 12.5px; line-height: 1.45; color: var(--dim); }
  li :global(svg), .note :global(svg) { flex: none; margin-top: 1px; }
  li :global(svg), .warn :global(svg) { color: #f2c57c; }
  .good { margin-top: auto; align-items: center; }
  .good :global(svg) { color: var(--good); }
  .acts { display: flex; gap: 8px; margin-top: auto; }
  .acts :global(.action) { flex: 1; height: 36px; justify-content: center; }
  .acts :global(.primary) { background: var(--ink); color: var(--background); }
  .acts :global(.primary:enabled:hover) { background: var(--accent); color: var(--background); }
</style>

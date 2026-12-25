<script lang="ts">
  import UserLabel from '../messages/UserLabel.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Snippet } from 'svelte';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Clock from '@lucide/svelte/icons/clock';
  import User from '@lucide/svelte/icons/user-round';
  import Message from '@lucide/svelte/icons/message-circle';
  import Telescope from '@lucide/svelte/icons/telescope';
  import { menuKey, popup } from '../../components/popup.ts';
  import type { MessageTarget } from '../messages/mailbox.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, checkLine, failing, healthRows, grouped, site } from '../../services/staking.ts';
  import { checkText, stakingTime } from './copy.ts';
  import Avatar from './Face.svelte';
  import Phrase from '../../components/Phrase.svelte';
  import Skeleton from '../../components/Skeleton.svelte';
  import type { StakingSession } from './session.svelte.ts';
  import { phone } from '../../platform.ts';

  const { t, format } = display();
  let { session, picture, account, amount, fresh, notes = [], yours = false, joins = false, acts, under, openLink, own, profile, message, explore, pick, picked = false }: {
    session: StakingSession; picture?: Messenger['picture']; account: string; amount?: string | null; fresh?: string | null;
    notes?: string[]; yours?: boolean; /** Staked this hour: it joins at the next checkpoint. */ joins?: boolean; acts?: Snippet; /** Said under the buttons. */ under?: Snippet; openLink?: (url: string) => void; own?: (event: MouseEvent) => void;
    profile?: (name: string) => void; message?: (target: MessageTarget) => void; explore?: (address: string) => void;
    /** Shows this validator in the earnings calculator, from anywhere on the card that isn't a control. */
    pick?: () => void; picked?: boolean;
  } = $props();
  const { rise } = stakingTime(t, format);
  const listed = $derived(session.listed(account));
  const who = $derived(session.who(account));
  const waiting = $derived(session.waiting(account));
  const net = $derived(session.net(account));
  const size = $derived(listed ? BigInt(listed.own_stake || '0') + BigInt(listed.staked_behind || '0') : 0n);
  const rated = $derived(session.rateSet(account));
  const room = $derived(session.room(account));
  // Greyed out when nothing more can go behind it, whichever reading says so.
  const off = $derived(!yours && !!session.dir && (!listed?.stakeable || room === 0n));
  const reasons = $derived.by((): { text: string; waiting?: boolean }[] => {
    const list: { text: string; waiting?: boolean }[] = (listed?.checks ?? []).filter(c => !c.ok).map(c => {
      const line = checkLine(c, listed, rated);
      return line ? { text: checkText(line, t, format), waiting: line.waiting } : { text: c.says };
    });
    if (listed && room === 0n && !listed.checks.some(c => c.id === 'room' && !c.ok)) list.push({ text: t(failing.room!) });
    if (listed && !list.length && session.dir && !session.dir.open) list.push({ text: t("Staking hasn't opened yet.") });
    return [...list, ...notes.map(text => ({ text }))];
  });
  const earned = $derived(session.now && (amount || yours) ? session.earned(account) : 0n);
  const rate = $derived(session.rate(account));
  let open = $state(false);
  // The face opens a small menu: who runs it, and where to go from here.
  let menu = $state(false);
  let trigger = $state<HTMLButtonElement>();
  const operator = $derived(listed?.operator?.name ? listed.operator : null);
  const items = $derived(!!(operator && (profile || (message && operator.id))) || !!explore);
  function go(action: () => void) { menu = false; action(); }
  let tall = $state(false);
  let words = $state<HTMLElement>();
  // A bio may change while the directory is hidden behind the validator page.
  let bioWidth = $state(0);
  $effect(() => { who.bio; if (words && bioWidth && !open) tall = words.scrollHeight > words.clientHeight + 1; });
</script>

<!-- The calculator's own menu picks a validator too, so the keyboard needs nothing here. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<article data-validator={account} class:off class:pick={!!pick} class:picked={!!pick && picked}
  onclick={pick && (event => { if (!(event.target as Element).closest('button, a, .dropdown')) pick(); })}>
  <div class="who">
    <div class="face">
      {#if waiting}<Skeleton width={phone ? '52px' : '74px'} height={phone ? '52px' : '74px'} round/>
      {:else}
        <!-- One element whether or not the menu is offered yet, so the picture isn't redrawn when the list arrives. -->
        <button bind:this={trigger} onkeydown={menuKey} class="pic" disabled={!items} aria-label={who.name} aria-haspopup={items ? 'menu' : undefined}
          aria-expanded={items ? menu : undefined} onclick={() => menu = !menu}>
          <Avatar name={who.name} file={who.picture} load={picture} size={phone ? 52 : 74} personal={who.personal}/>
        </button>
      {/if}
    </div>
    <div class="name">
      {#if yours}<small>{t('Your validator')}</small>{/if}
      {#if waiting}
        <div class="bones" role="status" aria-label={t('Loading…')}><Skeleton width="55%" height="16px"/><Skeleton width="85%" height="12px"/></div>
      {:else}
      <b>{who.name}</b>
      {#if who.bio}
        <small class="bio" class:open bind:this={words} bind:clientWidth={bioWidth}>{who.bio.replace(/\s+/g, " ").trim()}</small>
        {#if tall || open}<button class="more" onclick={() => open = !open}>{open ? t('Show less') : t('Show more')}</button>{/if}
      {:else if who.operator}
        <small><UserLabel person={who.operator} load={picture} label={format('Run by {0}', who.operator.name)}/></small>
      {/if}
      {/if}
    </div>
    {#if amount}<div class="amount"><b>{brief(amount)}</b><small>ORN</small></div>{/if}
  </div>
  {#if menu && items && trigger}
    <div class="dropdown" role="menu" aria-label={who.name} use:popup={{ trigger, close: () => menu = false }}>
      {#if operator}
        <div class="op"><Avatar personal name={operator.name!} file={operator.picture} load={picture} size={30}/><div><small>{t('Run by')}</small><b>{operator.name}</b></div></div>
        {#if profile}<button role="menuitem" onclick={() => go(() => profile!(operator.name!))}><User size={15}/>{t('View profile')}</button>{/if}
        {#if message && operator.id}<button role="menuitem" onclick={() => go(() => message!({ person: { id: operator.id!, name: operator.name!, picture: operator.picture } }))}><Message size={15}/>{t('Message')}</button>{/if}
      {/if}
      {#if explore}<button role="menuitem" onclick={() => go(() => explore!(account))}><Telescope size={15}/>{t('View in Explorer')}</button>{/if}
    </div>
  {/if}
  {#if listed || net}
    <div class="nums">
      <span>{t('Commission')} <b>{rated === false ? t('Not set') : rated && rate != null ? rate + '%' : '—'}</b></span>
      {#if listed}<span>{t('Staked')} <b>{brief(grouped(size))}</b></span><span>{t('Backers')} <b>{listed.backers}</b></span>
        {#if room !== undefined && !off}<span>{t('Room left')} <b>{brief(grouped(room))}</b></span>{/if}{/if}
      {#if earned > 0n}<span>{t('Earned')} <b>{brief(grouped(earned))}</b></span>{/if}
      {#if who.website}<span class="web">{t('Website')} {#if openLink}<button class="link" title={who.website} onclick={() => openLink?.(who.website!)}>{site(who.website)}</button>{:else}{site(who.website)}{/if}</span>{/if}
    </div>
  {/if}
  {#if joins}<p class="note"><Clock size={15}/><span>{t('Your validator joins at the next checkpoint, within the hour. Then you can manage it here.')}</span></p>
  {:else if fresh}<p class="note"><Clock size={15}/><span>{format('{0} ORN of this starts earning next hour.', brief(fresh))}</span></p>{/if}
  {#if net?.raise}<p class="note warn"><CircleAlert size={15}/><span>{rise(net.raise, true)}</span></p>{/if}
  {#each healthRows(listed) as row}
    <p class="note warn" title={row.hint ? format(row.hint.label, ...row.hint.values) : undefined}><CircleAlert size={15}/>
      <span>{#if row.values}<Phrase text={t(row.label)} values={row.values} bold={[0, 1]}/>{:else}{t(row.label)} <strong>{row.count}</strong>{/if}</span></p>
  {/each}
  {#if reasons.length}
    <ul>{#each reasons as reason}<li class:wait={reason.waiting}>{#if reason.waiting}<Clock size={15}/>{:else}<CircleAlert size={15}/>{/if}<span>{reason.text}</span></li>{/each}</ul>
  {:else if listed?.stakeable}
    <p class="note good"><CircleCheck size={15}/><span>{t('Eligible for staking')}</span></p>
  {/if}
  {#if acts || own}
    <div class="acts">{#if own}<button class="action" disabled={!session.now || joins} onclick={own}>{t('Manage')}</button>{/if}{@render acts?.()}</div>
  {/if}
  {@render under?.()}
</article>

<style>
  article { display: flex; flex-direction: column; gap: 12px; min-width: 0; padding: 14px 16px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 18px; }
  /* Only where the calculator shows beside the cards. */
  @container (min-width: 860px) {
    article.pick { cursor: pointer; transition: border-color .15s; }
    article.pick:hover { border-color: var(--dim); }
    article.picked, article.picked:hover { border-color: var(--quiet); }
  }
  article.off > :is(.who, .nums) { opacity: .55; }
  .who { display: flex; align-items: flex-start; gap: 14px; min-width: 0; }
  .face { flex: none; }
  .pic { display: block; padding: 0; border-radius: 50%; }
  .pic:enabled:hover { filter: brightness(1.1); }
  .pic:disabled { opacity: 1; cursor: default; }
  .op { display: flex; align-items: center; gap: 9px; padding: 6px 8px 9px; margin-bottom: 4px; border-bottom: 1px solid var(--divider); }
  .op div { display: grid; min-width: 0; }
  .op small { color: var(--dim); font-size: 11.5px; }
  .op b { font-size: 13px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bones { display: grid; gap: 9px; padding-top: 6px; }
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
  .link:hover { color: var(--accent); }
  .link:focus-visible { background: var(--selected); border-radius: 4px; }
  ul { display: grid; gap: 7px; margin: 0; padding: 0; list-style: none; }
  li, .note { display: flex; align-items: flex-start; gap: 8px; margin: 0; font-size: 12.5px; line-height: 1.45; color: var(--dim); }
  li :global(svg), .note :global(svg) { flex: none; margin-top: 1px; }
  li:not(.wait) :global(svg), .warn :global(svg) { color: #f2c57c; }
  .good { margin-top: auto; align-items: center; }
  .good :global(svg) { color: var(--good); }
  .acts { display: flex; gap: 8px; margin-top: auto; }
  .acts :global(.action) { flex: 1; min-height: 36px; height: auto; white-space: normal; justify-content: center; }
  .acts :global(.primary) { background: var(--ink); color: var(--background); }
  .acts :global(.primary:enabled:hover) { background: var(--accent); color: var(--background); }
  /* Greyed out while it can't be used yet (still loading, or not allowed). */
  .acts :global(.action:disabled) { opacity: 1; background: transparent; color: var(--quiet); border-color: var(--stroke); }
  /* iPhone: figures in an aligned two-column grid, the stake on one line. */
  /* iPhone: each validator is a section between lines that reach both screen
     edges, not an outlined card. Text keeps the 16 pt margin. */
  :global(.phone) article { gap: 14px; padding: 18px var(--gutter, 16px); margin-inline: calc(var(--gutter, 16px) * -1);
    background: none; border: 0; border-bottom: 1px solid var(--stroke); border-radius: 0; }
  :global(.phone) .op { margin-inline: calc(var(--gutter, 16px) * -1); padding-inline: var(--gutter, 16px); }
  :global(.phone) .who { gap: 12px; }
  :global(.phone) .amount { display: flex; align-items: baseline; gap: 4px; white-space: nowrap; padding-top: 2px; }
  :global(.phone) .amount b, :global(.phone) .amount small { display: inline; }
  :global(.phone) .nums { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px 16px; padding-top: 12px; border-top: 1px solid var(--divider);
    margin-inline: calc(var(--gutter, 16px) * -1); padding-inline: var(--gutter, 16px); }
  :global(.phone) .nums > span { display: grid; gap: 2px; min-width: 0; white-space: normal; font-size: 12px; }
  :global(.phone) .nums b { font-size: 15px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  :global(.phone) .nums .web { grid-column: 1 / -1; }
  :global(.phone) .link { justify-self: start; max-width: 100%; white-space: nowrap; font-size: 15px; }
  :global(.phone) .acts { gap: 10px; }
  :global(.phone) .acts :global(.action) { min-height: 44px; border-radius: 12px; }
</style>

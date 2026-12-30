<script lang="ts">
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import { phone } from '../../platform.ts';
  import ShieldUser from '@lucide/svelte/icons/shield-user';
  import Face from './Face.svelte';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Clock from '@lucide/svelte/icons/clock';
  import { display } from '../../preferences.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, failing, grouped, joining, outdated, stakingGroups, toUnits } from '../../services/staking.ts';
  import type { ExplorerRead } from '../../services/explorer.ts';
  import type { WalletManager } from '../../services/management.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import type { ExchangeSession } from '../exchange/session.svelte.ts';
  import type { MessageTarget } from '../messages/mailbox.svelte.ts';
  import { stakingTime, stakingMessage } from './copy.ts';
  import Card from './Card.svelte';
  import { EarningsSession } from './earnings.svelte.ts';
  import Earnings from './Earnings.svelte';
  import Own from './Own.svelte';
  import Sheet, { type Ask } from './Sheet.svelte';
  import Wallets from './Wallets.svelte';
  import Skeleton from '../../components/Skeleton.svelte';
  import { refreshInterval, type StakingSession } from './session.svelte.ts';

  let { session, snapshot, picture, menu, banner, exit, openLink: launch, refreshWallet, message, profile, explore, read, manager, market, choose, account, unstaking = $bindable() }: {
    /** Who is signed in: null for nobody, undefined while that isn't known. */
    account?: number | null;
    session: StakingSession; snapshot: Snapshot; picture?: Messenger['picture']; menu: Snippet; banner?: Snippet<[boolean?, boolean?]>;
    exit: () => void; openLink?: (url: string) => Promise<unknown>; refreshWallet?: () => Promise<void> | undefined;
    message?: (target: MessageTarget) => void; profile?: (name: string) => void; explore?: (address: string) => void;
    read?: ExplorerRead; manager?: WalletManager; market?: ExchangeSession;
    /** Opens another wallet of this device, to unstake from that validator there. */
    choose?: (wallet: string, validator: string) => void;
    /** The validator to unstake from, when this wallet was opened for that. */
    unstaking?: string;
  } = $props();
  const { t, format, settings } = display();
  const { when } = stakingTime(t, format);
  let linkError = $state('');
  async function openLink(url: string) {
    linkError = '';
    try { await launch?.(url); }
    catch { linkError = format('Couldn’t open {0}.', url); }
  }
  let ask = $state.raw<Ask>();
  const now = $derived(session.now);
  // Read on this visit or a moment before it: the only figures to act on.
  const live = $derived(session.old ? undefined : now);
  const address = $derived(snapshot.overview.address);
  // Every wallet of this device and of the profile, not only the open one.
  const figures = untrack(() => new EarningsSession(session.stakes, snapshot.overview.address, read, manager, () => account === undefined ? 'unknown' : account));
  // Read with the page: each minute, and right after staking.
  $effect(() => { void session.dir; const now = session.now; untrack(() => void figures.load(snapshot, now)); });
  const total = $derived.by(() => {
    const rest = figures.rest(address);
    const units = (text: string) => toUnits(text) ?? 0n;
    return now && rest && { staked: units(now.staked) + rest.staked, coming: units(now.coming) + rest.coming, earned: session.earned() + rest.earned };
  });
  function unstake(wallet: string, validator: string) {
    if (wallet !== address) choose?.(wallet, validator);
    // Asked again once this wallet's stakes are read.
    else if (!live) unstaking = validator;
    else if (session.behind(validator)) ask = { action: 'unstake', validator };
  }
  $effect(() => {
    if (!unstaking || !live) return;
    unstake(address, unstaking);
    unstaking = undefined;
  });
  let opener = $state<HTMLButtonElement>();
  let backButton = $state<HTMLButtonElement>();
  const managing = $derived(!!opener && !!now?.own);
  // Opened from "How to update": the version is what they came for.
  let updating = $state(false);
  async function manage(event: MouseEvent, version = false) {
    opener = event.currentTarget as HTMLButtonElement;
    updating = version;
    await tick();
    backButton?.focus({ preventScroll: true });
  }
  export function back() {
    if (ask) return true;
    if (!managing) return false;
    const button = opener;
    opener = undefined;
    void tick().then(() => button?.focus({ preventScroll: true }));
    return true;
  }
  // Ownership is independent of whether other wallets can delegate.
  const owner = $derived(now?.address ?? snapshot.overview.address);
  // Whether more can be staked on it is asked with each load, so nobody types an amount first and only then hears that it can't.
  $effect(() => { session.now; session.old; untrack(() => void session.askMore()); });
  const issue = $derived(session.more ? session.more.own?.issue ?? '' : session.moreProblem);
  const addable = $derived(!!live?.open && !!session.more && !issue);
  const joins = $derived(joining(now, session.dir));
  // The card already says so when it is full.
  const said = $derived(issue === failing.room && session.room(owner) === 0n);
  const hasOwn = $derived(!!(now?.own_stake || now?.own || session.listed(owner)));

  // A validator asked for from someone's profile: scrolled to once the cards are drawn.
  let wanted = $state<string>();
  let page = $state<HTMLElement>();
  export function show(account: string) { opener = undefined; tab = 'Validators'; wanted = account; }
  $effect(() => {
    const account = wanted;
    if (!account || !ready) return;
    untrack(() => { if (unavailable.includes(account)) expanded = true; });
    wanted = undefined;
    void tick().then(() => {
      const card = page?.querySelector(`[data-validator="${CSS.escape(account)}"]`);
      card?.scrollIntoView({ block: 'center' });
      card?.animate([{ borderColor: 'var(--accent)' }, { borderColor: 'var(--accent)', offset: .7 }, {}], 2200);
    });
  });
  export function refresh() { void session.load(); }
  export function keyboard(event: KeyboardEvent) {
    if (event.key !== 'Escape' || ask) return;
    event.preventDefault();
    if (!back()) exit();
  }
  // Before anything is drawn, so an earlier visit's figures are never taken for this one's.
  untrack(() => session.open());
  onMount(() => {
    const timer = setInterval(() => { if (!document.hidden && !ask) void session.load(); }, refreshInterval);
    return () => clearInterval(timer);
  });
  let expanded = $state(false);
  const { accounts, unavailable } = $derived(stakingGroups(now, snapshot.overview.address, session.dir?.validators ?? [], account => session.room(account)));
  // Cards wait for both reads, so nothing on them moves once they appear.
  const ready = $derived((!!now || !!session.problem) && (!!session.dir || !!session.dirProblem));
  // The validator the calculator shows: picked on its card or in the calculator.
  const offered = $derived(accounts.filter(account => session.listed(account)?.stakeable));
  // Where they don't fit side by side, the validators and the calculator are two tabs.
  const tabs = ['Validators', 'Calculator'] as const;
  let tab = $state<typeof tabs[number]>('Validators');
  let picked = $state<string>();
  let chosen = $state<string>();
  const hidden = $derived(settings.hidden);
  const mask = (text: string) => hidden ? '••••' : text;
</script>

{#snippet adding()}
  <button class="action primary" disabled={!addable || joins} onclick={() => ask = { action: 'add' }}>{t('Stake more')}</button>
{/snippet}
{#snippet reason()}
  <p class="reason">{stakingMessage(issue, t, format)}
    {#if outdated(issue) && now?.own}<button class="link" onclick={event => manage(event, true)}>{t('How to update')}</button>{/if}</p>
{/snippet}

<div class="staking">
  <header data-tauri-drag-region>
    {#if managing}
      <button class="icon" bind:this={backButton} title={t('Back')} aria-label={t('Back')} onclick={back}>
        {#if phone}<ChevronLeft size={20}/>{:else}<ArrowLeft size={16}/>{/if}
      </button>
      <h1>{t('Your validator')}</h1>
    {:else}
      {@render menu()}
      <h1><ShieldUser size={17}/>{t('Staking')}</h1>
    {/if}
    <div class="drag" data-tauri-drag-region></div>
    {@render banner?.(session.loading)}
  </header>
  {#if managing}
    <main aria-label={t('Your validator')}>
      <Own {session} {picture} commission={() => ask = { action: 'commission' }} add={adding} issue={issue && stakingMessage(issue, t, format)} {updating}/>
    </main>
  {/if}
  <!-- Keep the directory mounted so Back restores the same position and expanded cards. -->
  <main class="page" hidden={managing} bind:this={page}>
    <div class="split" class:sided={!!read} class:calculator={tab === 'Calculator'}>
    {#if read}
      <div class="views chip-row" role="tablist" aria-label={t('Staking')}>
        {#each tabs as name}
          <button class="ui-chip" role="tab" aria-selected={tab === name} onclick={() => { tab = name; if (page) page.scrollTop = 0; }}>{t(name)}</button>
        {/each}
      </div>
    {/if}
    <div class="left">
    <div class="figs" aria-busy={!total && session.loading}>
      <div><span>{t('Staked')}</span><b>{total ? mask(brief(grouped(total.staked))) : '—'}</b></div>
      <div><span>{t('Coming back')}</span><b>{total ? mask(brief(grouped(total.coming))) : '—'}</b></div>
      <div><span>{t('Earned')}</span><b>{total ? mask(brief(grouped(total.earned))) : '—'}</b></div>
    </div>

    <div class="list">
    {#if !live && session.problem}
      <p class="problem" role="alert">{stakingMessage(session.problem, t, format)}</p>
    {/if}
    {#if !ready}
      <div class="cards" role="status" aria-label={t('Loading…')}>
        {#each [0, 1] as _}
          <div class="ghost">
            <div class="ghost-who"><Skeleton width={phone ? '52px' : '74px'} height={phone ? '52px' : '74px'} round/>
              <div><Skeleton width="55%" height="16px"/><Skeleton width="85%" height="12px"/><Skeleton width="70%" height="12px"/></div></div>
            <Skeleton width="80%" height="14px"/>
            <Skeleton width="45%" height="14px"/>
            <div class="ghost-acts"><Skeleton height={phone ? '44px' : '36px'}/><Skeleton height={phone ? '44px' : '36px'}/></div>
          </div>
        {/each}
      </div>
    {:else}
      <Wallets {session} {figures} current={address} here={snapshot.wallets?.map(w => w.address) ?? [address]} {picture}
        unstake={choose ? unstake : undefined}/>
      <!-- Directory cards can render before this wallet's proofs arrive. -->
      {#if !hasOwn && !now?.behind.length && accounts.length && !figures.others(address)}
        <p class="lede">{t("Stake ORN behind a validator to help secure Orien. You earn a share of each hour's fees and new ORN, less the validator's commission.")}</p>
      {/if}
      {#if session.dirProblem}
        <p class="problem" role="alert">{t("Validators can't be checked right now, so nothing new can be staked. Try again in a moment.")}</p>
      {/if}
      {#if hasOwn || accounts.length}
        <div class="cards">
          {#if hasOwn}
            <Card {session} {picture} {message} {profile} {explore} account={owner} amount={now?.own_stake?.amount}
              fresh={now?.own_stake?.fresh} yours openLink={launch ? openLink : undefined} {joins} own={!now || now.own || joins ? manage : undefined}
              acts={adding} under={issue && !joins && !said ? reason : undefined}/>
          {/if}
          {#each accounts as account (account)}
            {@const held = session.behind(account)}
            {@const net = session.net(account)}
            {@const notes = [
              ...(held && !net && now?.agreed ? [t('This validator has stopped. Unstake to get your ORN back.')] : []),
              ...(held && net && !net.chosen ? [t("It isn't one of this hour's validators, so your ORN behind it earn nothing right now.")] : []),
            ]}
            <Card {session} {picture} {message} {profile} {explore} {account} amount={held?.amount} fresh={held?.fresh} {notes}
              pick={read && offered.length > 1 && offered.includes(account) ? () => picked = account : undefined} picked={account === chosen} openLink={launch ? openLink : undefined}>
              {#snippet acts()}
                <!-- Always drawn so cards never change size; greyed out until usable. -->
                <button class="action primary" disabled={!live || session.oldDir || !!session.dirProblem || !session.listed(account)?.stakeable || session.room(account) === 0n}
                  onclick={() => ask = { action: 'stake', validator: account }}>{held ? t('Stake more') : t('Stake')}</button>
                <button class="action" disabled={!live || !held} onclick={() => ask = { action: 'unstake', validator: account }}>{t('Unstake')}</button>
              {/snippet}
            </Card>
          {/each}
        </div>
      {:else if now && session.dir && !unavailable.length}
        <p class="empty">{t('No validators to stake behind yet.')}</p>
      {/if}
      {#if unavailable.length}
        <button class="action unavailable" aria-expanded={expanded} aria-controls="unavailable-validators"
          onclick={() => expanded = !expanded}>
          {t('Unavailable validators')} ({unavailable.length}) <ChevronDown size={15}/>
        </button>
        <div id="unavailable-validators" hidden={!expanded}>
          {#if expanded}
            <div class="cards">
              {#each unavailable as account (account)}
                <Card {session} {picture} {message} {profile} {explore} {account} openLink={launch ? openLink : undefined}/>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
      {#if now?.returning.length && !figures.others(address)}
        <h2>{t('Coming back')}</h2>
        <ul class="back">
          {#each now.returning as r}
            {@const who = session.who(r.validator)}
            <li>
              {#if who.named}
                <Face name={who.name} file={who.picture} load={picture} size={32} personal={who.personal}/>
              {:else}
                <span class="ico small"><Clock size={15}/></span>
              {/if}
              <div><b>{mask(brief(r.amount))} ORN</b><small>{format('From {0}', who.name)}</small></div>
              <small>{when(r.hours)}</small></li>
          {/each}
        </ul>
      {/if}
      {#if (now && (now.own_stake || now.behind.length || now.returning.length)) || figures.others(address)}
        <p class="fine">{t('Staked ORN are not part of your balance. Unstaking takes about a week.')}</p>
      {/if}
    {/if}
    <p class="fine">{t('Orien checks every validator before the app offers it.')}{#if launch}{' '}<button class="link" onclick={() => openLink('https://orien.network/developers/validators/')}>{t('How to run a validator')}</button>{/if}</p>

    {#if linkError}<p class="link-error" role="alert">{linkError}</p>{/if}
    </div>
    </div>
    {#if read}
      <!-- A sidebar of its own on a wide window, a tab on a narrow one. -->
      <aside><Earnings {session} {figures} {market} {picture} choices={offered} bind:picked bind:chosen/></aside>
    {/if}
    </div>
  </main>
</div>

{#if ask && now}
  <Sheet {session} {ask} {picture} balance={snapshot.overview.balance} close={() => ask = undefined}
    done={() => { void session.load(); void refreshWallet?.(); }}/>
{/if}

<style>
  .link-error { position: sticky; bottom: 0; background: var(--panel); padding: 12px; border: 1px solid var(--stroke); border-radius: 8px; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; }
  .staking { height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); font-size: 13px; }
  header, h1 { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic, 26px); color: var(--dim); }
  .drag { flex: 1; align-self: stretch; }
  h1 { color: var(--ink); font-weight: 540; font-size: 13px; }
  /* Text keeps the gutter; dividing lines reach both edges. */
  main { overflow: auto; margin-left: var(--inset, 0px); --gutter: clamp(22px, 3vw, 54px); --edge: var(--gutter); padding: 0 var(--gutter) 32px; }
  main.page { padding-bottom: 0; }
  /* The figures and the validators, with the calculator beside both. Each side scrolls
     by itself, so the calculator stays in view down a long list. */
  main.page:not([hidden]) { container-type: size; }
  .list { min-width: 0; padding-bottom: 32px; }
  aside { min-width: 0; margin-inline: calc(var(--gutter) * -1); padding: 22px var(--gutter); }
  .views { padding-block: 9px; margin-inline: calc(var(--gutter) * -1); padding-inline: var(--gutter); border-bottom: 1px solid var(--stroke); }
  @container (max-width: 859.98px) {
    .sided:not(.calculator) > aside, .calculator > .left { display: none; }
  }
  @container (min-width: 860px) {
    .views { display: none; }
    .sided { display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr) 332px; height: 100cqh; }
    .sided > :is(.left, aside) { overflow: auto; overscroll-behavior: contain; }
    .sided > .left { margin-left: calc(var(--edge) * -1); padding-inline: var(--gutter); }
    .sided > aside { --gutter: 22px; margin: 0 calc(var(--edge) * -1) 0 0; border-left: 1px solid var(--stroke); }
  }
  .unavailable { display: flex; align-items: center; gap: 6px; margin: 16px auto 0; min-height: 38px; }
  .unavailable[aria-expanded="true"] :global(svg) { transform: rotate(180deg); }
  .figs { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); padding-block: 22px; border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .figs div + div { padding-left: clamp(16px, 2.4vw, 42px); border-left: 1px solid var(--stroke); }
  .figs span { display: block; color: var(--dim); font-size: 12px; }
  .figs b { display: block; margin-top: 4px; font-size: clamp(21px, 2vw, 28px); font-weight: 505; letter-spacing: -.035em; font-variant-numeric: tabular-nums; }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr)); gap: 12px; padding: 20px 0 6px; }
  .ghost { display: flex; flex-direction: column; gap: 14px; padding: 14px 16px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 18px; }
  .ghost-who { display: flex; gap: 14px; align-items: flex-start; }
  .ghost-who > div { flex: 1; display: grid; gap: 8px; padding-top: 4px; }
  .ghost-acts { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin-top: auto; }
  :global(.phone) .ghost { border-radius: 0; border-width: 0 0 1px; background: none; padding: 18px var(--gutter, 16px); margin-inline: calc(var(--gutter, 16px) * -1); }
  h2 { margin: 24px 0 8px; font-size: 13px; font-weight: 560; }
  .back { list-style: none; margin: 0; padding: 0; }
  .back li { display: flex; align-items: center; gap: 12px; padding-block: 11px; border-bottom: 1px solid var(--divider); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .back li div { flex: 1; display: grid; }
  .ico { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: var(--selected); color: var(--quiet); }
  .ico.small { width: 32px; height: 32px; }
  p { color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  small { color: var(--dim); font-size: 12px; }
  .reason { margin: -4px 0 0; }
  .lede { max-width: 640px; margin: 20px 0 0; }
  .fine { margin: 20px 0 0; }
  .empty { padding: 40px 0; text-align: center; }
  .problem { margin: 18px 0 0; padding: 10px 12px; background: var(--surface); color: var(--quiet); border-radius: 6px; }
  .link { color: var(--accent); }
  .link:hover { opacity: .75; }
  .link:focus-visible { background: var(--selected); border-radius: 4px; }
  .primary { background: var(--ink); color: var(--background); }
  .primary:enabled:hover { background: var(--accent); color: var(--background); }
  .primary:disabled { opacity: 1; background: transparent; color: var(--quiet); border-color: var(--stroke); }
  /* iPhone: the same side margin as the Wallet tab. */
  :global(.phone) main { --gutter: 16px; }
  :global(.phone) .cards { gap: 0; padding-top: 6px; }
  :global(.phone) .cards > :global(article:first-child) { border-top: 1px solid var(--stroke); }
  @media (max-width: 640px) { .figs { grid-template-columns: repeat(3, minmax(0, 1fr)); } .figs div + div { padding-left: 12px; } }
</style>

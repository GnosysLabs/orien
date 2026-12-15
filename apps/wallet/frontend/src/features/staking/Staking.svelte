<script lang="ts">
  import { onMount, untrack, type Snippet } from 'svelte';
  import ShieldUser from '@lucide/svelte/icons/shield-user';
  import Face from './Face.svelte';
  import Clock from '@lucide/svelte/icons/clock';
  import { display } from '../../preferences.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, grouped } from '../../services/staking.ts';
  import type { Snapshot } from '../../services/wallet.ts';
  import type { MessageTarget } from '../messages/mailbox.svelte.ts';
  import { stakingTime, stakingMessage } from './copy.ts';
  import Card from './Card.svelte';
  import Own from './Own.svelte';
  import Sheet, { type Ask } from './Sheet.svelte';
  import Loading from '../../components/Loading.svelte';
  import { refreshInterval, type StakingSession } from './session.svelte.ts';

  let { session, snapshot, picture, menu, banner, exit, openLink: launch, tab: start = 'mine', refreshWallet, message, profile, explore }: {
    session: StakingSession; snapshot: Snapshot; picture?: Messenger['picture']; menu: Snippet; banner?: Snippet<[boolean?, boolean?]>;
    exit: () => void; openLink?: (url: string) => Promise<unknown>; tab?: 'mine' | 'all' | 'own'; refreshWallet?: () => Promise<void> | undefined;
    message?: (target: MessageTarget) => void; profile?: (name: string) => void; explore?: (address: string) => void;
  } = $props();
  const { t, format, settings } = display();
  const { when } = stakingTime(t, format);
  let linkError = $state('');
  async function openLink(url: string) {
    linkError = '';
    try { await launch?.(url); }
    catch { linkError = format('Couldn’t open {0}.', url); }
  }
  let tab = $state<'mine' | 'all' | 'own'>(untrack(() => start));
  let ask = $state.raw<Ask>();
  const now = $derived(session.now);
  const own = $derived(!!now?.own);
  const active = $derived(tab === 'own' && !own ? 'mine' : tab);

  export function refresh() { void session.load(); }
  export function keyboard(event: KeyboardEvent) {
    if (event.key !== 'Escape' || ask) return;
    event.preventDefault();
    exit();
  }
  onMount(() => {
    session.open();
    const timer = setInterval(() => { if (!document.hidden && !ask) void session.load(); }, refreshInterval);
    return () => clearInterval(timer);
  });
  // Validators others can stake behind come first, then the biggest.
  const size = (v: { own_stake: string; staked_behind: string }) => BigInt(v.own_stake || '0') + BigInt(v.staked_behind || '0');
  const list = $derived([...(session.dir?.validators ?? [])].sort((a, b) =>
    Number(b.stakeable) - Number(a.stakeable) || (size(b) > size(a) ? 1 : size(b) < size(a) ? -1 : 0)));
  const empty = $derived(!!now && !now.behind.length && !now.returning.length && !now.own_stake);
  const hidden = $derived(settings.hidden);
  const mask = (text: string) => hidden ? '••••' : text;
</script>

<div class="staking">
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><ShieldUser size={17}/>{t('Staking')}</h1>
    <div class="drag" data-tauri-drag-region></div>
    {@render banner?.(session.loading)}
  </header>
  <main>
    <nav aria-label={t('Staking')}>
      <button aria-pressed={active === 'mine'} onclick={() => tab = 'mine'}>{t('Your staking')}</button>
      <button aria-pressed={active === 'all'} onclick={() => tab = 'all'}>{t('Validators')}</button>
      {#if own}<button aria-pressed={active === 'own'} onclick={() => tab = 'own'}>{t('Your validator')}</button>{/if}
    </nav>
    {#if session.problem && !now}<p class="problem" role="alert">{stakingMessage(session.problem, t, format)}</p>{/if}

    {#if active === 'mine'}
      <div class="figs">
        <div><span>{t('Staked')}</span><b>{now ? mask(brief(now.staked)) : '—'}</b></div>
        <div><span>{t('Coming back')}</span><b>{now ? mask(brief(now.coming)) : '—'}</b></div>
        <div><span>{t('Earned')}</span><b>{now ? mask(brief(grouped(session.earned()))) : '—'}</b></div>
      </div>
      {#if !now}
        {#if !session.problem}<p class="empty"><Loading/></p>{/if}
      {:else if empty}
        <div class="blank">
          <span class="ico"><ShieldUser size={22}/></span>
          <b>{t('Nothing staked yet')}</b>
          <p>{t("Put ORN behind a validator to help secure Orien. You earn a share of each hour's fees and new ORN.")}</p>
          <button class="action primary" onclick={() => tab = 'all'}>{t('Choose a validator')}</button>
        </div>
      {:else}
        <div class="cards">
          {#if now.own_stake}
            {@const mine = now.own_stake}
            <Card {session} {picture} {message} {profile} {explore} account={mine.validator} amount={mine.amount} fresh={mine.fresh} yours openLink={launch ? openLink : undefined}
              own={now.own ? () => tab = 'own' : undefined}/>
          {/if}
          {#each now.behind as b (b.validator)}
            {@const listed = session.listed(b.validator)}
            {@const net = session.net(b.validator)}
            {@const notes = [
              ...(!net && now.agreed ? [t('This validator has stopped. Unstake to get your ORN back.')] : []),
              ...(net && !net.chosen ? [t("It isn't one of this hour's validators, so your ORN behind it earn nothing right now.")] : []),
            ]}
            <Card {session} {picture} {message} {profile} {explore} account={b.validator} amount={b.amount} fresh={b.fresh} {notes} openLink={launch ? openLink : undefined}>
              {#snippet acts()}
                {#if listed?.stakeable}<button class="action primary" onclick={() => ask = { action: 'stake', validator: b.validator }}>{t('Stake more')}</button>{/if}
                <button class="action" onclick={() => ask = { action: 'unstake', validator: b.validator }}>{t('Unstake')}</button>
              {/snippet}
            </Card>
          {/each}
        </div>
        {#if now.returning.length}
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
        <p class="fine">{t('Staked ORN are not part of your balance. Unstaking takes about a week.')}</p>
      {/if}

    {:else if active === 'all'}
      <p class="lede">{t("Stake ORN behind a validator to help secure Orien. You earn a share of each hour's fees and new ORN, less the validator's commission.")}</p>
      {#if session.dirProblem && !session.dir}
        <p class="problem" role="alert">{t("Validators can't be checked right now, so nothing new can be staked. Try again in a moment.")}</p>
      {:else if !session.dir}<p class="empty"><Loading/></p>
      {:else if !list.length}<p class="empty">{t('No validators to stake behind yet.')}</p>
      {:else}
        <div class="cards">
          {#each list as v (v.account)}
            {@const yours = v.account === snapshot.overview.address}
            {@const behind = session.behind(v.account)}
            <Card {session} {picture} {message} {profile} {explore} account={v.account} amount={behind?.amount} openLink={launch ? openLink : undefined} {yours}>
              {#snippet acts()}
                {#if v.stakeable && !yours}
                  <button class="action primary" onclick={() => ask = { action: 'stake', validator: v.account }}>{behind ? t('Stake more') : t('Stake')}</button>
                {/if}
              {/snippet}
            </Card>
          {/each}
        </div>
      {/if}
      <p class="fine">{t('Orien checks every validator before the app offers it.')}{#if launch}{' '}<button class="link" onclick={() => openLink('https://orien.network/developers/validators/')}>{t('How to run a validator')}</button>{/if}</p>

    {:else if now?.own}
      <Own {session} {picture} commission={() => ask = { action: 'commission' }}/>
    {/if}
    {#if linkError}<p class="link-error" role="alert">{linkError}</p>{/if}
  </main>
</div>

{#if ask && now}
  <Sheet {session} {ask} {picture} balance={snapshot.overview.balance} close={() => ask = undefined}
    done={() => { void session.load(); void refreshWallet?.(); }}/>
{/if}

<style>
  .link-error { position: sticky; bottom: 0; background: var(--panel); padding: 12px; border: 1px solid var(--stroke); border-radius: 8px; overflow-wrap: anywhere; user-select: text; }
  .staking { height: 100%; display: grid; grid-template-rows: 50px minmax(0, 1fr); font-size: 13px; }
  header, h1 { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic, 26px); color: var(--dim); }
  .drag { flex: 1; align-self: stretch; }
  h1 { color: var(--ink); font-weight: 540; font-size: 13px; }
  /* Text keeps the gutter; dividing lines reach both edges. */
  main { overflow: auto; margin-left: var(--inset, 0px); --gutter: clamp(22px, 3vw, 54px); padding: 0 var(--gutter) 32px; }
  nav { display: flex; gap: 25px; border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); flex-wrap: wrap; color: var(--dim); }
  nav button { min-height: 45px; font-weight: 490; position: relative; }
  nav button:hover, nav button[aria-pressed=true] { color: var(--ink); }
  nav button[aria-pressed=true]::after { content: ''; position: absolute; inset: auto 0 -1px; background: var(--accent); height: 2px; }
  .figs { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); padding-block: 22px; border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .figs div + div { padding-left: clamp(16px, 2.4vw, 42px); border-left: 1px solid var(--stroke); }
  .figs span { display: block; color: var(--dim); font-size: 12px; }
  .figs b { display: block; margin-top: 4px; font-size: clamp(21px, 2vw, 28px); font-weight: 505; letter-spacing: -.035em; font-variant-numeric: tabular-nums; }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr)); gap: 12px; padding: 20px 0 6px; }
  h2 { margin: 24px 0 8px; font-size: 13px; font-weight: 560; }
  .back { list-style: none; margin: 0; padding: 0; }
  .back li { display: flex; align-items: center; gap: 12px; padding-block: 11px; border-bottom: 1px solid var(--divider); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  .back li div { flex: 1; display: grid; }
  .ico { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: var(--selected); color: var(--quiet); }
  .ico.small { width: 32px; height: 32px; }
  .blank { display: grid; gap: 8px; justify-items: center; text-align: center; padding: 56px 20px; }
  .blank b { font-size: 15px; font-weight: 560; }
  .blank p { max-width: 380px; margin: 0 0 8px; }
  p { color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  small { color: var(--dim); font-size: 12px; }
  .lede { max-width: 640px; margin: 20px 0 0; }
  .fine { margin: 20px 0 0; }
  .empty { padding: 40px 0; text-align: center; }
  .problem { margin: 18px 0 0; padding: 10px 12px; background: var(--surface); color: var(--quiet); border-radius: 6px; }
  .link { color: var(--accent); }
  .link:hover { opacity: .75; }
  .link:focus-visible { background: var(--selected); border-radius: 4px; }
  .primary { background: var(--ink); color: var(--background); }
  .primary:enabled:hover { background: var(--accent); color: var(--background); }
  /* iPhone: the same side margin as the Wallet tab. */
  :global(.phone) main { --gutter: 16px; }
  :global(.phone) .cards { gap: 0; padding-top: 6px; }
  :global(.phone) .cards > :global(article:first-child) { border-top: 1px solid var(--stroke); }
  @media (max-width: 640px) { .figs { grid-template-columns: repeat(3, minmax(0, 1fr)); } .figs div + div { padding-left: 12px; } }
</style>

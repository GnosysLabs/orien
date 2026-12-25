<script lang="ts">
  import { onDestroy } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import Modal from '../../components/Modal.svelte';
  import Party from '../../components/Party.svelte';
  import Amount from '../../components/Amount.svelte';
  import { ornText } from '../../components/format.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, grouped, plain, previewer, toUnits, type Checked, type Order } from '../../services/staking.ts';
  import { crowdedMessage, stakingTime, stakingMessage } from './copy.ts';
  import Avatar from './Face.svelte';
  import Skeleton from '../../components/Skeleton.svelte';
  import { message, type StakingSession } from './session.svelte.ts';

  export type Ask = { action: 'stake' | 'unstake'; validator: string } | { action: 'add' } | { action: 'commission' };
  let { session, ask, balance, picture, close, done }: {
    session: StakingSession; ask: Ask; balance: string | null; picture?: Messenger['picture'];
    close: () => void; done: () => void;
  } = $props();
  const { t, format } = display();
  const { when, long, rise, returned } = stakingTime(t, format);
  const now = $derived(session.now!);
  let text = $state('');
  let password = $state('');
  let asking = $state(false);
  let busy = $state(false);
  let checked = $state.raw<Checked>();
  let issue = $state('');
  let finished = $state<{ title: string; say: string }>();
  // 'add' is for the validator this wallet runs itself.
  const validator = $derived(ask.action === 'commission' ? undefined : ask.action === 'add' ? now.address : ask.validator);
  const stakes = $derived(ask.action === 'stake' || ask.action === 'add');
  const owned = $derived(toUnits(now.own_stake?.plain ?? '') ?? 0n);
  // An amount the network just refused: the button waits for another one.
  let refused = $state(false);
  const who = $derived(validator ? session.who(validator) : undefined);
  const behind = $derived(validator ? session.behind(validator) : undefined);
  const net = $derived(validator ? session.net(validator) : undefined);
  const fee = $derived(now.fee);
  const rated = $derived(now.own ? session.rateSet(now.own.account) : null);

  const room = $derived(stakes && validator ? session.room(validator) : undefined);

  // What the wallet can stake: its balance less the fee.
  const held = $derived.by(() => {
    const have = balance ? toUnits(balance.replace(/,/g, '')) : null;
    const cost = toUnits(fee) ?? 0n;
    return have === null ? null : have > cost ? have - cost : 0n;
  });
  // What Max fills in: that, within the room there is, or what is behind the validator.
  const most = $derived.by(() => {
    if (ask.action === 'unstake') return behind ? toUnits(behind.plain) : 0n;
    if (ask.action === 'commission') return null;
    const holds = held;
    if (ask.action === 'add') {
      // More than helps would add no room, so Max stops there. With next to nothing left that helps, at what still earns.
      const { helps, fits } = checked?.helps ? checked : session.more ?? {};
      const useful = toUnits(helps ?? '') ?? 0n;
      const limit = useful >= 10n * 1_000_000_000n ? useful : toUnits(fits ?? '');
      return holds !== null && limit !== null && limit < holds ? limit : holds;
    }
    return ask.action === 'stake' && holds !== null && room !== undefined && room < holds ? room - room % 1_000_000_000n : holds;
  });
  const wrong = $derived.by(() => {
    const value = text.trim();
    if (!value) return '';
    if (ask.action === 'commission') {
      const m = /^(\d{1,2})(?:[.,](\d{1,4}))?%?$/.exec(value);
      const rate = m ? Number(m[1] + '.' + (m[2] || 0)) : NaN;
      return rate >= 0 && rate <= Number(now.most_commission) ? '' : format('Enter a commission from 0 to {0}.', now.most_commission);
    }
    const amount = toUnits(value);
    const least = toUnits(now.least) ?? 0n;
    if (amount === null || amount === 0n) return t('Enter an amount, such as 12 or 0.25.');
    if (stakes && amount < least) return format('The least you can stake is {0} ORN.', now.least);
    const crowded = ask.action === 'stake' && session.crowded(ask.validator, amount);
    if (crowded) return crowdedMessage(crowded, t, format);
    if (ask.action === 'add' ? held !== null && amount > held : most !== null && amount > most) return stakes
      ? t('That is more than this wallet holds once the fee is added.') : t('That is more than you have behind this validator.');
    return '';
  });
  const ready = $derived(!!text.trim() && !wrong && now.open && !busy && !refused);
  const added = $derived(ask.action === 'add' && !wrong ? toUnits(text) : null);
  // More of one's own stake changes the room, so that is looked up while typing and shown before anything is sent.
  const preview = previewer(order => session.stakes.check(order), result => checked = result,
    reason => { issue = stakingMessage(message(reason), t, format); refused = true; });
  onDestroy(preview.cancel);
  const title = $derived(t(ask.action === 'stake' ? 'Stake ORN' : ask.action === 'add' ? 'Stake more' : ask.action === 'unstake' ? 'Unstake ORN' : 'Set commission'));
  const label = $derived(t(checked?.caution
    ? (stakes ? 'Stake anyway' : 'Unstake anyway')
    : stakes ? 'Stake' : ask.action === 'unstake' ? 'Unstake' : 'Set commission'));

  function edit() {
    checked = undefined; issue = ''; refused = false;
    preview.cancel();
    if (ask.action === 'add' && ready) preview.ask(order());
  }
  function fill() { if (most !== null && most !== undefined) { text = plain(most); edit(); } }
  function order(): Order {
    return ask.action === 'commission'
      ? { action: 'commission', percent: text.trim().replace('%', '').replace(',', '.') }
      : ask.action === 'add' ? { action: 'add', amount: text.trim() }
      : { action: ask.action, validator: ask.validator, amount: text.trim() };
  }
  async function submit() {
    if (!ready) return;
    preview.cancel();
    busy = true; issue = '';
    try {
      // Asked of the network first. Something worth knowing is shown, and
      // pressing the button again goes ahead.
      if (!checked) {
        checked = await session.stakes.check(order());
        if (checked.caution || checked.room) return;
      }
      const sent = await session.stakes.send(order(), asking ? password : null);
      password = '';
      if (sent.earlier) {
        // A payment signed earlier had to finish first; this order is not made yet.
        checked = undefined;
        issue = t('An earlier payment was still waiting and is now final. Press the button again.');
        return;
      }
      const shown = ask.action === 'commission' ? order().action === 'commission' ? (order() as { percent: string }).percent : '' : grouped(toUnits(text.trim()) ?? 0n);
      finished = stakes
        ? { title: format('{0} ORN staked', shown), say: t('They start earning from the next hour.') }
        : ask.action === 'unstake'
          ? { title: format('{0} ORN on their way back', shown), say: returned(now.wait_hours) }
          : { title: format('Commission set to {0}%', shown), say: t('The new rate applies from the next hour.') };
      done();
    } catch (error) {
      const failure = message(error);
      if (failure === 'password: needed') { asking = true; issue = t('This wallet has a password. Type it to go on.'); }
      else if (failure === 'password: wrong') issue = t("That is not this wallet's password.");
      else { checked = undefined; issue = stakingMessage(failure, t, format); }
    } finally { busy = false; }
  }
</script>

{#snippet change(before: string, after?: string)}
  {brief(before)}{#if after}{' '}→ <b>{brief(after)}</b>{/if} ORN
{/snippet}

{#snippet foot()}
  {#if finished}
    <button class="action primary" onclick={close}>{t('Done')}</button>
  {:else}
    <button class="action primary" disabled={!ready} onclick={() => void submit()}>{#if busy}<span class="spinner"></span>{:else}{label}{/if}</button>
    <button class="action" disabled={busy} onclick={close}>{t('Cancel')}</button>
  {/if}
{/snippet}

<Modal {title} {close} {busy} size="xl" footer={foot} submit={finished ? undefined : () => void submit()}>
  {#if finished}
    <div class="finished">
      <span class="tick"><Check size={26} strokeWidth={2.6}/></span>
      <strong>{finished.title}</strong>
      <p>{finished.say}</p>
    </div>
  {:else}
    <div class="cols">
      <div class="col">
    {#if validator && who}
      <Party name={who.name} detail={who.operator ? format('Run by {0}', who.operator.name) : undefined}>
        {#snippet avatar()}
          {#if session.waiting(validator)}<Skeleton width="46px" height="46px" round/>
          {:else}<Avatar name={who.name} file={who.picture} load={picture} size={46} personal={who.personal}/>{/if}
        {/snippet}
      </Party>
    {/if}
    <Amount bind:value={text} unit={ask.action === 'commission' ? '%' : 'ORN'} disabled={busy} invalid={!!wrong} label={t(ask.action === 'commission' ? 'Commission' : 'Amount')}
      placeholder={ask.action === 'commission' && now.own && rated ? session.rate(now.own.account) ?? '0' : '0'} oninput={edit}
      max={ask.action !== 'commission' ? { label: t('Max'), pick: fill, disabled: busy || most === null } : undefined}
      note={wrong || (stakes && balance ? format('{0} ORN available', ornText(balance)) : ask.action === 'unstake' && behind ? format('{0} ORN staked', ornText(behind.amount)) : undefined)}/>
      </div>
      <div class="col">
    <dl>
      {#if ask.action === 'stake'}
        {#if net}<div><dt>{t('Commission')}</dt><dd>{session.rate(ask.validator)}%</dd></div>{/if}
        {#if room !== undefined}<div><dt>{t('Room left')}</dt><dd>{brief(grouped(room))} ORN</dd></div>{/if}
        {#if net?.raise}<div><dt>{rise(net.raise)}</dt><dd></dd></div>{/if}
        <div><dt>{t('Unstaking takes')}</dt><dd>{long(now.wait_hours)}</dd></div>
        <div><dt>{t('If it cheats')}</dt><dd>{t('You lose at least 10%')}</dd></div>
      {:else if ask.action === 'add'}
        <div><dt>{t('Your stake')}</dt><dd>{@render change(grouped(owned), added ? grouped(owned + added) : undefined)}</dd></div>
        {#if checked?.room}<div><dt>{t('Room left')}</dt><dd>{@render change(checked.room.before, checked.room.after)}</dd></div>
        {:else if room !== undefined}<div><dt>{t('Room left')}</dt><dd>{@render change(grouped(room))}</dd></div>{/if}
        <div><dt>{t('Unstaking takes')}</dt><dd>{long(now.wait_hours)}</dd></div>
        <div><dt>{t('If it cheats')}</dt><dd>{t('You lose at least 10%')}</dd></div>
      {:else if ask.action === 'unstake'}
        <div><dt>{t('Back in your balance')}</dt><dd>{when(now.wait_hours)}</dd></div>
        <div><dt>{t('Earns until')}</dt><dd>{t('The end of this hour')}</dd></div>
      {:else}
        {#if now.own && rated}
          <div><dt>{t('Current rate')}</dt><dd>{session.rate(now.own.account)}%</dd></div>
          <div><dt>{t('A cut starts')}</dt><dd>{t('From the next hour')}</dd></div>
          <div><dt>{t('A raise starts')}</dt><dd>{when(now.raise_hours)}</dd></div>
        {:else if rated === null}
          <div><dt>{t('Current rate')}</dt><dd>{t('The commission status is temporarily unavailable.')}</dd></div>
        {:else}
          <div><dt>{t('Current rate')}</dt><dd>{t('Not set')}</dd></div>
          <div><dt>{t('Your first rate starts')}</dt><dd>{t('From the next hour')}</dd></div>
        {/if}
      {/if}
      <div><dt>{t('Fee')}</dt><dd>{brief(fee)} ORN</dd></div>
    </dl>
    <p class="fine">{stakes ? t('Staked ORN leave your balance and earn from the next hour.')
      : ask.action === 'unstake' ? t('Until they are back, these ORN can still be lost if the validator cheats.')
      : t('A raise waits, so people staked behind you can leave first.')}</p>
    {#if checked?.caution}<p class="caution" role="status">{stakingMessage(checked.caution, t, format)}</p>{/if}
    {#if asking}
      <label class="password"><span>{t('Wallet password')}</span>
        <input type="password" bind:value={password} autocomplete="current-password" disabled={busy}/></label>
    {/if}
    {#if !now.open}<p class="problem" role="alert">{t("Staking hasn't opened yet.")}</p>{/if}
    {#if issue}<p class="problem" role="alert">{issue}</p>{/if}
      </div>
    </div>
  {/if}
</Modal>

<style>
  /* Side by side on a wide window, stacked on a narrow one. */
  .cols { display: grid; gap: 16px; grid-template-columns: minmax(0, 1fr); padding-bottom: 6px; }
  .col { display: grid; gap: 16px; align-content: start; min-width: 0; }
  @media (min-width: 720px) { .cols { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 28px; } }
  dl { display: grid; margin: 0; padding: 4px 16px; border-radius: 14px; background: var(--surface); border: 1px solid var(--divider); }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 10px 0; border-bottom: 1px solid var(--divider); }
  dl div:last-child { border-bottom: 0; }
  dt { color: var(--dim); }
  dd { margin: 0; font-variant-numeric: tabular-nums; text-align: right; text-wrap: balance; }
  dd b { font-weight: 600; }
  .fine { color: var(--dim); font-size: 12.5px; line-height: 1.55; }
  .caution, .problem { padding: 11px 14px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 12px; line-height: 1.5; color: var(--ink); }
  .password { display: grid; gap: 7px; color: var(--quiet); font-size: 12.5px; }
  .password input { padding: 12px 14px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 12px; color: var(--ink); font-size: 15px; outline: none; }
  .finished { display: grid; gap: 8px; justify-items: center; text-align: center; padding: 18px 0 6px; }
  .finished p { color: var(--dim); line-height: 1.5; }
  .finished strong { font-size: 20px; font-weight: 600; letter-spacing: -.025em; }
  .tick { display: grid; place-items: center; width: 56px; height: 56px; border-radius: 50%; background: var(--selected); color: var(--good); margin-bottom: 6px; }
  .spinner { width: 15px; height: 15px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; display: inline-block; animation: spin .7s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>

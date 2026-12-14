<script lang="ts">
  import UserLabel from '../messages/UserLabel.svelte';
  import { onMount, tick } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import { brief, grouped, plain, toUnits, type Checked, type Order } from '../../services/staking.ts';
  import { stakingTime, stakingMessage } from './copy.ts';
  import Avatar from './Face.svelte';
  import Skeleton from './Skeleton.svelte';
  import { message, type StakingSession } from './session.svelte.ts';

  export type Ask = { action: 'stake' | 'unstake'; validator: string } | { action: 'commission' };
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
  let field = $state<HTMLInputElement>();
  let dialog = $state<HTMLDivElement>();
  const validator = $derived(ask.action === 'commission' ? undefined : ask.validator);
  const who = $derived(validator ? session.who(validator) : undefined);
  const behind = $derived(validator ? session.behind(validator) : undefined);
  const net = $derived(validator ? session.net(validator) : undefined);
  const fee = $derived(now.fee);

  // The most the box can hold: the balance less the fee, or what is behind the validator.
  const most = $derived.by(() => {
    if (ask.action === 'unstake') return behind ? toUnits(behind.plain) : 0n;
    if (ask.action === 'commission') return null;
    const have = balance ? toUnits(balance.replace(/,/g, '')) : null;
    const cost = toUnits(fee) ?? 0n;
    return have === null ? null : have > cost ? have - cost : 0n;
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
    if (ask.action === 'stake' && amount < least) return format('The least you can stake is {0} ORN.', now.least);
    if (most !== null && amount > most) return ask.action === 'stake'
      ? t('That is more than this wallet holds once the fee is added.') : t('That is more than you have behind this validator.');
    return '';
  });
  const ready = $derived(!!text.trim() && !wrong && now.open && !busy);
  const title = $derived(t(ask.action === 'stake' ? 'Stake ORN' : ask.action === 'unstake' ? 'Unstake ORN' : 'Set commission'));
  const label = $derived(t(checked?.caution
    ? (ask.action === 'stake' ? 'Stake anyway' : 'Unstake anyway')
    : ask.action === 'stake' ? 'Stake' : ask.action === 'unstake' ? 'Unstake' : 'Set commission'));

  onMount(() => { void tick().then(() => (field ?? dialog)?.focus()); });
  function edit() { checked = undefined; issue = ''; }
  function fill() { if (most !== null && most !== undefined) { text = plain(most); edit(); } }
  function order(): Order {
    return ask.action === 'commission'
      ? { action: 'commission', percent: text.trim().replace('%', '').replace(',', '.') }
      : { action: ask.action, validator: ask.validator, amount: text.trim() };
  }
  async function submit() {
    if (!ready) return;
    busy = true; issue = '';
    try {
      // Asked of the network first. Something worth knowing is shown, and
      // pressing the button again goes ahead.
      if (!checked) {
        checked = await session.stakes.check(order());
        if (checked.caution) return;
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
      finished = ask.action === 'stake'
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
  function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape' && !busy) { event.stopPropagation(); close(); }
  }
</script>

<svelte:window onkeydown={keydown}/>
<div class="overlay">
  <button class="veil" tabindex="-1" aria-label={t('Cancel')} disabled={busy} onclick={close}></button>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" bind:this={dialog}>
    <div class="bar"><h3>{title}</h3>
      <button class="icon" disabled={busy} aria-label={t('Close')} onclick={close}><X size={16}/></button></div>
    {#if finished}
      <div class="finished">
        <span class="tick"><Check size={22} strokeWidth={2.6}/></span>
        <strong>{finished.title}</strong>
        <p>{finished.say}</p>
        <button class="action primary" onclick={close}>{t('Done')}</button>
      </div>
    {:else}
      {#if validator && who}
        <div class="who">
          {#if session.waiting(validator)}<Skeleton width="40px" height="40px" round/><div style="gap:7px"><Skeleton width="120px" height="14px"/></div>
          {:else}<Avatar name={who.name} file={who.picture} load={picture} size={40} personal={who.personal}/>
          <div><b>{who.name}</b>
            {#if who.operator}
              <small><UserLabel person={who.operator} load={picture} label={format('Run by {0}', who.operator.name)}/></small>
            {/if}
          </div>
          {/if}
        </div>
      {/if}
      <label>
        <span class="row"><span>{t(ask.action === 'commission' ? 'Commission' : 'Amount')}</span>
          <small>{#if ask.action === 'stake' && balance}{format('{0} ORN available', balance)}{:else if ask.action === 'unstake' && behind}{format('{0} ORN staked', behind.amount)}{/if}</small></span>
        <span class="box">
          <input bind:this={field} bind:value={text} oninput={edit} inputmode="decimal" autocomplete="off" disabled={busy}
            placeholder={ask.action === 'commission' && now.own && now.rate_set ? session.rate(now.own.account) ?? '0' : '0'}
            onkeydown={e => { if (e.key === 'Enter') void submit(); }}/>
          <span class="unit">{ask.action === 'commission' ? '%' : 'ORN'}</span>
          {#if ask.action !== 'commission'}<button class="max" type="button" disabled={busy || most === null} onclick={fill}>{t('Max')}</button>{/if}
        </span>
        {#if wrong}<small class="bad">{wrong}</small>{/if}
      </label>
      <dl>
        {#if ask.action === 'stake'}
          {#if net}<div><dt>{t('Commission')}</dt><dd>{session.rate(ask.validator)}%</dd></div>{/if}
          {#if net?.raise}<div><dt>{rise(net.raise)}</dt><dd></dd></div>{/if}
          <div><dt>{t('Unstaking takes')}</dt><dd>{long(now.wait_hours)}</dd></div>
          <div><dt>{t('If it cheats')}</dt><dd>{t('You lose at least 10%')}</dd></div>
        {:else if ask.action === 'unstake'}
          <div><dt>{t('Back in your balance')}</dt><dd>{when(now.wait_hours)}</dd></div>
          <div><dt>{t('Earns until')}</dt><dd>{t('The end of this hour')}</dd></div>
        {:else}
          {#if now.own && now.rate_set}
            <div><dt>{t('Current rate')}</dt><dd>{session.rate(now.own.account)}%</dd></div>
            <div><dt>{t('A cut starts')}</dt><dd>{t('From the next hour')}</dd></div>
            <div><dt>{t('A raise starts')}</dt><dd>{when(now.raise_hours)}</dd></div>
          {:else}
            <div><dt>{t('Current rate')}</dt><dd>{t('Not set')}</dd></div>
            <div><dt>{t('Your first rate starts')}</dt><dd>{t('From the next hour')}</dd></div>
          {/if}
        {/if}
        <div><dt>{t('Fee')}</dt><dd>{brief(fee)} ORN</dd></div>
      </dl>
      <p class="fine">{ask.action === 'stake' ? t('Staked ORN leave your balance and earn from the next hour.')
        : ask.action === 'unstake' ? t('Until they are back, these ORN can still be lost if the validator cheats.')
        : t('A raise waits, so people staked behind you can leave first.')}</p>
      {#if checked?.caution}<p class="caution" role="status">{stakingMessage(checked.caution, t, format)}</p>{/if}
      {#if asking}
        <label><span class="row"><span>{t('Wallet password')}</span></span>
          <span class="box"><input type="password" bind:value={password} autocomplete="current-password" disabled={busy}
            onkeydown={e => { if (e.key === 'Enter') void submit(); }}/></span></label>
      {/if}
      {#if !now.open}<p class="problem" role="alert">{t("Staking hasn't opened yet.")}</p>{/if}
      {#if issue}<p class="problem" role="alert">{issue}</p>{/if}
      <div class="buttons">
        <button class="action" disabled={busy} onclick={close}>{t('Cancel')}</button>
        <button class="action primary" disabled={!ready} onclick={() => void submit()}>{#if busy}<span class="spinner"></span>{:else}{label}{/if}</button>
      </div>
    {/if}
  </div>
</div>

<style>
  .overlay { position: fixed; inset: 0; z-index: 14; display: grid; place-items: center; }
  .veil { position: absolute; inset: 0; background: #0007; width: 100%; height: 100%; }
  .dialog { position: relative; outline: none; background: var(--panel); padding: 15px 20px 20px; width: min(430px, 94vw); max-height: 88vh; overflow: auto;
    border-radius: 15px; border: 1px solid var(--stroke); box-shadow: 0 18px 58px #0004; display: grid; gap: 14px; font-size: 13px; }
  .bar { display: flex; align-items: center; justify-content: space-between; }
  h3 { margin: 0; font-size: 15px; font-weight: 560; }
  small { color: var(--dim); font-size: 12px; }
  .who { display: flex; align-items: center; gap: 11px; }
  .who div { display: grid; }
  label { display: grid; gap: 6px; }
  .row { display: flex; align-items: baseline; justify-content: space-between; color: var(--quiet); font-size: 12.5px; }
  .box { display: flex; align-items: center; gap: 8px; padding: 0 10px; background: var(--surface); border: 1px solid var(--stroke); border-radius: 8px; }
  .box:focus-within { border-color: var(--accent); }
  input { flex: 1; min-width: 0; padding: 11px 2px; background: none; border: 0; color: var(--ink); font: inherit; font-size: 15px; outline: none; font-variant-numeric: tabular-nums; }
  .unit { color: var(--dim); font-size: 12.5px; }
  .max { font-size: 11.5px; color: var(--quiet); background: var(--selected); border-radius: 5px; padding: 3px 8px; }
  .max:hover:enabled { color: var(--ink); }
  .bad { color: var(--ink); }
  dl { display: grid; margin: 0; border-top: 1px solid var(--divider); }
  dl div { display: flex; justify-content: space-between; gap: 14px; padding: 9px 0; border-bottom: 1px solid var(--divider); }
  dt { color: var(--dim); }
  dd { margin: 0; font-variant-numeric: tabular-nums; text-align: right; }
  .fine { margin: -4px 0 0; color: var(--dim); font-size: 12px; line-height: 1.5; }
  .caution, .problem { margin: 0; padding: 10px 12px; background: var(--surface); border-radius: 8px; line-height: 1.5; color: var(--quiet); }
  .buttons { display: flex; gap: 8px; }
  .buttons .action { flex: 1; min-height: 38px; }
  .primary { background: var(--ink); color: var(--background); }
  .primary:enabled:hover { background: var(--accent); color: var(--background); }
  .primary:disabled { opacity: .45; }
  .finished { display: grid; gap: 8px; justify-items: center; text-align: center; padding: 14px 0 4px; }
  .finished p { margin: 0 0 10px; color: var(--dim); }
  .finished strong { font-size: 17px; font-weight: 540; letter-spacing: -.02em; }
  .finished .action { width: 100%; min-height: 38px; }
  .tick { display: grid; place-items: center; width: 46px; height: 46px; border-radius: 50%; background: var(--selected); color: var(--good); }
  .spinner { width: 14px; height: 14px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; display: inline-block; animation: spin .7s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>

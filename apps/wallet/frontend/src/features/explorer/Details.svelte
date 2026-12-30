<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import CopyButton from '../../components/CopyButton.svelte';
  import { display } from '../../preferences.svelte.ts';
  import WalletLabel from './WalletLabel.svelte';
  import WalletFace from './WalletFace.svelte';
  import type { ExplorerNames } from './names.ts';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import { dateTime, entryTitle, entryValidator, isExchange, orn, type CheckpointInfo, type AddressInfo, type Target } from '../../services/explorer.ts';

  let { data, open, sendTo, wallets }: {
    data: CheckpointInfo | AddressInfo; wallets: ExplorerNames; open: (target: Target, remember?: boolean) => void;
    sendTo?: (address: string) => void } = $props();
  const { t, settings } = display();
  const tabs = ['Mining rewards', 'Staking rewards', 'Validators', 'Fingerprints'] as const;
  let tab = $state<(typeof tabs)[number]>('Mining rewards');
  let limit = $state(50);
  const payments = $derived('checkpoint' in data && data.rewards?.known
    ? (tab === 'Mining rewards' ? data.rewards.miners : data.rewards.stakers) : []);
  $effect(() => {
    if ('address' in data) {
      const shown = data.activity.slice(0, limit);
      if (shown.some(item => entryValidator(item, data.address))) wallets.lookupValidators();
      wallets.lookup([data.address, ...shown.map(item => isExchange(item) ? null : item.counterparty)]);
    } else if (tab === 'Validators') {
      wallets.lookup(data.validators.map(v => v.account));
    } else if (tab !== 'Fingerprints') {
      wallets.lookup(payments.slice(0, limit).map(p => p.address));
    }
  });
</script>

{#snippet figure(value: string)}
  {@const amount = orn(value)}
  <dd class:precise={amount.length > 13} title={amount + ' ORN'}>{amount}</dd>
{/snippet}

{#snippet fingerprint(label: string, text: string)}
  <div class="hash">
    <div><p>{label}</p><code>{text}</code></div>
    <CopyButton {text} label={t('Copy') + ' · ' + label}/>
  </div>
{/snippet}

{#if 'checkpoint' in data}
  {@const c = data.checkpoint}
  {@const rewards = data.rewards}
  <div class="title">
    <h2>{t('Checkpoint')} #{c.epoch}</h2>
    <time>{dateTime(c.time, settings.language)}</time>
    <button class="action" disabled={c.epoch === 0} onclick={() => open({ kind: 'checkpoint', epoch: c.epoch - 1 }, false)}>
      <ChevronLeft size={14}/>{c.epoch ? '#' + (c.epoch - 1) : '—'}
    </button>
    <button class="action" disabled={c.epoch >= data.latest} onclick={() => open({ kind: 'checkpoint', epoch: c.epoch + 1 }, false)}>
      #{c.epoch + 1}<ChevronRight size={14}/>
    </button>
  </div>
  <dl class="facts">
    <div><dt>{t('Transactions')}</dt><dd>{c.payments.toLocaleString(settings.language)}</dd></div>
    <div><dt>{t('ORN released')}</dt>{@render figure(c.released)}</div>
    <div><dt>{t('Miners paid')}</dt><dd>{rewards?.known ? rewards.miners.length.toLocaleString(settings.language) : '—'}</dd></div>
    <div><dt>{t('Agreed by')}</dt><dd>{c.agreed.length} <small>/ {c.of}</small></dd></div>
  </dl>
  <div class="sections">
    {#each tabs as item}
      <button class="ui-chip" aria-pressed={item === tab} onclick={() => { tab = item; limit = 50; }}>{t(item)}</button>
    {/each}
    {#if rewards?.math}<span class="context">{rewards.math}</span>{/if}
  </div>
  {#if tab === 'Fingerprints'}
    {@render fingerprint(t("This checkpoint's fingerprint"), c.digest)}
    {@render fingerprint(t("State after it: every account's balance, as one fingerprint"), c.state)}
    {#if c.epoch > 0 && data.previous}{@render fingerprint(t('The checkpoint before it'), data.previous)}{/if}
  {:else if tab === 'Validators'}
    <div data-sticky-header="rail" class="line head validators"><span>{t('Validator')}</span><span>{t('Wallet')}</span><span>{t('ORN staked')}</span><span>{t('Agreed')}</span></div>
    {#each data.validators as v (v.seat)}
      <button class="line validators" disabled={!v.account} onclick={() => v.account && open({ kind: 'address', address: v.account })}>
        <strong>{v.known_as || t(v.account ? 'Validator' : 'Launch validator') + ' ' + (v.seat + 1)}</strong>
        {#if v.account}<WalletLabel address={v.account} name={wallets.get(v.account)}/>
        {:else}<span>—</span>{/if}
        <span>{v.suspended ? t('Vote suspended') : v.account ? orn(v.stake) : '—'}</span><b class:good={v.agreed}>{t(v.agreed ? 'Agreed' : "Didn't answer")}</b>
        {#if v.account}<ChevronRight size={14}/>{/if}
      </button>
    {:else}<div class="empty">{t('No results')}</div>{/each}
  {:else if !rewards?.known}
    <div class="empty">{t('Not recorded')}</div>
  {:else}
    <div data-sticky-header="rail" class="line head payouts"><span>#</span><span>{t('Wallet')}</span><span>{t('Amount')} · ORN</span></div>
    {#each payments.slice(0, limit) as p, i}
      <button class="line payouts" onclick={() => open({ kind: 'address', address: p.address })}>
        <span>{i + 1}</span><WalletLabel address={p.address} name={wallets.get(p.address)}/><b class="good">+{orn(p.amount)}</b><ChevronRight size={14}/>
      </button>
    {:else}<div class="empty">{t('No rewards yet')}</div>{/each}
    {#if payments.length > limit}<button class="more action" onclick={() => limit += 50}>{t('Show more')}</button>{/if}
  {/if}
{:else}
  <div class="title">
    <WalletFace address={data.address} name={wallets.get(data.address)} size={44}/>
    <div class="account">
      <h2><WalletLabel address={data.address} name={wallets.get(data.address)} heading/></h2>
      <div class="address">
        <code>{data.address}</code>
        <CopyButton text={data.address} label={t('Copy address')}/>
      </div>
    </div>
    {#if sendTo}<button class="action" onclick={() => 'address' in data && sendTo?.(data.address)}>{t('Send ORN')}</button>{/if}
  </div>
  <dl class="facts">
    <div><dt>{t('ORN held')}</dt>{@render figure(data.balance)}</div>
    <div><dt>{t('ORN staked')}</dt>{@render figure(data.staked)}</div>
    <div><dt>{t('Unstaking')} · ORN</dt>{@render figure(data.returning)}</div>
    <div><dt>{t('transactions sent')}</dt><dd>{data.payments_made.toLocaleString(settings.language)}</dd></div>
  </dl>
  <div class="sections"><strong>{t('Activity')}</strong>
    <span class="context">{data.more ? t('The latest 500') : data.activity.length}</span>
  </div>
  <div data-sticky-header="rail" class="line head movements"><span>{t('Activity')}</span><span>{t('Date')}</span><span>{t('Checkpoint')}</span><span>{t('Wallet')}</span><span>{t('Amount')} · ORN</span></div>
  {#each data.activity.slice(0, limit) as item}
    {@const staked = entryValidator(item, data.address)}
    {@const validator = staked ? wallets.validator(staked) : undefined}
    {@const other = item.counterparty ?? (validator ? staked : null)}
    <div class="line movements">
      <strong>{t(entryTitle(item))}</strong>
      <span>{item.time ? dateTime(item.time, settings.language) : t('This hour')}</span>
      {#if item.time}<button onclick={() => open({ kind: 'checkpoint', epoch: item.epoch })}>#{item.epoch}</button>
      {:else}<span>—</span>{/if}
      {#if other}
        <button title={other} onclick={() => open({ kind: 'address', address: other })}>
          {#if isExchange(item)}<span class="trade"><i><ArrowLeftRight size={14}/></i>{t('Exchange')}</span>
          {:else}<WalletLabel address={other} name={validator ?? wallets.get(other)} compact/>{/if}
        </button>
      {:else}<span>—</span>{/if}
      <b class:good={item.kind !== 'sent'}>{item.kind === 'sent' ? '−' : '+'}{orn(item.amount)}</b>
    </div>
  {:else}<div class="empty">{t('Nothing here yet.')}</div>{/each}
  {#if limit < data.activity.length}<button class="more action" onclick={() => limit += 50}>{t('Show more')}</button>{/if}
{/if}

<style>
  .title, .hash { display: flex; align-items: center; gap: 10px; padding-block: 22px; border-bottom: 1px solid var(--stroke); margin-inline: calc(var(--gutter, 0px) * -1); padding-inline: var(--gutter, 0px); }
  h2 { font-size: 17px; font-weight: 540; letter-spacing: -.024em; }
  time, .hash p { color: var(--dim); font-size: 12px; }
  time { margin-right: auto; }
  .hash p { margin-bottom: 7px; }
  .hash { justify-content: space-between; }
  .title code, .hash code { user-select: text; -webkit-user-select: text; }
  .account { min-width: 0; }
  .address { display: flex; align-items: center; gap: 6px; margin-top: 2px; }
  .address code { overflow-wrap: anywhere; }
  .account + .action { flex: none; margin-left: auto; }
  .validators { grid-template-columns: 27fr minmax(0, 32fr) 21fr 20fr 16px; }
  .payouts { grid-template-columns: 5fr 70fr 25fr 16px; }
  .movements { grid-template-columns: 18fr 22fr 14fr minmax(0, 25fr) 21fr; }
  .movements > button { min-width: 0; }
  .line.movements > :is(:nth-child(3), :nth-child(4)) { text-align: left; }
  .movements button { color: var(--ink); }
  .trade { display: flex; align-items: center; gap: 7px; }
  .trade i { display: grid; place-items: center; flex: 0 0 22px; color: var(--dim); }
  .movements button:hover { color: var(--accent); }
  .movements button:focus-visible { background: var(--selected); border-radius: 4px; }
  /* iPhone: no sideways scrolling. Activity takes two lines: what and how much,
     then when and with whom. */
  /* iPhone: the checkpoint's name and time stacked, Previous and Next beside them. */
  :global(.phone) .title { padding-block: 16px; }
  :global(.phone) .title:has(time) { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; column-gap: 8px; row-gap: 2px; }
  :global(.phone) .title time { grid-area: 2 / 1; margin: 0; }
  :global(.phone) .title:has(time) h2 { grid-area: 1 / 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  :global(.phone) .title:has(time) .action { grid-row: 1 / 3; white-space: nowrap; padding-inline: 10px; gap: 2px; }
  /* An address: the face and name with the full address, then Send across. */
  :global(.phone) .title:not(:has(time)) { flex-wrap: wrap; align-items: flex-start; column-gap: 12px; row-gap: 14px; }
  :global(.phone) .account { flex: 1; }
  :global(.phone) .account + .action { flex: 1 1 100%; justify-content: center; margin: 0; }
  :global(.phone) .payouts { grid-template-columns: 1.5rem minmax(0, 1fr) auto 14px; }
  :global(.phone) .payouts > :global(:first-child) { white-space: nowrap; }
  :global(.phone) .line.head.payouts > :global(:nth-child(3)) { overflow: visible; }
  :global(.phone) .hash { gap: 12px; }
  :global(.phone) .hash code { overflow-wrap: anywhere; }
  :global(.phone) .validators { grid-template-columns: minmax(0, 1fr) auto auto 14px; }
  :global(.phone) .validators > :global(:nth-child(2)) { display: none; }
  :global(.phone) .line.head.movements { display: none; }
  :global(.phone) .line.movements { grid-template-columns: minmax(0, 1fr) auto; grid-template-areas: "kind amount" "date who"; row-gap: 3px; }
  :global(.phone) .line.movements > :global(:nth-child(1)) { grid-area: kind; }
  :global(.phone) .line.movements > :global(:nth-child(2)) { grid-area: date; text-align: left; font-size: 12px; }
  :global(.phone) .line.movements > :global(:nth-child(3)) { display: none; }
  :global(.phone) .line.movements > :global(:nth-child(4)) { grid-area: who; justify-self: end; max-width: 100%; }
  :global(.phone) .line.movements > :global(span:nth-child(4)) { visibility: hidden; }
  :global(.phone) .line.movements > :global(:nth-child(5)) { grid-area: amount; }
</style>

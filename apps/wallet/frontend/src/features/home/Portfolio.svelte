<script lang="ts">
  import { onMount } from 'svelte';
  import { shortAddress } from '../../components/format.ts';
  import Receive from './Receive.svelte';
  import LookalikeWarning from '../send/LookalikeWarning.svelte';
  import Suspicious from '../activity/Suspicious.svelte';
  import { imitated, markSuspicious, type Known } from '../../services/lookalike.ts';
  import { knownAddresses, pastPayments } from '../../services/payments.ts';
  import SendFields from '../send/SendFields.svelte';
  import NetworkRecipient from '../send/NetworkRecipient.svelte';
  import Avatar from '../messages/Avatar.svelte';
  import { checkPayee, usernameTerm, type Payee } from '../../services/portfolio.ts';
  import type { PhoneTransfers, TransferTarget } from '../../services/portfolio.ts';
  import PortfolioHoldings from './PortfolioHoldings.svelte';
  import BalanceCard from './BalanceCard.svelte';
  import Worth from './Worth.svelte';
  import type { ExchangeSession } from '../exchange/session.svelte.ts';
  import SolanaSwapAction from './SolanaSwapAction.svelte';
  import Activity from '../activity/Activity.svelte';
  import { compact, indexActivity, matches, startOfPeriod, type Filter, type Period } from '../activity/activity.ts';
  import { briefAmount, formatAmount } from '../../services/amount.ts';
  import { loadNetworkBalances, payments, type HistoryPage, type Payment, type NetworkHome } from '../../services/portfolio.ts';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowDownLeft from '@lucide/svelte/icons/arrow-down-left';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import Sliders from '@lucide/svelte/icons/sliders-horizontal';
  import Modal from '../../components/Modal.svelte';
  import Mark from '../../components/Mark.svelte';
  import UnlockAddresses from '../../components/UnlockAddresses.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { ornPrice, parseTrades, perDollar } from '../../services/market.ts';
  import { key, networkTabs, quantity, valuation, visible, type Balances, type Catalog, type Holding, type PortfolioClient, type Receipt, type Review } from '../../services/portfolio.ts';
  import type { TransferQuote, TransferReceipt } from '../../services/payments.ts';
  import type { Snapshot, Unit } from '../../services/wallet.ts';

  let { market, snapshot, inOrders, client, close, select, tab, privacy, present, phoneTransfers, swap, inspect = false,
    sending = $bindable(false), launch, start = $bindable() }: {
    /** Where the person's currency and its rate come from; dollars without it. */
    market?: ExchangeSession;
    phoneTransfers?: PhoneTransfers; inspect?: boolean; sending?: boolean;
    swap?: () => void;
    launch?: (target: TransferTarget) => void; start?: TransferTarget;
    present?: (state: NetworkHome) => void;
    tab?: number; privacy?: () => void;
    snapshot: Snapshot; /** ORN locked in sell orders, beside the balance. */ inOrders?: string; client: PortfolioClient; close: () => void;
    select: (unit: Unit, action?: 'Send' | 'Receive') => void;
  } = $props();
  const { settings, t, format } = display();
  const owner = $derived(snapshot.overview.address);
  const currency = $derived(perDollar(market?.money ?? 'usd', market?.rates ?? {}));
  const cash = $derived(new Intl.NumberFormat(settings.language, { style: 'currency', currency: currency.code.toUpperCase() }));
  const solana = -1;
  let catalog = $state.raw<Catalog>();
  let balances = $state<Record<number, Balances>>({});
  let dollars = $state.raw<Record<string, number | null>>({});
  /** Each coin's price in the person's currency. */
  const prices = $derived(Object.fromEntries(Object.entries(dollars).map(([unit, price]) => [unit, price && price * currency.rate])));
  let hideEmpty = $state(false);
  let hidden = $state<string[]>([]);
  let mode = $state<'list' | 'edit' | 'all' | 'asset' | 'send' | 'receive' | 'review'>('list');
  let selected = $state('');
  let amount = $state('');
  let to = $state('');
  let payee = $state.raw<Payee>();
  let review = $state.raw<Review>();
  let receipt = $state.raw<Receipt | null>();
  // One receipt guards sends across a network. Only its own token can show the details.
  let checking = $state(false);
  let statusError = $state('');
  const pending = $derived(!!receipt && !receipt.stale && ['Unknown', 'Pending', 'pending', 'confirmed'].includes(receipt.status));
  const repeatPayment = $derived(!!review && !!receipt && (receipt.status === 'NonceUsed' || receipt.status === 'Replaced')
    && receipt.summary.unit === review.summary.unit
    && receipt.summary.recipient.toLowerCase() === review.summary.recipient.toLowerCase());
  let acknowledged = $state(false);
  let error = $state('');
  let busy = $state(false);
  let loading = $state(false);
  const lifetime = new AbortController();
  let revision = 0;
  let lookup = 0;

  const rows = $derived.by((): Holding[] => {
    const list: Holding[] = [{ chain: -2, unit: 'ORN', name: 'Orien', balance: snapshot.overview.balance, inOrders, existing: 'ORN', address: owner }];
    for (const unit of ['SOL', 'USDC', 'USDT'] as const) {
      list.push({ chain: solana, unit, name: 'Solana', address: catalog?.addresses?.solana,
        balance: unit === 'USDT' ? balances[solana]?.USDT ?? null : snapshot.otherAssets?.find(a => a.unit === unit)?.balance ?? null,
        existing: unit === 'USDT' ? undefined : unit });
    }
    for (const { chain, name, units } of catalog?.networks ?? []) {
      for (const unit of units) list.push({ chain, name, unit, balance: balances[chain]?.[unit] ?? null,
        address: chain === 0 ? catalog?.addresses?.bitcoin : catalog?.addresses?.evm });
    }
    return list;
  });
  // Keep the real amounts for transfers, but don't let zero filtering or
  // funded-first sorting reveal holdings while balances are hidden.
  const displayRows = $derived(settings.hidden ? rows.map(row => ({ ...row, balance: null })) : rows);
  const shown = $derived(visible(displayRows, hideEmpty, hidden, mode !== 'list'));
  const value = $derived(valuation(rows, prices));
  const tokens = $derived(rows.filter(row => row.chain === tab));
  const asset = $derived(rows.find(row => key(row) === selected));
  const logo = (row: Holding) => row.unit === 'USDT' ? 'usdt' : row.unit === 'USDC' ? 'USDC' :
    row.existing ?? networkTabs.find(n => n.id === row.chain)?.logo;
  function save() {
    try { localStorage.setItem('portfolio-display-v1', JSON.stringify({ hideEmpty, hidden })); } catch { /* optional */ }
  }
  onMount(() => {
    try {
      const prefs = JSON.parse(localStorage.getItem('portfolio-display-v1') ?? '{}');
      hideEmpty = prefs.hideEmpty === true;
      if (Array.isArray(prefs.hidden)) hidden = prefs.hidden.filter((s: unknown) => typeof s === 'string');
    } catch { /* defaults show everything */ }
    void refresh();
    return () => { revision++; lookup++; historyId++; lifetime.abort(); };
  });

  export async function refresh() {
    if (loading || lifetime.signal.aborted) return;
    const id = ++revision;
    const address = owner;
    const network = tab;
    const current = () => id === revision && owner === address && tab === network;
    loading = true;
    error = '';
    try {
      const info = await client.request<Catalog>(address, { kind: 'catalog' });
      if (!current()) return;
      if (info.addresses && !info.addresses.solana) throw 'Update the native wallet to verify receive addresses.';
      if (info.addresses) client.verifiedSolana(owner, info.addresses.solana);
      catalog = info;
      if (tab !== undefined) {
        const requested = !selected && start?.chain === tab ? start : undefined;
        start = undefined;
        const initial = requested ? tokens.find(row => row.unit === requested.unit)
          : tokens.find(row => key(row) === selected) ?? (tab === solana ? tokens.find(row => row.unit === 'USDT') : tokens[0]);
        if (!initial) throw 'This network is unavailable.';
        if (!selected) choose(initial, requested?.action);
        else if (mode === 'asset') void status(initial);
      } else if (mode === 'asset' && asset) void status(asset);
      balances = {};
      dollars = {};
      const rates = tab !== undefined && (!market || tab === solana) ? Promise.resolve<Record<string, number | null>>({}) : client.request<Record<string, number | null>>(owner, { kind: 'prices' });
      const history = tab !== undefined ? undefined : client.history().then(r => ornPrice(parseTrades(r.swaps))).catch(() => undefined);
      const usd = Promise.all([rates, history]).then(([p, orn]) => {
        if (id !== revision) return;
        if (p.SOL && orn) p.ORN = p.SOL * orn;
        dollars = p;
      });
      const jobs: Promise<void>[] = [];
      if (info.addresses && network !== undefined) {
        const units = network === solana ? ['USDT'] : tokens.map(token => token.unit);
        jobs.push(loadNetworkBalances(client, address, network, units, result => {
          if (current()) balances[network] = result;
        }, lifetime.signal));
        // SOL and USDC have their own refresh. Don't hold USDT's retry button
        // hostage to the other two balances.
        if (network === solana) void client.refreshSolana().catch(() => {});
      } else if (info.addresses) {
        for (const { chain } of info.networks) {
          jobs.push(client.request<Balances>(address, { kind: 'balances', chain })
            .then(result => { if (current()) balances[chain] = result; }));
        }
        jobs.push(client.refreshSolana(), client.request<string>(address, { kind: 'solana_usdt' })
          .then(USDT => { if (current()) balances[solana] = { USDT }; }));
      }
      await Promise.allSettled([...jobs, usd]);
    } catch (e) {
      if (id === revision) error = /chain_request.*not found/i.test(String(e))
        ? 'Update the native wallet to use these networks.' : String(e);
    }
    finally { if (id === revision) loading = false; }
  }

  function back() {
    error = ''; review = undefined;
    if (mode === 'review') mode = 'send';
    else if (mode === 'send' || mode === 'receive') mode = 'asset';
    else { mode = 'list'; lookup++; selected = ''; receipt = undefined; }
  }
  function choose(row: Holding, next?: TransferTarget['action']) {
    clearFilters();
    historyId++;
    historyPage = undefined; historyError = ''; reading = false; detail = undefined;
    selected = key(row); mode = 'asset'; amount = ''; to = ''; payee = undefined; error = ''; receipt = undefined;
    review = undefined;
    const ready = status(row);
    const request = lookup;
    if (next) void ready.then(() => {
      if (lookup === request && key(row) === selected && mode === 'asset') open(next);
    });
  }
  function convert(r: TransferReceipt): Receipt {
    return { summary: { network: 'Solana', unit: r.asset ?? 'SOL', recipient: r.recipient, amount: r.amount, fee: '', estimate: false },
      time: r.time, hash: r.signature, status: r.state };
  }
  async function status(row: Holding) {
    const id = ++lookup;
    checking = false;
    statusError = '';
    if (tab !== undefined && row.address && !row.existing) void readHistory(row);
    if (!row.address || row.existing || !catalog?.canSend) return;
    checking = true;
    try {
      if (row.chain === solana) {
        const last = await client.usdt<TransferReceipt | null>(owner, { kind: 'receipt' });
        if (lookup === id) receipt = last && convert(last);
      } else {
        const last = await client.request<Receipt | null>(owner, { kind: 'receipt', chain: row.chain });
        if (lookup === id) receipt = last;
      }
    } catch (e) { if (lookup === id) statusError = String(e); }
    finally { if (lookup === id) checking = false; }
  }
  async function run(operation: () => Promise<void>) {
    if (busy) return;
    busy = true; error = '';
    if (inspect) sending = true;
    try { await operation(); } catch (e) { error = String(e); }
    finally { busy = false; if (inspect) sending = false; }
  }
  async function setup() {
    await client.request(owner, { kind: 'setup' });
    await refresh();
  }
  // The shared unlock strip shows its own progress and errors.
  async function unlockAddresses() {
    if (busy) return;
    busy = true; error = '';
    if (inspect) sending = true;
    try { await setup(); }
    finally { busy = false; if (inspect) sending = false; }
  }
  async function quote(row: Holding, active?: () => boolean) {
    const person = payee;
    if (person && (person.address !== to || person.chain !== row.chain)) throw 'Choose the recipient again.';
    let result: Review;
    if (row.chain === solana) {
      const q = await client.usdt<TransferQuote>(owner, { kind: 'quote', asset: 'USDT', amount: amount.trim(), to: to.trim() });
      result = { id: q.id, summary: { network: row.name, unit: row.unit, recipient: q.recipient, amount: q.amount,
        fee: q.fee + ' SOL' + (q.account_deposit ? ' + ' + q.account_deposit + ' SOL account deposit' : ''), estimate: false } };
    } else {
      result = await client.request<Review>(owner, { kind: 'quote', chain: row.chain, unit: row.unit, to, amount });
    }
    if (active && !active()) return;
    if (person && (person !== payee || result.summary.recipient !== person.address)) throw 'Choose the recipient again.';
    review = result;
    acknowledged = false;
    checked = '';
    mode = 'review';
  }
  async function approve(row: Holding, id: number) {
    if (payee) {
      if (review?.id !== id || !eligible) throw 'Review this payment again.';
      const version = revision;
      await checkPayee(client, row, payee, review.summary.recipient);
      if (version !== revision) throw 'Review this payment again.';
      if (key(row) !== selected || review?.id !== id || !eligible) throw 'Review this payment again.';
    }
    lookup++;
    checking = false;
    try {
      receipt = row.chain === solana ? convert(await client.usdt<TransferReceipt>(owner, { kind: 'send', id }))
        : await client.request<Receipt>(owner, { kind: 'send', id });
      amount = ''; to = ''; payee = undefined;
      void refresh();
    } catch (e) { void status(row); throw e; }
    finally { review = undefined; mode = 'asset'; }
  }
  let filter = $state<Filter>('All');
  let period = $state<Period>('All time');
  let detail = $state.raw<Payment>();
  let historyId = 0;
  let historyPage = $state.raw<HistoryPage>();
  let historyError = $state('');
  let retryCursor = $state<string | null>(null);
  let reading = $state(false);
  async function readHistory(row: Holding, cursor: string | null = null) {
    const id = ++historyId;
    reading = true;
    historyError = '';
    try {
      const page = await client.request<HistoryPage>(owner, { kind: 'history', chain: row.chain, unit: row.unit, cursor });
      if (id !== historyId) return;
      if (!Array.isArray(page?.entries) || (cursor && page.next === cursor)) throw 'Invalid history';
      historyPage = cursor && historyPage ? {
        ...page, entries: [...historyPage.entries, ...page.entries], incomplete: historyPage.incomplete || page.incomplete,
        through: historyPage.through,
      } : page;
    } catch (e) {
      if (id !== historyId) return;
      retryCursor = cursor;
      historyError = /unknown variant.*history|invalid args.*chain_request/i.test(String(e))
        ? 'Update the native wallet to load network activity.'
        : cursor ? 'Could not load older activity.' : 'Network activity unavailable.';
    } finally {
      if (id === historyId) reading = false;
    }
  }
  const settled = (r: Receipt) => r.status === 'Confirmed' || r.status === 'finalized';
  const records = $derived(payments(historyPage, receipt, asset?.unit));
  const paid = $derived(records.map(r => ({
    direction: r.sent ? 'sent' as const : 'received' as const, counterparty: r.peer, kind: 'payment' as const, amount: r.amount,
    fee: r.fee, time: r.time, note: null, reference: r.hash, finalized: r.finalized,
  })));
  const known = $derived<Known[]>([...knownAddresses(snapshot), ...asset?.address ? [{ address: asset.address, name: snapshot.walletName }] : []]);
  const past = $derived([...asset?.chain === solana ? pastPayments(snapshot, 'USDT') : [], { unit: asset?.unit ?? '', entries: paid }]);
  const marked = $derived(markSuspicious(paid, asset?.unit ?? '', known, past));
  // By transaction: the address its sender's was made to look like.
  const imitations = $derived(new Map(marked.flatMap(r => r.imitates ? [[r.reference, r.imitates]] : [])));
  // A member picked by name has the address the Market vouches for.
  const lookalike = $derived(review && !payee ? imitated(review.summary.recipient, known, past) : undefined);
  let checked = $state('');
  const entries = $derived(indexActivity(marked).filter(row => matches(row, filter) && row.time >= startOfPeriod(period)));
  const loadingHistory = $derived((loading && !catalog) || (reading && !historyPage && !records.length));
  const emptyText = $derived(!asset?.address || historyError || historyPage?.incomplete ? t('Not available')
    : historyPage?.next ? 'No payments in this range' : t('No payments yet'));
  function date(seconds: number) {
    return new Date(seconds * 1000).toLocaleString(settings.language, { dateStyle: 'medium', timeStyle: 'short' });
  }
  function clearFilters() { filter = 'All'; period = 'All time'; }
  const eligible = $derived(!!catalog?.canSend && !checking && !statusError && !pending && !receipt?.stale && !!asset?.address
    && (!!asset.existing || receipt !== undefined));
  const canSend = $derived(!busy && eligible);
  // This wallet's addresses aren't verified on this device yet.
  const locked = $derived(!!asset && !asset.address && !!catalog);
  function open(next: string) {
    if (!asset || busy || (next !== 'Send' && next !== 'Receive')) return;
    if (!asset.address) {
      if (!catalog || loading) return;
      // Send and Receive open as usual; the sheet then shows the unlock strip.
      if (inspect && !phoneTransfers) { error = ''; mode = next === 'Send' ? 'send' : 'receive'; }
      else void run(setup);
      return;
    }
    if (next === 'Receive' || canSend) action(asset, next);
  }
  function pick(token: Holding) {
    if (busy) return;
    if (token.existing) select(token.existing);
    else if (key(token) !== selected) choose(token);
  }
  $effect(() => {
    if (present && asset) present({
      balance: asset.balance, unit: asset.unit, canSend, locked, refresh, loading: loading || busy,
      send: () => open('Send'), receive: () => open('Receive'),
      tokens: tokens.map(token => ({ unit: token.unit, balance: token.balance, select: () => pick(token) })),
    });
  });
  function action(row: Holding, next: 'Send' | 'Receive') {
    if (row.existing) return select(row.existing, next);
    if (tab === undefined && launch) return launch({ chain: row.chain, unit: row.unit, action: next });
    error = '';
    if (phoneTransfers) {
      if (next === 'Receive') return phoneTransfers.receive(row);
      return phoneTransfers.send(row, async (recipient, value, active, person) => {
        if (busy || !canSend || key(row) !== selected) throw 'Review this payment again.';
        to = recipient;
        payee = person;
        amount = value;
        busy = true;
        try { await quote(row, active); } finally { busy = false; }
      });
    }
    mode = next === 'Send' ? 'send' : 'receive';
  }

  export function inspector() {
    if (!inspect || !asset || !['send', 'receive', 'review'].includes(mode)) return null;
    const panel: 'Receive' | 'Send' = mode === 'receive' ? 'Receive' : 'Send';
    return { panel, unit: asset.unit, body: transferBody, close: dismiss };
  }
  function dismiss() {
    if (busy) return;
    mode = 'asset'; review = undefined; error = ''; to = ''; payee = undefined; amount = '';
  }
</script>

{#snippet latest()}
  {#if statusError && asset}
    <div class="network-pending" role="alert">
      <p>{statusError} Sending is paused on this network.</p>
      <button class="action" disabled={busy || checking} onclick={() => asset && run(() => status(asset!))}>Check status</button>
    </div>
  {:else if receipt && asset && receipt.summary.unit !== asset.unit}
    {#if pending || receipt.stale}
      <div class="network-pending" role="status">
        <p>A {receipt.summary.unit} transfer on {receipt.summary.network} needs a status check. Sending is paused on this network.</p>
        <button class="action" disabled={busy || checking} onclick={() => asset && run(() => status(asset!))}>Check status</button>
      </div>
    {/if}
  {:else if receipt && asset}
    <div class="summary">
      <small>Last send on {receipt.summary.network} · {receipt.status === 'NonceUsed' ? 'Outcome unknown' : receipt.status}</small>
      {#if receipt.stale}
        <p role="status">Could not verify current status. {receipt.observedAt ? 'Last saved verification ' + date(receipt.observedAt) + '.' : ''} Sending is paused on this network.</p>
      {:else if receipt.status === 'NonceUsed'}
        <p>The network finalized a transaction with this nonce. This payment may have succeeded. Check with the recipient before paying again.</p>
      {:else if receipt.status === 'Replaced'}
        <p>Another confirmed transaction spent the same Bitcoin. Check its outputs before paying again.</p>
        <small>Replacement transaction ID</small><code>{receipt.replacedBy}</code>
      {/if}
      <b>{settings.hidden ? '••••' : receipt.summary.amount} {receipt.summary.unit}</b>
      <code>{receipt.summary.recipient}</code>
      <small>Transaction ID</small><code>{receipt.hash}</code>
      {#if !receipt.stale && ['Unknown', 'Pending', 'pending'].includes(receipt.status)}<p>Wait for confirmation before sending again.</p>{/if}
      <button class="action" disabled={busy || checking} onclick={() => asset && run(() => status(asset!))}>Check status</button>
      {#if receipt.canRetry && !receipt.stale && receipt.status === 'Unknown' && asset.chain >= 0}
        <p>The network has not acknowledged this payment. You can submit the same signed transaction again with the original ID and fee.</p>
        <button class="action" disabled={busy || checking} onclick={() => run(async () => {
          receipt = await client.request<Receipt>(owner, { kind: 'rebroadcast', chain: asset!.chain, hash: receipt!.hash });
        })}>Resubmit original transaction</button>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet line(record: Payment)}
  <button class="tx" onclick={() => detail = record}>
    <span class="tx-icon" class:received={!record.sent}>
      {#if record.sent}<ArrowUpRight size={16}/>{:else}<ArrowDownLeft size={16}/>{/if}
    </span>
    <span class="tx-main">
      <span class="title">{t(record.sent ? 'Sent' : 'Received')}</span>
      <span class="sub">{shortAddress(record.peer || record.hash)}</span>
    </span>
    <span class="tx-side">
      <span class="amt" class:received={!record.sent}>{record.sent ? '−' : '+'}{settings.hidden ? '••••' : record.amount} {asset?.unit}</span>
      <span class="sub">{new Date(record.time * 1000).toLocaleDateString(settings.language, { month: 'short', day: 'numeric' })}</span>
    </span>
  </button>
{/snippet}

{#snippet historyFooter()}
  {#if asset && asset.address && (historyError || historyPage?.next || historyPage?.incomplete || reading || historyPage?.since)}
    <div class="history-footer">
      {#if historyPage?.since && historyPage.through}
        <small>Network activity · {date(historyPage.since)} – {date(historyPage.through)}</small>
      {/if}
      {#if historyError}
        <p role="status">{historyError} {historyPage ? 'Showing previously loaded activity.' : records.length ? 'Showing sends saved on this device.' : ''}</p>
      {:else if historyPage?.incomplete}
        <p role="status">Some payments could not be loaded.</p>
      {/if}
      {#if reading}
        <small role="status">{t('Loading…')}</small>
      {:else}
        {#if historyError || historyPage?.incomplete}
          <button class="action" onclick={() => readHistory(asset!, historyError ? retryCursor : null)}>Retry</button>
        {/if}
        {#if historyPage?.next && !historyError}
          <button class="action" onclick={() => readHistory(asset!, historyPage?.next)}>Load older activity</button>
        {/if}
      {/if}
    </div>
  {/if}
{/snippet}

{#if tab !== undefined}
  <div class="network">
    {#if !present}
      {@const fallback = networkTabs.find(n => n.id === tab)}
      <BalanceCard asset={{ unit: asset?.unit ?? (tab === solana ? 'USDT' : fallback?.unit ?? ''), balance: asset?.balance ?? null, loading }}
        staked={null} {open} togglePrivacy={privacy ?? close} canSend={canSend || (locked && !!catalog?.canSend && !busy)} {pending}
        canReceive={(!!asset?.address || locked) && !busy}>
        {#snippet worth()}{#if market && asset}<Worth {market} unit={asset.unit} balance={asset.balance} dollars={dollars[asset.unit]}/>{/if}{/snippet}
      </BalanceCard>
      {#if tokens.length > 1}
        <div class="tokens" role="group" aria-label={asset?.name + ' · ' + t('Currency')}>
          {#each tokens as token (key(token))}
            <button aria-pressed={selected === key(token)} onclick={() => pick(token)}>
              <Mark unit={logo(token)} size={19}/>{token.unit}
              <span>{token.balance === null ? '—' : formatAmount(token.balance, false)}</span>
            </button>
          {/each}
          {#if tab === solana && swap}<SolanaSwapAction {swap}/>{/if}
        </div>
      {/if}
    {/if}
    {#if mode === 'asset' || mode === 'list'}
      {#if locked}
        <UnlockAddresses unlock={unlockAddresses} disabled={loading} flush={!present && tokens.length < 2}/>
      {:else if !loading && ((!present && asset?.balance === null) || (!asset && error))}
        <div class="notice" role="status">
          <span>Balance unavailable</span>
          <button class="action" disabled={busy} onclick={refresh}>{t('Refresh')}</button>
        </div>
      {/if}
      {#if error}<p role="alert">{error}</p>{/if}
      {#if statusError || (receipt && (receipt.stale || !settled(receipt)))}{@render latest()}{/if}
    {/if}
    {#if present}
      <div class="phone-activity">
        {#if imitations.size}
          <Suspicious count={imitations.size}>
            {#each records.filter(r => imitations.has(r.hash)) as record (record.hash)}{@render line(record)}{/each}
          </Suspicious>
        {/if}
        {#each records.filter(r => !imitations.has(r.hash)) as record (record.hash)}
          {@render line(record)}
        {:else}
          {#if loadingHistory || asset?.address}
            <div class="phone-note">{loadingHistory ? t('Loading…') : emptyText}</div>
          {/if}
        {/each}
        {#if !loadingHistory}{@render historyFooter()}{/if}
      </div>
    {:else}
      <Activity unit={asset?.unit ?? ''} {entries} {filter} bind:period setFilter={next => filter = next}
        {clearFilters} clearParty={() => {}} loading={loadingHistory} unavailable={!!historyError || !asset?.address}
        {emptyText} footer={historyFooter} select={row => detail = records.find(r => r.hash === row.reference)}/>
    {/if}
  </div>
{/if}
{#if detail && asset}
  {@const imitates = imitations.get(detail.hash)}
  <Modal size="lg" title={t('Payment details')} subtitle={asset.name + ' · ' + date(detail.time)} close={() => detail = undefined} z={30}>
    <div class="portfolio-layout">
      <div class="context">
        <div><small>{t(detail.sent ? 'Sent' : 'Received')}</small>
          <b class:credit={!detail.sent}>{settings.hidden ? '••••' : detail.amount} {asset.unit}</b>
        </div>
        <small>{asset.chain === solana && detail.finalized ? 'Finalized' : 'Confirmed'}</small>
        {#if detail.fee}<div><small>Network fee</small>{settings.hidden ? '••••' : detail.fee} {asset.unit}</div>{/if}
      </div>
      <div class="asset-actions">
        {#if detail.peer}<div><small>{detail.sent ? 'To' : 'From'}</small>{#if imitates}<span class="fake" dir="ltr">{compact(detail.peer)}</span>{:else}<code>{detail.peer}</code>{/if}</div>{/if}
        {#if imitates}<p class="warning" role="note">{format('This address was made to look like {0}. Don’t send to it.', imitates.name || compact(imitates.address))}</p>{/if}
        <div><small>Transaction ID</small><code>{detail.hash}</code></div>
      </div>
    </div>
  </Modal>
{/if}
{#if mode === 'send' || mode === 'receive' || mode === 'review'}
  {#if !inspect}
    <Modal title={mode === 'review' ? t('Review payment') : (mode === 'send' ? t('Send') : t('Receive')) + ' ' + asset?.unit}
      subtitle={asset?.name} close={tab === undefined ? back : dismiss} {busy} z={30}>
      {@render transferBody()}
    </Modal>
  {/if}
{:else if tab === undefined}
  <Modal title={t('Portfolio')} size={asset ? 'xl' : 'wide'} subtitle={snapshot.walletName} {close} {busy} z={30}>
    {@render content()}
  </Modal>
{/if}

{#snippet content()}
  <div class="portfolio-layout" class:overview={!asset}>
    <div class="context">
      {#if mode !== 'list' && !(tab !== undefined && mode === 'asset')}
        <button class="back" disabled={busy} onclick={back}><ArrowLeft size={15}/>{t('Back')}</button>
      {/if}
      {#if !asset}
        <div class="total">
          <small>{!settings.hidden && value.partial ? 'Priced assets' : 'Portfolio value'} · {currency.code.toUpperCase()}</small>
          <strong>{settings.hidden ? '••••' : value.total === null ? '—' : cash.format(value.total)}</strong>
        </div>
        <div class="tools">
          <button class="action" disabled={loading} onclick={refresh}>
            <Refresh size={15} class={loading ? 'spin' : ''}/>{t('Refresh')}
          </button>
          <button class="action" aria-label="Asset visibility" aria-pressed={mode === 'edit'} onclick={() => mode = mode === 'edit' ? 'list' : 'edit'}>
            <Sliders size={15}/>Visibility
          </button>
        </div>
        {#if catalog && !catalog.addresses}
          <UnlockAddresses unlock={unlockAddresses} disabled={loading}/>
        {/if}
        {#if mode === 'edit'}
          <label class="option"><input type="checkbox" checked={hideEmpty} onchange={e => { hideEmpty = e.currentTarget.checked; save(); }}/>Hide zero balances</label>
        {:else if mode === 'list' && shown.length < rows.length}
          <button class="back" onclick={() => mode = 'all'}>Show all assets</button>
        {/if}
      {:else}
        <div class="detail">
          <small class="network-name"><Mark unit={networkTabs.find(n => n.id === asset?.chain)?.logo ?? (asset.chain === -1 ? 'SOL' : 'ORN')} size={17}/>{asset.name} · {t('Available balance')}</small>
          <strong>{settings.hidden ? '••••' : asset.balance ?? (loading ? '…' : '—')} <span>{asset.unit}</span></strong>
          {#if !settings.hidden && prices[asset.unit] && quantity(asset.balance) !== null}
            <small>{cash.format(quantity(asset.balance)! * prices[asset.unit]!)} {currency.code.toUpperCase()}</small>
          {/if}
          {#if !settings.hidden && asset.inOrders}<small>{format('{0} ORN in sell orders', briefAmount(asset.inOrders))}</small>{/if}
        </div>
      {/if}
    </div>
    {#if !asset}
      <PortfolioHoldings rows={shown} {prices} {cash} {loading} editing={mode === 'edit'} {hidden}
        choose={row => {
          if (mode !== 'edit') return choose(row);
          hidden = hidden.includes(key(row)) ? hidden.filter(k => k !== key(row)) : [...hidden, key(row)];
          save();
        }}/>
      <div class="sources">
        <p>Estimates use CoinGecko and the latest ORN/SOL trade within 24 hours. Totals count ORN in sell orders, and leave out unpriced assets, unavailable balances and staked ORN. Bitcoin includes confirmed funds only.</p>
        <p>Balances use Blockstream, PublicNode and Solana’s public RPC. Activity checks public addresses with Blockscout, Routescan, Binplorer or SQD. Payment status may share a transaction ID with the network’s public RPC or dRPC on Polygon. Missing Arbitrum payments may also require an address check with Arbitrum’s public RPC.</p>
      </div>
    {:else}
      <div class="asset-actions">
        {#if mode === 'asset'}
          {#if asset.existing}
            <button class="action" onclick={() => asset?.existing && select(asset.existing)}>View activity</button>
          {/if}
          {#if !asset.address}
            <UnlockAddresses unlock={unlockAddresses} disabled={loading}/>
          {:else}
            <div class="actions">
              <button class="action primary" disabled={!canSend} onclick={() => asset && action(asset, 'Send')}><ArrowUpRight size={16}/>{t('Send')}</button>
              <button class="action" disabled={busy} onclick={() => asset && action(asset, 'Receive')}><ArrowDownLeft size={16}/>{t('Receive')}</button>
            </div>
            {#if !catalog?.canSend}<p>Sending is unavailable in this build.</p>{/if}
          {/if}
          {@render latest()}
        {/if}
      </div>
    {/if}
  </div>
  {#if error}<p role="alert">{error}</p>{/if}
{/snippet}

{#snippet transferBody()}
  {#if asset && mode === 'receive'}
    <Receive chain={asset} address={asset.address} name={snapshot.walletName || t('Your wallet')}
      icon={snapshot.wallets?.find(w => w.address === owner)?.icon} setup={asset.address ? undefined : unlockAddresses}/>
  {:else if asset && mode === 'send' && !asset.address}
    <div class="transfer">
      <div class="available"><span>{asset.name}</span><span>{settings.hidden ? '••••' : asset.balance ?? '—'} {asset.unit}</span></div>
      <UnlockAddresses unlock={unlockAddresses} disabled={loading}/>
    </div>
  {:else if asset && mode === 'send'}
    <div class="transfer">
      <div class="available"><span>{asset.name}</span><span>{settings.hidden ? '••••' : asset.balance ?? '—'} {asset.unit}</span></div>
      <SendFields unit={asset.unit} bind:amount ready={canSend && !!to.trim() && !usernameTerm(to) && !!amount.trim()} {busy} disabled={busy}
        max={asset.balance && (asset.unit === 'USDT' || asset.unit === 'USDC') ? () => amount = asset!.balance!.replaceAll(',', '') : undefined}
        canMax={!!asset.balance && !busy} review={() => run(() => quote(asset!))}>
        {#snippet destination(focusAmount)}
          <NetworkRecipient row={asset!} {client} bind:person={payee} bind:text={to} {focusAmount}/>
        {/snippet}
      </SendFields>
    </div>
  {:else if asset && mode === 'review' && review}
    {@const q = review.summary}
    <div class="transfer payment-review">
      <div class="summary">
        <small>{t('Network')}</small><b>{q.network}</b>
        <small>{t('From')}</small><code>{asset.address}</code>
        <small>{t('To')}</small>
        <div>
          {#if payee}
            <div class="payee"><Avatar name={payee.name} file={payee.picture} load={client.picture} size={26}/>
              <bdi>@{payee.name}</bdi>{#if payee.wallet}<bdi>· {payee.wallet}</bdi>{/if}
            </div>
          {/if}
          <code>{q.recipient}</code>
        </div>
        <small>{t('Amount')}</small><b>{q.amount} {q.unit}</b>
        <small>{q.estimate ? 'Estimated network fee' : asset.chain > 0 ? 'Maximum network fee' : 'Network fee'}</small><b>{q.fee}</b>
      </div>
      {#if lookalike}<LookalikeWarning address={q.recipient} like={lookalike} bind:checked disabled={busy}/>{/if}
      {#if repeatPayment}
        <label class="ack"><input type="checkbox" bind:checked={acknowledged}/>I checked the previous payment to this recipient. I want to send again.</label>
      {/if}
      <button class="action primary" disabled={!canSend || (repeatPayment && !acknowledged) || (!!lookalike && checked !== q.recipient)} onclick={() => run(() => approve(asset!, review!.id))}>{busy ? t('Loading…') : t('Send') + ' ' + q.amount + ' ' + q.unit}</button>
      <button class="action" disabled={busy} onclick={() => {
        if (!phoneTransfers) return back();
        dismiss();
        phoneTransfers.edit();
      }}>{t('Edit')}</button>
    </div>
  {/if}
  {#if error}<p role="alert">{error}</p>{/if}
{/snippet}

<style>
  .phone-note { padding: 22px 14px; color: var(--faint); text-align: center; font-size: 13px; }
  .transfer { color: var(--dim); font-size: 12.5px; padding-bottom: 28px; font-variant-numeric: tabular-nums; }
  .available { display: flex; justify-content: space-between; gap: 8px; overflow-wrap: anywhere; }
  .payment-review { display: grid; gap: 12px; }
  .payee { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-bottom: 5px; color: var(--ink); overflow-wrap: anywhere; }
  .payment-review b, .payment-review code { color: var(--ink); overflow-wrap: anywhere; }
  .payment-review .action { min-height: 36px; }
  label.ack { display: flex; align-items: center; gap: 8px; }
  label.ack input { width: auto; appearance: auto; -webkit-appearance: auto; }
  .notice { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; margin-top: 16px; }
  .network-pending { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .network > .network-pending, .network > .summary { margin-top: 16px; }
  .tokens { display: flex; flex-wrap: wrap; gap: 8px; padding-top: 18px; }
  .tokens > button { display: flex; gap: 7px; align-items: center; padding: 10px 13px; border: 1px solid var(--stroke);
    border-radius: 12px; font-size: 13px; font-weight: 540; min-height: 42px; }
  .tokens > button:hover, .tokens > button[aria-pressed="true"] { background: var(--panel); border-color: var(--quiet); }
  .tokens > button[aria-pressed="true"] { border-color: var(--accent); }
  .tokens span { margin-left: auto; color: var(--dim); font-variant-numeric: tabular-nums; font-weight: 440; }
  @media (max-width: 660px) {
    .tokens { padding-top: 12px; }
    .tokens > button { flex: 1 1 120px; flex-wrap: wrap; padding: 9px; }
  }
  .network-name { display: flex; align-items: center; gap: 6px; }
  .detail strong span { font-size: .61em; color: var(--dim); letter-spacing: -.01em; }
  .action.primary { color: var(--background); background: var(--ink); }

  .actions, .back, .option { display: flex; align-items: center; gap: 10px; }
  .total strong, .detail strong { display: block; margin-top: 4px; font-size: 27px; font-weight: 560; letter-spacing: -.035em; overflow-wrap: anywhere; }
  .portfolio-layout, .context, .asset-actions, .sources {
    display: grid; grid-template-columns: minmax(0, 1fr); align-content: start; gap: 16px;
  }
  .tools { display: flex; flex-wrap: wrap; gap: 8px; }
  .tools .action { padding-inline: 10px; }
  @media (pointer: fine) { .tools .action { min-height: 34px; } }
  .tools .action[aria-pressed="true"] { color: var(--background); background: var(--ink); }
  .sources { padding-top: 16px; border-top: 1px solid var(--stroke); gap: 12px; }
  .asset-actions .action { min-height: 40px; border-radius: 10px; }
  .history-footer { display: grid; justify-items: center; gap: 8px; padding: 12px 0 18px; text-align: center; }
  .history-footer .action { min-height: 38px; }
  .credit { color: var(--good); }
  .context b { overflow-wrap: anywhere; }
  p, small { display: block; margin: 0; color: var(--dim); font-size: 12px; font-weight: 440; line-height: 1.5; }
  .summary { display: grid; gap: 6px; padding: 14px; border-radius: 14px; border: 1px solid var(--stroke); }
  .back { justify-self: start; color: var(--dim); padding: 5px 0; }
  .actions button { flex: 1; }
  .fake { font: 13px ui-monospace, Menlo, monospace; user-select: none; -webkit-user-select: none; }
  .warning { color: var(--ink); }
  code { user-select: text; -webkit-user-select: text; overflow-wrap: anywhere; font-size: 13px; }
  label:not(.option) { display: grid; gap: 8px; font-weight: 540; }
  .option input { accent-color: var(--accent); appearance: auto; -webkit-appearance: auto; }
  [role="alert"] { color: var(--ink); }
  .tools :global(.spin) { animation: spin 1s linear infinite; }
  @media (min-width: 680px) {
    .portfolio-layout {
      grid-template-columns: minmax(0, 2fr) minmax(0, 3fr); column-gap: 24px;
    }
    .portfolio-layout > .context { padding: 4px 0; }
    .asset-actions { border-left: 1px solid var(--stroke); padding-left: 24px; }
    .overview {
      grid-template-columns: 236px minmax(0, 1fr);
      grid-template-rows: auto 1fr;
    }
    .sources { align-self: end; }
    .total strong { font-size: 32px; }
  }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>

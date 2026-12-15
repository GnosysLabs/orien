<script lang="ts">
  import { onMount } from 'svelte';
  import { renderSVG } from 'uqr';
  import PortfolioHoldings from './PortfolioHoldings.svelte';
  import BalanceCard from './BalanceCard.svelte';
  import Activity from '../activity/Activity.svelte';
  import { indexActivity, matches, startOfPeriod, type Filter, type Period } from '../activity/activity.ts';
  import { formatAmount } from '../../services/amount.ts';
  import { payments, type HistoryPage, type Payment, type NetworkHome } from '../../services/portfolio.ts';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowDownLeft from '@lucide/svelte/icons/arrow-down-left';
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import Copy from '@lucide/svelte/icons/copy';
  import Refresh from '@lucide/svelte/icons/refresh-cw';
  import Sliders from '@lucide/svelte/icons/sliders-horizontal';
  import Modal from '../../components/Modal.svelte';
  import Mark from '../../components/Mark.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { parseTrades } from '../../services/market.ts';
  import { key, networkTabs, quantity, valuation, visible, type Balances, type Catalog, type Holding, type PortfolioClient, type Receipt, type Review } from '../../services/portfolio.ts';
  import type { TransferQuote, TransferReceipt } from '../../services/payments.ts';
  import type { Snapshot, Unit } from '../../services/wallet.ts';

  let { snapshot, client, close, select, tab, privacy, present }: {
    present?: (state: NetworkHome) => void;
    tab?: number; privacy?: () => void;
    snapshot: Snapshot; client: PortfolioClient; close: () => void;
    select: (unit: Unit, action?: 'Send' | 'Receive') => void;
  } = $props();
  const { settings, t } = display();
  const owner = $derived(snapshot.overview.address);
  const dollars = $derived(new Intl.NumberFormat(settings.language, { style: 'currency', currency: 'USD' }));
  const solana = -1;
  let catalog = $state.raw<Catalog>();
  let balances = $state<Record<number, Balances>>({});
  let prices = $state.raw<Record<string, number | null>>({});
  let hideEmpty = $state(false);
  let hidden = $state<string[]>([]);
  let mode = $state<'list' | 'edit' | 'all' | 'asset' | 'send' | 'receive' | 'review'>('list');
  let selected = $state('');
  let amount = $state('');
  let to = $state('');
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
  let copied = $state(false);
  let revision = 0;
  let lookup = 0;

  const rows = $derived.by((): Holding[] => {
    const list: Holding[] = [{ chain: -2, unit: 'ORN', name: 'Orien', balance: snapshot.overview.balance, existing: 'ORN', address: owner }];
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
  const shown = $derived(visible(rows, hideEmpty, hidden, mode !== 'list'));
  const value = $derived(valuation(rows, prices));
  const tokens = $derived(rows.filter(row => row.chain === tab));
  const asset = $derived(rows.find(row => key(row) === selected));
  const qr = $derived(mode === 'receive' && asset?.address ?
    'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(renderSVG(asset.address, { ecc: 'Q', border: 4 })) : '');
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
    return () => { revision++; lookup++; historyId++; };
  });

  export async function refresh() {
    if (loading) return;
    const id = ++revision;
    loading = true;
    error = '';
    try {
      const info = await client.request<Catalog>(owner, { kind: 'catalog' });
      if (id !== revision) return;
      if (info.addresses && !info.addresses.solana) throw 'Update the native wallet to verify receive addresses.';
      if (info.addresses) client.verifiedSolana(owner, info.addresses.solana);
      catalog = info;
      if (tab !== undefined) {
        const initial = tokens.find(row => key(row) === selected) ?? (tab === solana ? tokens.find(row => row.unit === 'USDT') : tokens[0]);
        if (!initial) throw 'This network is unavailable.';
        if (!selected) choose(initial);
        else if (mode === 'asset') void status(initial);
      } else if (mode === 'asset' && asset) void status(asset);
      balances = {};
      prices = {};
      const rates = tab !== undefined ? Promise.resolve<Record<string, number | null>>({}) : client.request<Record<string, number | null>>(owner, { kind: 'prices' });
      const history = tab !== undefined ? undefined : client.history().then(r => parseTrades(r.swaps)[0]).catch(() => undefined);
      const usd = Promise.all([rates, history]).then(([p, trade]) => {
        if (id !== revision) return;
        if (p.SOL && trade && trade.at >= Date.now() / 1000 - 86400) p.ORN = p.SOL * trade.price;
        prices = p;
      });
      const jobs = info.addresses ? info.networks.filter(n => tab === undefined || n.chain === tab).map(async ({ chain }) => {
        const result = await client.request<Balances>(owner, { kind: 'balances', chain });
        if (id === revision) balances[chain] = result;
      }) : [];
      if ((tab === undefined || tab === solana) && info.addresses?.solana) jobs.push(client.refreshSolana(), client.request<string>(owner, { kind: 'solana_usdt' })
        .then(USDT => { if (id === revision) balances[solana] = { USDT }; }));
      await Promise.allSettled([...jobs, usd]);
    } catch (e) {
      if (id === revision) error = /chain_request.*not found/i.test(String(e))
        ? 'Update the native wallet to use these networks.' : String(e);
    }
    finally { if (id === revision) loading = false; }
  }

  function back() {
    error = ''; copied = false; review = undefined;
    if (mode === 'review') mode = 'send';
    else if (mode === 'send' || mode === 'receive') mode = 'asset';
    else { mode = 'list'; lookup++; selected = ''; receipt = undefined; }
  }
  function choose(row: Holding) {
    clearFilters();
    historyId++;
    historyPage = undefined; historyError = ''; reading = false; detail = undefined;
    selected = key(row); mode = 'asset'; amount = ''; to = ''; error = ''; receipt = undefined;
    void status(row);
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
    try { await operation(); } catch (e) { error = String(e); }
    finally { busy = false; }
  }
  async function setup() {
    await client.request(owner, { kind: 'setup' });
    await refresh();
  }
  async function quote(row: Holding) {
    if (row.chain === solana) {
      const q = await client.usdt<TransferQuote>(owner, { kind: 'quote', asset: 'USDT', amount: amount.trim(), to: to.trim() });
      review = { id: q.id, summary: { network: row.name, unit: row.unit, recipient: q.recipient, amount: q.amount,
        fee: q.fee + ' SOL' + (q.account_deposit ? ' + ' + q.account_deposit + ' SOL account deposit' : ''), estimate: false } };
    } else {
      review = await client.request<Review>(owner, { kind: 'quote', chain: row.chain, unit: row.unit, to, amount });
    }
    acknowledged = false;
    mode = 'review';
  }
  async function approve(row: Holding, id: number) {
    lookup++;
    checking = false;
    try {
      receipt = row.chain === solana ? convert(await client.usdt<TransferReceipt>(owner, { kind: 'send', id }))
        : await client.request<Receipt>(owner, { kind: 'send', id });
      amount = ''; to = '';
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
  const entries = $derived(indexActivity(records.map(r => ({
    direction: r.sent ? 'sent' : 'received', counterparty: r.peer, kind: 'payment', amount: r.amount,
    fee: r.fee, time: r.time, note: null, reference: r.hash, finalized: r.finalized,
  }))).filter(row => matches(row, filter) && row.time >= startOfPeriod(period)));
  const loadingHistory = $derived((loading && !catalog) || (reading && !historyPage && !records.length));
  const emptyText = $derived(!asset?.address || historyError || historyPage?.incomplete ? t('Not available')
    : historyPage?.next ? 'No payments in this range' : t('No payments yet'));
  function date(seconds: number) {
    return new Date(seconds * 1000).toLocaleString(settings.language, { dateStyle: 'medium', timeStyle: 'short' });
  }
  function clearFilters() { filter = 'All'; period = 'All time'; }
  const canSend = $derived(!!catalog?.canSend && !busy && !checking && !statusError && !pending && !receipt?.stale && !!asset?.address
    && (!!asset.existing || receipt !== undefined));
  function open(next: string) {
    if (!asset || busy || (next !== 'Send' && next !== 'Receive')) return;
    if (!asset.address) {
      if (catalog && !loading) void run(setup);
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
      balance: asset.balance, unit: asset.unit, canSend,
      send: () => open('Send'), receive: () => open('Receive'),
      tokens: tokens.map(token => ({ unit: token.unit, select: () => pick(token) })),
    });
  });
  function action(row: Holding, next: 'Send' | 'Receive') {
    if (row.existing) return select(row.existing, next);
    error = ''; copied = false;
    mode = next === 'Send' ? 'send' : 'receive';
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
      <b>{receipt.summary.amount} {receipt.summary.unit}</b>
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
        staked={null} {open} togglePrivacy={privacy ?? close} {canSend} {pending} canReceive={!!asset?.address && !busy}/>
      {#if tokens.length > 1}
        <div class="tokens" role="group" aria-label={asset?.name + ' · ' + t('Currency')}>
          {#each tokens as token (key(token))}
            <button aria-pressed={selected === key(token)} onclick={() => pick(token)}>
              <Mark unit={logo(token)} size={19}/>{token.unit}
              <span>{token.balance === null ? '—' : formatAmount(token.balance, false)}</span>
            </button>
          {/each}
        </div>
      {/if}
    {/if}
    {#if mode === 'asset' || mode === 'list'}
      {#if asset && !asset.address}
        <button class="action setup" disabled={busy || loading} onclick={() => open('Receive')}>
          Unlock addresses
        </button>
      {:else if asset && !loading && asset.balance === null}
        <p class="notice">Balance unavailable. Refresh to try again.</p>
      {/if}
      {#if error}<p role="alert">{error}</p>{/if}
      {#if statusError || (receipt && (receipt.stale || !settled(receipt)))}{@render latest()}{/if}
    {/if}
    {#if present}
      <div class="list">
        {#each records as record (record.hash)}
          <button class="holding" onclick={() => detail = record}>
            <span>{t(record.sent ? 'Sent' : 'Received')}<small>{date(record.time)}</small></span>
            <span class:credit={!record.sent}>{record.sent ? '−' : '+'}{record.amount} {asset?.unit}</span>
          </button>
        {:else}
          <div class="empty">{loadingHistory ? t('Loading…') : emptyText}</div>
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
  <Modal size="lg" title={t('Payment details')} subtitle={asset.name + ' · ' + date(detail.time)} close={() => detail = undefined} z={30}>
    <div class="portfolio-layout">
      <div class="context">
        <div><small>{t(detail.sent ? 'Sent' : 'Received')}</small>
          <b class:credit={!detail.sent}>{detail.amount} {asset.unit}</b>
        </div>
        <small>{asset.chain === solana && detail.finalized ? 'Finalized' : 'Confirmed'}</small>
        {#if detail.fee}<div><small>Network fee</small>{detail.fee} {asset.unit}</div>{/if}
      </div>
      <div class="asset-actions">
        {#if detail.peer}<div><small>{detail.sent ? 'To' : 'From'}</small><code>{detail.peer}</code></div>{/if}
        <div><small>Transaction ID</small><code>{detail.hash}</code></div>
      </div>
    </div>
  </Modal>
{/if}
{#if tab === undefined || mode === 'send' || mode === 'receive' || mode === 'review'}
  <Modal title={mode === 'review' ? t('Review payment') : mode === 'send' ? t('Send') : mode === 'receive' ? t('Receive') : t('Portfolio')}
    size={asset ? 'xl' : 'wide'} subtitle={snapshot.walletName} close={tab === undefined ? close : () => { mode = 'asset'; review = undefined; error = ''; }} {busy} z={30}>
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
          <small>{value.partial ? 'Priced assets' : 'Portfolio value'} · USD</small>
          <strong>{value.total === null ? '—' : dollars.format(value.total)}</strong>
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
          <p>Unlock to verify Bitcoin, EVM and Solana addresses until you quit the app.</p>
          <button class="action primary" disabled={busy || loading} onclick={() => run(setup)}>Unlock addresses</button>
        {/if}
        {#if mode === 'edit'}
          <label class="option"><input type="checkbox" checked={hideEmpty} onchange={e => { hideEmpty = e.currentTarget.checked; save(); }}/>Hide zero balances</label>
        {:else if mode === 'list' && shown.length < rows.length}
          <button class="back" onclick={() => mode = 'all'}>Show all assets</button>
        {/if}
      {:else}
        <div class="detail">
          <small class="network-name"><Mark unit={networkTabs.find(n => n.id === asset?.chain)?.logo ?? (asset.chain === -1 ? 'SOL' : 'ORN')} size={17}/>{asset.name} · {t('Available balance')}</small>
          <strong>{asset.balance ?? (loading ? '…' : '—')} <span>{asset.unit}</span></strong>
          {#if prices[asset.unit] && quantity(asset.balance) !== null}
            <small>{dollars.format(quantity(asset.balance)! * prices[asset.unit]!)} USD</small>
          {/if}
        </div>
        {#if mode === 'receive' && asset.address}
          <p>Send only {asset.unit} on {asset.name} to this address.</p>
          <code>{asset.address}</code>
        {/if}
      {/if}
    </div>
    {#if !asset}
      <PortfolioHoldings rows={shown} {prices} {dollars} {loading} editing={mode === 'edit'} {hidden}
        choose={row => {
          if (mode !== 'edit') return choose(row);
          hidden = hidden.includes(key(row)) ? hidden.filter(k => k !== key(row)) : [...hidden, key(row)];
          save();
        }}/>
      <div class="sources">
        <p>Estimates use CoinGecko and the latest ORN/SOL trade within 24 hours. Totals exclude unpriced assets, unavailable balances and staked ORN. Bitcoin includes confirmed funds only.</p>
        <p>Balances use Blockstream, PublicNode and Orien’s Solana relay. Activity checks public addresses with Blockscout, Routescan, Binplorer or SQD. Payment status may share a transaction ID with the network’s public RPC or dRPC on Polygon. Missing Arbitrum payments may also require an address check with Arbitrum’s public RPC.</p>
      </div>
    {:else}
      <div class="asset-actions">
        {#if mode === 'asset'}
          {#if asset.existing}
            <button class="action" onclick={() => asset?.existing && select(asset.existing)}>View activity</button>
          {/if}
          {#if !asset.address}
            <p>Unlock to verify this wallet’s addresses for this session.</p>
            <button class="action primary" disabled={busy || loading} onclick={() => run(setup)}>Unlock addresses</button>
          {:else}
            <div class="actions">
              <button class="action primary" disabled={!canSend} onclick={() => asset && action(asset, 'Send')}><ArrowUpRight size={16}/>{t('Send')}</button>
              <button class="action" disabled={busy} onclick={() => asset && action(asset, 'Receive')}><ArrowDownLeft size={16}/>{t('Receive')}</button>
            </div>
            {#if !catalog?.canSend}<p>Sending is unavailable in this build.</p>{/if}
          {/if}
          {@render latest()}
        {:else if mode === 'receive' && asset.address}
          <img src={qr} alt={asset.name + ' ' + t('Your address')} width="210" height="210"/>
          <button class="action primary" onclick={() => run(async () => { await navigator.clipboard.writeText(asset!.address!); copied = true; })}>
            <Copy size={16}/>{copied ? t('Copied') : t('Copy address')}
          </button>
        {:else if mode === 'send'}
          <label>{asset.name} recipient<input bind:value={to} autocomplete="off" autocapitalize="off" spellcheck="false" disabled={busy}/></label>
          <label>{t('Amount')} · {asset.unit}<input bind:value={amount} inputmode="decimal" autocomplete="off" disabled={busy}/></label>
          <button class="action primary" disabled={busy || !to.trim() || !amount.trim()} onclick={() => run(() => quote(asset!))}>{busy ? t('Loading…') : t('Review payment')}</button>
        {:else if mode === 'review' && review}
          {@const q = review.summary}
          <div class="summary">
            <small>{t('Network')}</small><b>{q.network}</b>
            <small>{t('From')}</small><code>{asset.address}</code>
            <small>{t('To')}</small><code>{q.recipient}</code>
            <small>{t('Amount')}</small><b>{q.amount} {q.unit}</b>
            <small>{q.estimate ? 'Estimated network fee' : asset.chain > 0 ? 'Maximum network fee' : 'Network fee'}</small><b>{q.fee}</b>
          </div>
          {#if repeatPayment}
            <label class="ack"><input type="checkbox" bind:checked={acknowledged}/>I checked the previous payment to this recipient. I want to send again.</label>
          {/if}
          <button class="action primary" disabled={!canSend || (repeatPayment && !acknowledged)} onclick={() => run(() => approve(asset!, review!.id))}>{busy ? t('Loading…') : t('Send') + ' ' + q.amount + ' ' + q.unit}</button>
        {/if}
      </div>
    {/if}
  </div>
  {#if error}<p role="alert">{error}</p>{/if}
{/snippet}

<style>
  label.ack { display: flex; align-items: center; gap: 8px; }
  label.ack input { width: auto; }
  .notice, .setup { margin-top: 16px; }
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

  .holding, .actions, .back, .option { display: flex; align-items: center; gap: 10px; }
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
  .list { display: grid; grid-template-columns: minmax(0, 1fr); }
  .history-footer { display: grid; justify-items: center; gap: 8px; padding: 12px 0 18px; text-align: center; }
  .history-footer .action { min-height: 38px; }
  .credit { color: var(--good); }
  .holding span:last-child { margin-left: auto; text-align: right; overflow-wrap: anywhere; }
  .context b { overflow-wrap: anywhere; }
  .holding { min-height: 56px; text-align: left; padding: 7px 4px; font-weight: 570; border-bottom: 1px solid var(--stroke); }
  .holding:hover, .holding:focus-visible { background: color-mix(in srgb, var(--ink) 4%, transparent); }
  p, small { display: block; margin: 0; color: var(--dim); font-size: 12px; font-weight: 440; line-height: 1.5; }
  .summary { display: grid; gap: 6px; padding: 14px; border-radius: 14px; border: 1px solid var(--stroke); }
  .back { justify-self: start; color: var(--dim); padding: 5px 0; }
  .actions button { flex: 1; }
  code { user-select: text; overflow-wrap: anywhere; font-size: 13px; }
  img { justify-self: center; background: white; border-radius: 12px; max-width: 100%; height: auto; }
  label:not(.option) { display: grid; gap: 8px; font-weight: 540; }
  input:not([type="checkbox"]) { width: 100%; min-width: 0; font-size: 16px; border: 1px solid var(--stroke); background: transparent; color: var(--ink); padding: 12px; border-radius: 12px; }
  .option input { accent-color: var(--accent); }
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

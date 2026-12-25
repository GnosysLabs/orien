<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import Nexus, { type MarketView } from '../features/nexus/Nexus.svelte';
  import { NexusSession } from '../features/nexus/session.svelte.ts';
  import type { CommunityClient, CommunityRequest, Results } from '../services/community.ts';
  import type { Destination } from '../features/home/panels.ts';
  import type { Snapshot, WalletControls } from '../services/wallet.ts';
  import { machines, checkFleet, lostRigs, type Fleet } from '../services/miner.ts';
  import { hashrate } from '../services/explorer.ts';
  import { isMoney, parseTrades, parseRates, parseSales, type Money } from '../services/market.ts';

  import './phone-nexus.css';

  let { language, viewer, hidden, rigsEnabled, current, snapshot, invoke, navigate, close }: {
    language:string; viewer?:number; hidden:boolean; rigsEnabled:boolean; current:() => boolean; snapshot:() => Snapshot;
    invoke:<T>(name:string,args?:Record<string,unknown>) => Promise<T>;
    navigate:(page:Destination) => void; close:() => void;
  } = $props();
  setDisplay(new Display(untrack(() => ({language,hidden}))));
  let live = true;
  let wallet = $state.raw(untrack(() => snapshot()));
  let alert = $state('');
  function guard() {
    if (!live || !current()) throw 'account-changed';
  }
  async function read<T>(name:string,args?:Record<string,unknown>):Promise<T> {
    guard();
    const result = await invoke<T>(name,args);
    guard();
    return result;
  }
  const client: CommunityClient = {
    picture: name => read('market_image',{name}),
    async request<R extends CommunityRequest>(user:number|null, request:R):Promise<Results[R['kind']]> {
      guard();
      switch (request.kind) {
        case 'nexus_board': case 'nexus_save':
          if (!viewer || viewer !== user) throw 'account-changed';
          return read('nexus_request',{request:{...request,viewer}});
        case 'nexus': case 'nexus_read': case 'nexus_youtube': return read('nexus_request',{request});
        case 'nexus_articles': return read('articles_list');
        case 'open': return read('open_post_link',{url:request.url});
        case 'rays': return read('market_call',{method:'GET',path:'/me/rays',body:null});
        case 'nexus_alert':
          alert = [alert, request.symbol + (request.above ? ' above $' : ' below $') + request.usd].filter(Boolean).join(' · ');
          return undefined as Results[R['kind']];
        default: throw 'unavailable';
      }
    }
  };
  const session = untrack(() => new NexusSession(client,viewer,wallet.overview.address));
  onDestroy(session.watch(() => hidden || document.hidden || !current()));
  onDestroy(() => { live = false; });
  const controls: Pick<WalletControls,'explore'> & {messages:Pick<NonNullable<WalletControls['messages']>,'world'>} = {
    messages:{world:(_, district) => read('market_call',{method:'GET',path:'/pets/world' + (district === undefined ? '' : '?district='+district),body:null})},
    explore: () => read('explorer',{path:'/overview'}),
  };
  /** The currency chosen on the Exchange or beside the balance, as the rest of the app keeps it. */
  function chosenMoney(): Money {
    try { const kept = localStorage.getItem('ex-cur'); return isMoney(kept) ? kept : 'usd'; } catch { return 'usd'; }
  }
  const market: MarketView = $state({
    book:undefined, sales:[], offers:[], offersKnown:false, rates:{}, trades:[], problem:'', loading:false, money:chosenMoney(),
    async refresh() {
      market.money = chosenMoney();
      // Xendris prices are in dollars: any other currency needs the market's rates.
      const dollars = market.money === 'usd' || market.money === 'sol';
      if (market.loading || (session.source !== 'orien' && dollars && !session.board.tiles.includes('converter'))) return;
      market.loading = true;
      try {
        const [book,history] = await Promise.all([
          read<{offers:unknown;solana:unknown}>('board_offers'),
          read<{swaps:unknown}>('nexus_request',{request:{kind:'trades'}})
        ]);
        market.sales = parseSales(book.offers);
        // board_offers includes both sides. Like desktop, omit our own buy orders.
        let bestBid = 0;
        if (Array.isArray(book.offers)) for (const o of book.offers) {
          if (o?.coin !== 'sol' || o.side !== 'buy' || !o.book || typeof o.order_pubkey !== 'string'
            || o.buyer_orien === wallet.overview.address || !(o.orn > 0 && o.lamports > 0)) continue;
          const price = o.lamports / o.orn;
          if (Number.isFinite(price)) bestBid = Math.max(price,bestBid);
        }
        market.bestBid = bestBid || undefined;
        market.rates = parseRates(book.solana);
        market.trades = parseTrades(history.swaps);
        market.problem = '';
      } catch { market.problem = 'unavailable'; }
      finally { market.loading = false; }
    }
  });

  let fleet = $state.raw<Fleet | null>();
  let failing = $state<number>();
  let checking = false;
  let now = $state(Date.now());
  const rows = $derived(fleet ? machines(fleet,undefined,now,lostRigs(failing,now)) : []);
  const active = $derived(rows.filter(r => r.mining));
  async function refreshRigs() {
    if (!rigsEnabled || !viewer || hidden || !session.board.tiles.includes('mining') || checking || document.hidden) return;
    checking = true;
    try {
      const data = await read<Fleet | null>('rigs_list');
      fleet = data && checkFleet({...data,viewer,code:undefined});
      failing = undefined;
    } catch { failing ??= Date.now(); }
    finally { checking = false; }
  }
  $effect(() => {
    if (session.board.tiles.includes('mining')) untrack(() => void refreshRigs());
  });
  onMount(() => {
    const timer = setInterval(() => {
      if (!current()) { close(); return; }
      if (document.hidden || hidden) return;
      now = Date.now();
      wallet = snapshot();
      void refreshRigs();
    },10000);
    document.addEventListener('visibilitychange',refreshRigs);
    return () => { clearInterval(timer); document.removeEventListener('visibilitychange',refreshRigs); };
  });
  function open(page:Destination) {
    guard();
    close();
    navigate(page);
  }
</script>

<div class="v1-shop phone-nexus">
  <Nexus {session} {rigsEnabled} snapshot={wallet} {controls} exchange={market} {open} exit={close} manageRigs={() => open('Mining')}>
    {#snippet menu()}{/snippet}
    {#snippet rigs(full)}
      {#if !viewer || fleet === null}<p>Sign in to ORIEN Network to see your rigs.</p>
      {:else if fleet}
        <div class="lead"><strong>{hashrate(active.reduce((v,r) => v + r.tries_per_second,0))}</strong><small>{active.length} of {rows.length} rigs mining</small></div>
        {#each rows.slice(0, full ? rows.length : 3) as rig (rig.id)}
          <div class="line">
            <div><b>{rig.name}</b><small class="system">{rig.mining ? rig.threads+' threads' : rig.online ? 'Idle' : rig.last_seen ? 'Last seen '+new Date(rig.last_seen*1000).toLocaleString() : 'Offline'}</small></div>
            <b class:gain={rig.mining}>{rig.mining ? hashrate(rig.tries_per_second) : '—'}</b>
          </div>
        {:else}<p>No rigs connected.</p>{/each}
      {:else if !failing}<p>Checking rigs…</p>{/if}
      {#if failing}<p>Couldn’t refresh rigs. Readings may be out of date.</p>{/if}
      {#if full}<button class="action" onclick={() => open('Mining')}>Manage rigs</button>{/if}
    {/snippet}
  </Nexus>
  {#if alert}<button class="signal" aria-live="polite" onclick={() => alert = ''}>{alert} ×</button>{/if}
</div>

<style>
  .system { display:block; margin-top:3px; }
  .signal { position:absolute; bottom:calc(var(--safe-bottom) + 16px); inset-inline:14px; color:var(--ground); background:var(--ink); padding:14px; border-radius:14px; }
</style>

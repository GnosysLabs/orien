<script module lang="ts">
  export type MarketView = Pick<import('../exchange/session.svelte.ts').ExchangeSession,
    'book' | 'sales' | 'offers' | 'offersKnown' | 'rates' | 'trades' | 'problem' | 'loading' | 'money'> & { bestBid?: number; refresh: () => unknown };
  declare const __NEXUS_RELEASES__: {title:string;date:string}[];
</script>

<script lang="ts">
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import Play from '@lucide/svelte/icons/square-play';
  import YouTube from './YouTube.svelte';
  import Chart from '@lucide/svelte/icons/chart-line';
  import Star from '@lucide/svelte/icons/star';
  import TrendingUp from '@lucide/svelte/icons/trending-up';
  import Bell from '@lucide/svelte/icons/bell';
  import Network from '@lucide/svelte/icons/network';
  import Pickaxe from '@lucide/svelte/icons/pickaxe';
  import Layers from '@lucide/svelte/icons/layers';
  import Sun from '@lucide/svelte/icons/sun';
  import Weather from '@lucide/svelte/icons/cloud-sun';
  import Newspaper from '@lucide/svelte/icons/newspaper';
  import Radio from '@lucide/svelte/icons/radio';
  import Globe from '@lucide/svelte/icons/globe';
  import Search from '@lucide/svelte/icons/search';
  import Check from '@lucide/svelte/icons/check';
  import Dashboard from '@lucide/svelte/icons/layout-dashboard';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import Undo from '@lucide/svelte/icons/undo-2';
  import Grip from '@lucide/svelte/icons/grip-vertical';
  import Pin from '@lucide/svelte/icons/pin';
  import { portal } from '../../platform.ts';
  import { display } from '../../preferences.svelte.ts';
  import { loadPage, type Overview } from '../../services/explorer.ts';
  import type { Snapshot, WalletControls } from '../../services/wallet.ts';
  import type { Rays } from '../../services/community.ts';
  import type { Destination } from '../home/panels.ts';
  import type { MiningSession } from '../miner/session.svelte.ts';
  import { move, tiles, trackers, type Tile, type Story } from './board.ts';
  import type { NexusSession } from './session.svelte.ts';
  import Dropdown from '../../components/Dropdown.svelte';
  import OrnMarket from './OrnMarket.svelte';
  import Markets from './Markets.svelte';
  import Cities from './Cities.svelte';
  import Orien from './Orien.svelte';
  import EarthIcon from '@lucide/svelte/icons/earth';
  import MoonIcon from '@lucide/svelte/icons/moon';
  import SunriseIcon from '@lucide/svelte/icons/sunrise';
  import DaylightIcon from '@lucide/svelte/icons/map';
  import HeatmapIcon from '@lucide/svelte/icons/grid-2x2';
  import ConverterIcon from '@lucide/svelte/icons/arrow-left-right';
  import PetIcon from '@lucide/svelte/icons/paw-print';
  import ValidatorsIcon from '@lucide/svelte/icons/shield-check';
  import ActivityIcon from '@lucide/svelte/icons/activity';
  import GoalsIcon from '@lucide/svelte/icons/flag';
  import RssIcon from '@lucide/svelte/icons/rss';
  import HackerIcon from '@lucide/svelte/icons/code';
  import CountdownsIcon from '@lucide/svelte/icons/timer';
  import SystemIcon from '@lucide/svelte/icons/cpu';
  import InternetIcon from '@lucide/svelte/icons/wifi';
  import BookmarksIcon from '@lucide/svelte/icons/bookmark';
  import Sky from './Sky.svelte';
  import Quotes from './Quotes.svelte';
  import MyOrien from './MyOrien.svelte';
  import Chain from './Chain.svelte';
  import Personal from './Personal.svelte';
  import Monitor from './Monitor.svelte';
  import './nexus.css';

  let { session, menu, banner, snapshot, controls, exchange, miner, open, manageRigs, exit, rigs, rigsEnabled = true }: {
    session:NexusSession; menu:Snippet; banner?:Snippet<[boolean?, boolean?]>;
    snapshot:Snapshot; controls?:Pick<WalletControls,'explore' | 'exchanges'> & {messages?:Pick<NonNullable<WalletControls['messages']>,'world'>}; exchange?:MarketView;
    exit?:() => void; rigs?:Snippet<[boolean]>; rigsEnabled?:boolean; miner?:MiningSession;
    open:(d:Destination) => void; manageRigs:() => void;
  } = $props();
  const { settings, t } = display();
  let screen = $state<Tile | 'add' | 'board'>('board');
  let editing = $state(false);
  let dragged = $state(-1);
  let query = $state('');
  let family = $state('All');
  let now = $state(Date.now());
  let overview = $state.raw<Overview>();
  let rays = $state.raw<Rays>();
  let articles = $state.raw<Story[]>([]);
  let readError = $state(false);
  let scroller = $state<HTMLElement>();
  const board = $derived(session.board);
  const feeds = $derived(session.feeds);
  const phoneDescriptions: Partial<Record<Tile, string>> = {
    mining: 'Remote rigs, status and hashrate',
    alerts: 'Up to three alerts while Nexus is open',
  };
  const sources = [
    { value: 'xendris', label: 'Xendris · ORN/USDT' },
    { value: 'orien', label: 'ORIEN Exchange · ORN/SOL' },
  ] as const;
  const icons = {
    earth: EarthIcon,
    moon: MoonIcon,
    sunrise: SunriseIcon,
    daylight: DaylightIcon,
    heatmap: HeatmapIcon,
    converter: ConverterIcon,
    pet: PetIcon,
    validators: ValidatorsIcon,
    activity: ActivityIcon,
    goals: GoalsIcon,
    rss: RssIcon,
    hacker: HackerIcon,
    countdowns: CountdownsIcon,
    system: SystemIcon,
    internet: InternetIcon,
    bookmarks: BookmarksIcon,
    orn: Chart, watch: Star, top: TrendingUp, alerts: Bell, network: Network, mining: Pickaxe,
    staking: Layers, rays: Sun, weather: Weather, crypto: Newspaper, news: Radio, clocks: Globe, youtube: Play,
  };
  const categories = ['All', ...new Set(tiles.map(t => trackers[t][1]))];
  // Keep unavailable trackers on the synced board when editing from another platform.
  // A browser can't read this computer, the wallet, or feeds whose sites refuse other pages.
  const appOnly: Tile[] = ['mining', 'staking', 'goals', 'system', 'rss', 'hacker', 'youtube'];
  const available = (tile:Tile) => !(portal && appOnly.includes(tile)) && (rigsEnabled || tile !== 'mining') && (!exit || tile !== 'system');
  const visible = $derived(board.tiles.filter(available));
  const filtered = $derived(tiles.filter(t => available(t) && (family === 'All' || trackers[t][1] === family) &&
    trackers[t].join(' ').toLowerCase().includes(query.trim().toLowerCase())));
  const chronological = (a:Story,b:Story) => Date.parse(b.date) - Date.parse(a.date);
  const crypto = $derived([...(feeds.bitcoin?.data ?? []), ...(feeds.ethereum?.data ?? [])].sort(chronological));
  const news = $derived([...articles,...__NEXUS_RELEASES__.map(e => ({...e,url:'https://orien.network/changelog/'}))].sort(chronological));
  // Start with two large trackers. Subsequent rows share their space
  // between up to three trackers, including a partially filled last row.
  function span(index:number, count:number) {
    if (index < 2) return count === 1 ? 12 : 6;
    const rowStart = index - (index - 2) % 3;
    return 12 / Math.min(3, count - rowStart);
  }

  let boardScroll = 0;
  let playing = $state('');
  // Trackers added since the catalogue opened, newest last, so Undo can step back.
  let added = $state<Tile[]>([]);
  const recent = $derived(added.filter(t => board.tiles.includes(t)));
  function go(next:typeof screen) {
    if (screen === 'board') boardScroll = scroller?.scrollTop ?? 0;
    const fresh = next === 'board' ? recent.at(-1) : undefined;
    added = [];
    editing = false;
    playing = '';
    screen = next;
    query = '';
    family = 'All';
    void tick().then(() => {
      scroller?.scrollTo(0, next === 'board' ? boardScroll : 0);
      if (fresh) scroller?.querySelector(`.tile[data-tracker="${fresh}"]`)?.scrollIntoView({block:'nearest'});
    });
  }
  export function home() { go('board'); }
  export function back() {
    if (editing) editing = false;
    else if (screen !== 'board') home();
    else exit?.();
  }
  // Stay in the catalogue so several trackers can be added in a row.
  async function add(tile:Tile) {
    if (board.tiles.includes(tile)) return;
    session.update({tiles:[...board.tiles,tile]});
    added = [...added.filter(t => t !== tile),tile];
    await keep(tile);
  }
  async function undo() {
    const tile = recent.at(-1);
    if (!tile) return;
    added = added.filter(t => t !== tile);
    session.update({tiles:board.tiles.filter(t => t !== tile)});
    // Focus stays on Undo while earlier additions remain to step back through.
    if (!recent.length) await keep(tile);
  }
  // The row's button is replaced, so hand focus to its successor.
  async function keep(tile:Tile) {
    await tick();
    scroller?.querySelector<HTMLElement>(`.catalog .line[data-tracker="${tile}"] button`)?.focus({preventScroll:true});
  }
  function reorder(from:number,to:number) {
    const ordered = move(visible,from,to);
    let next = 0;
    session.update({tiles:board.tiles.map(t => available(t) ? ordered[next++] ?? t : t)});
    dragged = -1;
  }
  function visit(url:string) {
    void session.client?.request(null, {kind:'open',url}).catch(() => {});
  }
  function publisher(url:string) {
    if (url.includes('/changelog/')) return 'Release notes';
    if (url.startsWith('https://orien.network/')) return 'ORIEN';
    if (url.startsWith('https://bitcoinops.org/')) return 'Bitcoin Optech';
    return 'Ethereum Foundation';
  }
  let reading = false;
  let queued = false;
  let lastArticles = 0;
  async function refresh() {
    if (settings.hidden || document.hidden) return;
    now = Date.now();
    void session.refresh(false,['watch','top','alerts','heatmap','converter'].includes(screen));
    void exchange?.refresh();
    if (reading) { queued = true; return; }
    reading = true;
    const tasks: Promise<unknown>[] = [];
    if (controls?.explore && board.tiles.some(t => ['network','staking','validators','activity'].includes(t)))
      tasks.push(loadPage(controls.explore,{kind:'overview'}).then(data => overview = data));
    if (session.viewer && session.client && board.tiles.includes('rays'))
      tasks.push(session.client.request(session.viewer,{kind:'rays'}).then(data => rays = data));
    if (session.client && board.tiles.includes('news') && now - lastArticles > 300000)
      tasks.push(session.client.request(null,{kind:'nexus_articles'}).then(data => {
        articles = data.articles.map(a => ({title:a.title,date:new Date(a.published*1000).toISOString(),
          url:'https://orien.network/articles/' + encodeURIComponent(a.slug) + '/'}));
        lastArticles = now;
      }));
    readError = (await Promise.allSettled(tasks)).some(v => v.status === 'rejected');
    reading = false;
    if (queued && scroller?.isConnected) {
      queued = false;
      void refresh();
    }
  }
  const selected = $derived(board.tiles.join() + board.cities.join() + session.source);
  $effect(() => {
    if (!settings.hidden && selected && screen !== 'add') untrack(() => void refresh());
  });
  onMount(() => {
    session.setActive(true);
    if (!settings.hidden) void session.sync();
    const timer = setInterval(refresh,15000);
    document.addEventListener('visibilitychange',refresh);
    return () => {
      session.setActive(false);
      clearInterval(timer);
      document.removeEventListener('visibilitychange',refresh);
    };
  });
</script>

{#snippet sourcePicker()}
  {#if !portal}<div class="source">
    <Dropdown label="ORN market source" variant="compact" value={session.source} options={sources}
      text={session.source === 'xendris' ? 'Xendris' : 'ORIEN Exchange'}
      onchange={orn_source => session.update({orn_source})}/>
  </div>{/if}
{/snippet}

{#snippet content(tile:Tile, full:boolean)}
  {#if tile === 'orn'}
    {#if full && !portal}<div class="tools"><b>Price source</b>{@render sourcePicker()}</div>{/if}
    <OrnMarket mobile={!!exit} {session} {now} {full} {exchange} exchanges={controls?.exchanges} {open}/>
  {:else if tile === 'watch' || tile === 'top' || tile === 'alerts'}
    <Markets mobile={!!exit} {session} kind={tile} {now} {full} {go} rates={exchange?.rates ?? {}} currency={exchange?.money ?? 'usd'}/>
  {:else if tile === 'clocks'}
    <Cities {session} {full} {now} weather={false}/>
  {:else if tile === 'weather'}
    <Cities {session} {full} {now} weather/>
    {#if full}<button class="action" onclick={() => visit('https://www.geonames.org/')}>Locations by GeoNames</button>{/if}
  {:else if tile === 'moon' || tile === 'earth' || tile === 'daylight' || tile === 'sunrise'}
    <Sky {session} {full} {now} kind={tile} {visit}/>
  {:else if tile === 'heatmap' || tile === 'converter'}
    <Quotes {session} {full} {now} kind={tile} rates={exchange?.rates ?? {}}/>
  {:else if tile === 'pet'}
    <MyOrien {session} {full} read={controls?.messages?.world} {open}/>
  {:else if tile === 'activity' || tile === 'validators'}
    <Chain {overview} kind={tile} {full} {now} {open}/>
  {:else if tile === 'internet' || tile === 'system'}
    <Monitor {session} {full} kind={tile}/>
  {:else if tile === 'countdowns' || tile === 'goals' || tile === 'bookmarks' || tile === 'rss' || tile === 'hacker'}
    <Personal {session} {full} {now} kind={tile} {snapshot} {visit}/>
  {:else if tile === 'mining' && rigs}
    {@render rigs(full)}
  {:else if tile === 'youtube'}
    <YouTube {session} {full} {playing} {visit} play={id => {
      if (!full) go('youtube');
      playing = id;
      scroller?.scrollTo(0,0);
    }}/>
  {:else if tile === 'news' || tile === 'crypto'}
    {@const list = tile === 'news' ? news : crypto}
    {#each list.slice(0,full ? 30 : 3) as item}
      {#snippet story()}
        <b title={item.title}>{item.title}</b>
        <small>{publisher(item.url)}<span aria-hidden="true">·</span><time datetime={item.date}>{new Date(item.date).toLocaleDateString(undefined,{month:'short',day:'numeric',timeZone:'UTC'})}</time></small>
      {/snippet}
      {#if full}<button class="line story" onclick={() => visit(item.url)}>{@render story()}</button>
      {:else}<div class="line story">{@render story()}</div>{/if}
    {:else}<p>{feeds.ethereum?.loading || feeds.bitcoin?.loading ? 'Checking for headlines…' : 'Headlines unavailable'}</p>{/each}
    {#if tile === 'crypto' && (feeds.bitcoin?.stale || feeds.ethereum?.stale)}
      {#each [feeds.bitcoin, feeds.ethereum] as feed, i}
        {#if feed?.stale && !feed.loading}<small>{i ? 'Ethereum Foundation' : 'Bitcoin Optech'} · {feed.at ? new Date(feed.at*1000).toLocaleString() : 'Unavailable'} </small>{/if}
      {/each}
    {/if}
  {:else}
    <Orien kind={tile} {now} {full} {overview} {snapshot} {miner} {rays} {open} {manageRigs} signedIn={!!session.viewer}/>
  {/if}
{/snippet}

<div class="nexus">
  <header data-tauri-drag-region>
    {@render menu()}
    {#if exit}
      <button class="icon v1-back" aria-label={editing ? 'Finish editing' : screen === 'board' ? 'Back to wallet' : 'Back to board'} onclick={back}><ChevronLeft size={16} strokeWidth={2}/></button>
      <h1>{screen === 'board' ? t('Nexus') : screen === 'add' ? 'Add tracker' : trackers[screen][0]}</h1>
    {:else}
    {#if screen !== 'board'}<button class="icon" aria-label="Back to board" onclick={home}><ArrowLeft size={16}/></button>{/if}
    <h1><Dashboard size={16}/> {t('Nexus')}</h1>
    <ChevronRight size={13}/><b>{screen === 'board' ? 'My board' : screen === 'add' ? 'Add tracker' : trackers[screen][0]}</b>
    {/if}
    <div class="drag" data-tauri-drag-region></div>
    {#if exit && !settings.hidden && screen === 'board'}
      {#if editing}
        <button class="board-done" onclick={() => editing = false}>Done</button>
      {:else}
        <button class="board-tool" aria-label="Edit board" onclick={() => editing = true}><Pencil size={17}/></button>
        <button class="board-tool" aria-label="Add tracker" onclick={() => go('add')}><Plus size={22}/></button>
      {/if}
    {:else if !exit && !settings.hidden && (screen === 'board' || screen === 'add')}
      <small class="count">{visible.length} {visible.length === 1 ? 'tracker' : 'trackers'}</small>
      <button class="action" onclick={() => { const edit = !editing; home(); editing = edit; }}>{#if editing}<Check size={15}/>Done{:else}<Pencil size={14}/>Edit board{/if}</button>
      {#if screen === 'board' && !editing}<button class="action primary" onclick={() => go('add')}><Plus size={16}/>Add tracker</button>{/if}
    {/if}
    {@render banner?.(false)}
  </header>
  <main bind:this={scroller}>
    {#if settings.hidden}
      <p class="notice">{t('Nexus is hidden while privacy mode is on.')}</p>
    {:else}
      {#if session.state === 'conflict'}
        <div class="notice">This board changed on another device. Your edits are saved here only.
          <button class="action" onclick={() => session.sync(true)}>Load account board</button></div>
      {/if}
      {#if session.storageError}<div class="notice">This device couldn’t save your board.</div>{/if}
      {#if screen === 'board'}
        <div class="grid">
          {#each visible as tile, i (tile)}
            {@const Icon = icons[tile]}
            <section class="tile" data-tracker={tile} class:editing class:dragging={dragged === i}
              style:--span={span(i,visible.length)}
              draggable={!exit && editing && i > 0} aria-label={trackers[tile][0]}
              ondragstart={e => { dragged = i; e.dataTransfer?.setData('text/plain',tile); }}
              ondragend={() => dragged = -1}
              ondragover={e => { if (dragged > 0 && i > 0) e.preventDefault(); }}
              ondrop={e => { if (dragged > 0 && i > 0) { e.preventDefault(); reorder(dragged,i); } }}>
              <div class="title">
                {#if editing}
                  {#if i}{#if !exit}<Grip size={15}/>{/if}{:else}<Pin size={13}/>{/if}
                  <b>{trackers[tile][0]}</b>
                  {#if i}
                    <div class="moves">
                      <button class="icon" aria-label={'Move ' + trackers[tile][0] + ' earlier'} disabled={i===1} onclick={() => reorder(i,i-1)}>{#if exit}<ArrowUp size={18}/>{:else}<ArrowLeft size={14}/>{/if}</button>
                      <button class="icon" aria-label={'Move ' + trackers[tile][0] + ' later'} disabled={i===visible.length-1} onclick={() => reorder(i,i+1)}>{#if exit}<ArrowDown size={18}/>{:else}<ArrowRight size={14}/>{/if}</button>
                      <button class="icon" aria-label={'Remove ' + trackers[tile][0]} onclick={() => session.update({tiles:board.tiles.filter(t => t !== tile)})}><X size={15}/></button>
                    </div>
                  {/if}
                {:else}
                  <button class="cover" onclick={() => go(tile)}>
                    <Icon size={16}/>{trackers[tile][0]}<ChevronRight size={15}/>
                  </button>
                  {#if tile === 'orn'}{@render sourcePicker()}{/if}
                {/if}
              </div>
              <div class="tile-body" inert={editing}>{@render content(tile,false)}</div>
            </section>
          {/each}
        </div>
      {:else if screen === 'add'}
        <div class="catalog">
          <div class="tools">
            <div class="categories" role="group" aria-label="Tracker categories">
              {#each categories as name}
                <button aria-pressed={family===name} class:chosen={family===name} onclick={event => {
                  family = name;
                  if (exit) event.currentTarget.scrollIntoView({block:'nearest', inline:'center'});
                }}>{name}</button>
              {/each}
            </div>
            <label class="search"><Search size={15}/><input type="search" aria-label="Search trackers" placeholder="Search trackers" bind:value={query}/></label>
          </div>
          {#each filtered as tile}
            {@const Icon = icons[tile]}
            <div class="line" data-tracker={tile}>
              <Icon size={18}/>
              <div><b>{trackers[tile][0]}</b><small>{(exit && phoneDescriptions[tile]) || trackers[tile][3]}</small></div>
              <small>{trackers[tile][2]}</small>
              {#if board.tiles.includes(tile)}
                <button class="on" onclick={() => go(tile)}><Check size={14}/>On board</button>
              {:else}
                <button class="action" aria-label={'Add ' + trackers[tile][0]} onclick={() => add(tile)}><Plus size={14}/> Add</button>
              {/if}
            </div>
          {:else}<p>No trackers match your search.</p>{/each}
          {#if recent.length}
            {@const last = trackers[recent.at(-1)!][0]}
            <div class="added">
              <Check size={16}/>
              <p role="status"><b>{last}</b> added <span class="where">to your board</span>{#if recent.length > 1}<small>{recent.length} added so far</small>{/if}</p>
              <button class="action" aria-label={'Undo adding ' + last} onclick={undo}><Undo size={14}/>Undo</button>
              <button class="action primary" onclick={home}>View board</button>
            </div>
          {/if}
        </div>
      {:else}
        {#key screen}<section class="detail">{@render content(screen,true)}</section>{/key}
      {/if}
      <footer>
        <span class="sync" class:synced={session.state === 'synced'}>{session.state === 'synced' ? 'Synced' : session.state === 'pending' ? 'Saving…' : session.state === 'loading' ? 'Syncing…' : 'On this device'}</span>
        {#if session.viewer && session.state === 'local'}<button onclick={() => session.sync()}>Retry sync</button>{/if}
        {#if session.offline || readError}<button onclick={refresh}>Some feeds unavailable · Retry</button>{/if}
        <div class="drag"></div>
        <button onclick={() => visit('https://www.coinlore.com/cryptocurrency-data-api')}>Prices by CoinLore</button>
        <button onclick={() => visit('https://open-meteo.com/')}>Weather by Open-Meteo</button>
        <button onclick={() => visit('https://www.met.no/en')}>MET Norway</button>
        <button onclick={() => visit('https://creativecommons.org/licenses/by/4.0/')}>CC BY 4.0</button>
      </footer>
    {/if}
  </main>
</div>

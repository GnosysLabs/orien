<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { phone, haptic } from '../../platform.ts';
  import Heart from '@lucide/svelte/icons/heart';
  import Dropdown from '../../components/Dropdown.svelte';
  import Planet from './Planet.svelte';
  import type { PhoneVillage } from './phone.ts';
  import { direct, setMarket } from './market.ts';
  import MembersOnly from '../../components/MembersOnly.svelte';
  import Gazette from './Gazette.svelte';
  import Newspaper from '@lucide/svelte/icons/newspaper';
  import Swords from '@lucide/svelte/icons/swords';
  import Adventure from '../battle/Adventure.svelte';
  import NestingPage from '../pets/NestingPage.svelte';
  import type { Project } from './world.ts';
  import Camera from '@lucide/svelte/icons/camera';
  import Postcard from './Postcard.svelte';
  import HousePanel from './House.svelte';
  import type { Act } from '../../services/messages.ts';
  import type { Snapshot } from './postcard.ts';
  import { stampActivity } from '../passport/context.ts';
  import type { CommunityClient } from '../../services/community.ts';
  import Moon from '@lucide/svelte/icons/moon';
  import Sun from '@lucide/svelte/icons/sun';
  import Wind from '@lucide/svelte/icons/wind';
  import Fog from '@lucide/svelte/icons/cloud-fog';
  import Lightning from '@lucide/svelte/icons/cloud-lightning';
  import Snowflake from '@lucide/svelte/icons/snowflake';
  import Drizzle from '@lucide/svelte/icons/cloud-rain';
  import Orbit from '@lucide/svelte/icons/orbit';
  import Locate from '@lucide/svelte/icons/locate-fixed';
  import House from '@lucide/svelte/icons/house';
  import Play from '@lucide/svelte/icons/play';
  import Pause from '@lucide/svelte/icons/pause';
  import Minus from '@lucide/svelte/icons/minus';
  import Plus from '@lucide/svelte/icons/plus';
  import Close from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import type { Messenger } from '../../services/messages.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Name from '../looks/Name.svelte';
  import Effect from '../looks/Effect.svelte';
  import Rain from '../looks/Rain.svelte';
  import { bubbleOf, effectOf } from '../looks/looks.ts';
  import Orien from '../pets/Orien.svelte';
  import { districtOf, mateKey, readWorld, type Period, type World } from './world.ts';
  import { activities, ground, scene, type Selection } from './scene.ts';

  let { read, picture, viewer, legacy, act: phoneAct, chat, community, menu, banner, signIn, adopt, exit }: {
    legacy?: PhoneVillage; chat?: Messenger; community?: CommunityClient;
    /** On phones: your house and the adventure's requests, through the phone's Market session. */
    act?: Act;
    picture?: Messenger['picture'];
    read: NonNullable<Messenger['world']>; viewer?: number; menu: Snippet;
    banner?: Snippet<[boolean?, boolean?]>; signIn: () => void; adopt: () => void; exit: () => void;
  } = $props();
  const { t, tr, format } = display();
  const touch = $derived(phone || !!legacy);
  let canvas: HTMLCanvasElement;
  let shot = $state.raw<Snapshot>();
  let reading = $state(false);
  // The adventure "Back Through the Checkpoints" over the village, and why
  // it can't open yet (signed out, or no Orien of your own).
  let adventuring = $state(false);
  let questView = $state<Adventure>();
  let quest = $state<'login' | 'adopt'>();
  function adventure() {
    if (!act || !world) return;
    if (viewer == null || error === 'login') quest = 'login';
    else if (!world.mine) quest = 'adopt';
    else { quest = undefined; reading = false; adventuring = true; }
  }
  // Your house: the Oriens living with you, over the village.
  let housing = $state(false);
  // Dedicated Nesting Sanctuary page over the village.
  let nesting = $state(false);
  let nestView = $state<NestingPage>();
  function openNesting() {
    if (!act || !world) return;
    if (viewer == null || error === 'login') quest = 'login';
    else if (!world.mine) quest = 'adopt';
    else { quest = undefined; reading = false; adventuring = false; housing = false; nesting = true; }
  }
  const act: Act | undefined = $derived(chat ? (action => chat!.action(viewer ?? null, action)) as Act : phoneAct);
  // Nesting, the Arena and an extra house ask Orien Network themselves. In the phone app that
  // goes through the shell's guard, and a session that ended there (signed out, another
  // account, the app locked) puts the page away onto the village's own "Sign in".
  setMarket(async (method, path, body) => {
    if (!legacy?.market) return direct(method, path, body);
    try { return await legacy.market(method, path, body); }
    catch (e) {
      if ((e === 'signed-out' || e === 'account-changed' || e === 'locked') && !disposed) {
        adventuring = false; nesting = false; housing = false; reading = false; shot = undefined; quest = undefined;
        clear();
        error = 'login';
      }
      throw e;
    }
  });
  let helpDue = $state(0);
  // Anchor the server's remaining seconds when they arrive, even if the
  // Gazette is closed. A phone's clock and time zone never set eligibility.
  $effect(() => {
    const board = world?.village?.projects;
    const delay = board?.helped && board.retryAfter ? board.retryAfter * 1000 : 0;
    helpDue = delay ? performance.now() + delay : 0;
    if (!delay) return;
    const timer = setTimeout(() => { if (!document.hidden) void refresh(); }, delay);
    return () => clearTimeout(timer);
  });
  async function contribute(project: Project) {
    if (busy || !world?.village || (!chat && !legacy)) throw 'unavailable';
    const { district, village } = world;
    busy = true;
    try {
      const projects = legacy ? await legacy.help(district, project, village.projects.day)
        : await chat!.action(viewer ?? null, {kind:'worldhelp', district, project, day:village.projects.day});
      if (disposed || world?.district !== district) return;
      world = { ...world, village: { ...village, projects } };
      current?.village(world.village);
    } finally { busy = false; }
  }
  let captureFailed = $state(false);
  function capture() {
    try {
      shot = current?.snapshot();
      if (shot) haptic();
      captureFailed = !shot;
    } catch {
      captureFailed = true;
    }
  }
  let current: ReturnType<typeof scene> | undefined;
  let period = $state.raw<Period>();
  const relationships = { best: 'Best friends', rivals: 'Friendly rivals', friends: 'Friends' } as const;
  const weather = { clear: Sun, wind: Wind, rain: Drizzle, fog: Fog, storm: Lightning, snow: Snowflake };
  const sky = { clear: 'Clear skies', wind: 'Wind', rain: 'Rain', fog: 'Fog', storm: 'Thunderstorm', snow: 'Snow' } as const;
  const seasons = { spring: 'Spring', summer: 'Summer', autumn: 'Autumn', winter: 'Winter' } as const;
  let world = $state.raw<World>();
  let selected = $state.raw<Selection | null>(null);
  let busy = $state(false);
  let error = $state<'login' | 'unavailable'>();
  let paused = $state(matchMedia('(prefers-reduced-motion: reduce)').matches);
  let disposed = false;

  const alerts = stampActivity();
  let nightBusy = false;
  let nightWinner: number | undefined;
  let nightMessage = $state('');
  async function claimNightSeal() {
    const id = viewer;
    if (!id || !community || !world?.skyTicket || nightBusy || nightWinner === id) return;
    nightBusy = true;
    try {
      const result = await community.request(id, { kind: 'passport',
        change: { action: 'night_shift', district: world.district, ticket: world.skyTicket } });
      if (disposed || viewer !== id || result.viewer !== id) return;
      if (result.discoveries?.awards.telescope === undefined) throw 'unavailable';
      nightWinner = id;
      current?.skySeal(false);
      alerts?.receive(result);
      nightMessage = alerts ? '' : 'Night Shift earned! Look in your passport.';
    } catch {
      if (disposed || viewer !== id) return;
      nightMessage = 'Couldn’t collect the seal. Try again at night.';
      void refresh();
    } finally { nightBusy = false; }
  }

  function clear() {
    current?.destroy();
    current = undefined;
    selected = null;
    world = undefined;
  }

  async function visit(district?: number, find = false, target?: number) {
    if (busy || disposed) return;
    busy = true;
    const start = performance.now();
    try {
      const data = readWorld(await read(viewer ?? null, district));
      if (disposed) return;
      const aim = target ?? data.mine;
      if (find && !data.residents.some(p => p.plot === (aim && aim >= mateKey(0, 0) ? aim % mateKey(0, 0) : aim))) throw 'unavailable';
      // Align the local monotonic clock with the server, allowing for the return trip.
      const offset = data.time - (start + performance.now()) / 2;
      const same = world?.district === data.district;
      if (!same || !current || JSON.stringify(data.residents) !== JSON.stringify(world?.residents)) {
        // What shows stays until the new neighborhood is drawn.
        const made = await ground(data, touch, () => !disposed);
        if (!made || disposed) return;
        const previous = same ? current?.position() : undefined;
        clear();
        current = scene(canvas, data, made, s => selected = s, p => period = p, touch, act ? key => {
          if (key === 'lighthouse') adventure();
          if (key === 'observatory' && (legacy || import.meta.env.VITE_ORIEN_LIVE === 'true')) void claimNightSeal();
        } : undefined);
        current.pause(paused);
        if (previous) current.restore(previous);
      }
      current.village(data.village);
      if (legacy || import.meta.env.VITE_ORIEN_LIVE === 'true') {
        current.skySeal(!!(viewer && act && community && data.skyTicket && nightWinner !== viewer));
      }
      current.sync(performance.now() + offset, data.timeline);
      world = data;
      error = undefined;
      if (find && aim) current.select({ plot: aim, home: false });
    } catch (e) {
      if (disposed) return;
      const login = e === 'signed-out' || e === 'account-changed' || e === 'locked';
      if (login) { reading = false; shot = undefined; clear(); }
      error = login ? 'login' : 'unavailable';
    } finally { busy = false; }
  }

  // Find My Orien: with more than one Orien (or house), a short list chooses which to show.
  // Houses in other districts are read when the list opens, to learn who lives there.
  type Mine = { key: number; name: string | null; house: number };
  let picking = $state(false);
  let others = $state.raw<Mine[]>([]);
  const owned = (data: World): Mine[] => (data.houses ?? (data.mine ? [data.mine] : [])).flatMap((plot, house) => {
    const r = data.residents.find(p => p.plot === plot);
    return r ? [{ key: plot, name: r.name, house }, ...(r.housemates ?? []).slice(0, 2).map((m, i) => ({ key: mateKey(plot, i), name: m.name, house }))] : [];
  });
  const roster = $derived.by(() => {
    if (!world) return [] as Mine[];
    const here = owned(world);
    const seen = new Set(here.map(m => m.key));
    return [...here, ...others.filter(m => !seen.has(m.key))].sort((a, b) => a.house - b.house || a.key - b.key);
  });
  const crowd = $derived((world?.houses?.length ?? 0) > 1 || roster.length > 1);
  async function openList() {
    picking = !picking;
    const w = world;
    if (!picking || !w?.houses) return;
    const away = [...new Set(w.houses.map(districtOf))].filter(d => d !== w.district);
    const found: Mine[] = [];
    for (const d of away) {
      try { found.push(...owned(readWorld(await read(viewer ?? null, d)))); } catch { /* that district stays unlisted */ }
    }
    if (!disposed) others = found;
  }
  function findMine(key = world?.mine ?? undefined) {
    picking = false;
    if (!key) return;
    const plot = key >= mateKey(0, 0) ? key % mateKey(0, 0) : key;
    if (current && world?.residents.some(p => p.plot === plot)) current.select({ plot: key, home: false });
    else void visit(districtOf(plot), true, key);
  }
  // A dot on Nesting when something waits there: an egg ready to hatch, or another player asking.
  // It only looks; a session that ended is left for the page itself to notice.
  let nestDue = $state(false);
  let nestTick = $state(0);
  const nestHome = $derived(world?.mine ?? null);
  $effect(() => {
    void nestTick;
    if (nestHome == null || viewer == null || !act) { nestDue = false; return; }
    if (nesting) return;
    const ask = legacy?.market ?? direct;
    let stale = false;
    ask('GET', '/pets/nest').then((nest: { eggs?: { ready?: boolean; hatch_at?: number }[]; requests?: { direction?: string; status?: string }[] } | null) => {
      if (stale) return;
      const now = Date.now() / 1000;
      nestDue = !!nest?.eggs?.some(egg => egg.ready || (egg.hatch_at ?? Infinity) <= now)
        || !!nest?.requests?.some(r => r.direction === 'received' && (r.status ?? 'pending') === 'pending');
    }).catch(() => { if (!stale) nestDue = false; });
    return () => { stale = true; };
  });
  export function refresh() { return visit(world?.district); }
  /** Whether Back stays on this page: something is open over the village. */
  export function inside() { return !!(adventuring || nesting || housing || quest || selected?.focused); }
  export function back() {
    // A stage sheet in the adventure closes first.
    if (adventuring) { if (!questView?.back()) adventuring = false; }
    // A step open inside Nesting (asking another player) closes first.
    else if (nesting) { if (!nestView?.back()) nesting = false; }
    else if (housing) housing = false;
    else if (quest) quest = undefined;
    else if (selected?.focused) current?.select(null);
    else exit();
  }
  export function home() { current?.reset(); }
  export function keyboard(event: KeyboardEvent) {
    if (adventuring || reading || shot || event.ctrlKey || event.metaKey || event.altKey) return;
    if (nesting) { if (event.key === 'Escape') { if (!nestView?.back()) nesting = false; event.preventDefault(); } return; }
    if (quest && event.key === 'Escape') { quest = undefined; event.preventDefault(); return; }
    if (housing) { if (event.key === 'Escape') { housing = false; event.preventDefault(); } return; }
    switch (event.key) {
      case 'Escape': if (selected) current?.select(null); else exit(); break;
      case '+': case '=': current?.zoom(1.25); break;
      case '-': current?.zoom(.8); break;
      case 'ArrowUp': current?.pan(0, -56); break;
      case 'ArrowDown': current?.pan(0, 56); break;
      case 'ArrowRight': current?.pan(56, 0); break;
      case 'ArrowLeft': current?.pan(-56, 0); break;
      default: return;
    }
    event.preventDefault();
  }

  onMount(() => {
    void refresh();
    const wake = () => { if (!document.hidden) void refresh(); };
    const seen = () => {
      if (document.hidden) return;
      void refresh();
      if (!nesting) nestTick++;
    };
    const timer = setInterval(wake, 30000);
    document.addEventListener('visibilitychange', seen);
    return () => {
      disposed = true;
      clearInterval(timer);
      document.removeEventListener('visibilitychange', seen);
      current?.destroy();
    };
  });
</script>

{#snippet newspaper()}
  {#if world?.village && world.residents.length}
    <button class="hud gazette" onclick={() => reading=true} title={t('Gazette')} aria-label={t('Gazette')}>
      <Newspaper size={17}/><span>{t('Gazette')}</span>
      {#if !world.village.projects.helped && world.village.projects.items.some(item=>item.finished==null)}<i></i>{/if}
    </button>
  {/if}
{/snippet}

{#snippet questButton()}
  {#if world && act}
    <button class="hud quest" onclick={adventure} title={t('Battle')} aria-label={t('Battle')}>
      <Swords size={17}/><span>{t('Battle')}</span>
    </button>
  {/if}
{/snippet}

{#snippet nestingButton()}
  {#if world && act}
    <button class="hud nest" onclick={openNesting} title={t('Nesting')} aria-label={nestDue ? t('Nesting: something is waiting for you') : t('Nesting')}>
      <Heart size={17}/><span>{t('Nesting')}</span>
      {#if nestDue}<i></i>{/if}
    </button>
  {/if}
{/snippet}

<div class="verse" class:touch>
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><Planet size={19}/>{t('Orienverse')}</h1>
    <div class="drag" data-tauri-drag-region></div>
    {#if world && !world.mine && !touch}
      <button class="action" onclick={adopt}>{t('Adopt an Orien')}</button>
    {/if}
    {#if touch}{@render newspaper()}{@render questButton()}{@render nestingButton()}{/if}
    {@render banner?.(busy)}
  </header>
  <main aria-label={t('Orienverse')} aria-busy={busy} class:away={adventuring || nesting}>
    <canvas bind:this={canvas} aria-label={t('Drag to explore. Select an Orien or a house to follow its resident.')} class:visible={!!world}></canvas>
    {#if world}
      <div class="hud location" class:linked={!!selected?.focused && !!selected?.resident.friends?.length}>
        <Orbit size={18}/>
        {#if world.districts > 1}
          <Dropdown variant="plain" label={t('Neighborhood')} value={world.district} disabled={busy} onchange={district => void visit(district)}
            options={Array.from({ length: world.districts }, (_, i) => ({ value: i, label: i === 0 ? 'Ornlandia' : t('Neighborhood') + ' ' + (i + 1) }))}/>
        {:else}Ornlandia{/if}
        {#if period}
          {@const Weather = period.weather === 'clear' && period.turn % 8 >= 5 ? Moon : weather[period.weather]}
          <span class="season" title={t(sky[period.weather])}><Weather size={15} aria-label={t(sky[period.weather])}/>{t(seasons[period.season])}</span>
          {#if period.event}
            <button class="outing" onclick={() => current?.gathering()}><Locate size={14}/><span>{tr(activities[period.event])}</span></button>
          {/if}
        {/if}
      </div>
      {#if !touch}<div class="hud-row">{@render newspaper()}{@render questButton()}{@render nestingButton()}</div>{/if}
      {#if selected?.focused && selected.resident.friends?.length}
        <div class="hud friends">
          {#each selected.resident.friends as link}
            {@const peer = world.residents.find(p => p.plot === link.plot)}
            {#if peer}
              <button class="jump" aria-label={t(relationships[link.kind]) + ' · ' + (peer.name || 'Orien')} title={t(relationships[link.kind]) + " · " + (peer.name || "Orien")} onclick={() => current?.select({ plot: peer.plot, home: false })}>
                <Orien seed={peer.seed} stage={peer.stage} evo={peer.evo} outfit={peer.outfit} size={32} portrait/>
                <span><small>{t(relationships[link.kind])}</small>{peer.name || 'Orien'}</span>
              </button>
            {/if}
          {/each}
        </div>
      {/if}
      {@const toggle = t(paused ? 'Return to live view' : 'Pause view')}
      <footer class:visiting={selected?.room} class:picked={!!selected}>
        {#if selected}
          {@const pet = selected.resident}
          <div class="hud resident" class:hint={!selected.focused} aria-live="polite">
            <div class="pet">
              <Orien seed={pet.seed} stage={pet.stage} evo={pet.evo} outfit={pet.outfit} size={54} portrait/>
              <div class="description">
                <strong>{pet.name || 'Orien'}</strong>
                <span>{#if selected.close}<b title={t('Close friends')}>♥</b> {/if}{selected.activity === 'Visiting with {0}' ? format('Visiting with {0}', selected.friend || t('another Orien')) : tr(selected.activity)}</span>
              </div>
            </div>
            {#if pet.owner}
              {@const owner = pet.owner}
              {@const effect = effectOf(owner.look)}
              {@const skin = bubbleOf(owner.look)}
              <div class="owner {skin?.class ?? ''}" style={skin?.style} class:plain={!skin}>
                {#if skin?.rain}<Rain cell={10} under/>{/if}
                {#if effect}<Effect item={effect} dense={0.45}/>{/if}
                <Avatar name={owner.name} file={owner.picture} load={picture} look={owner.look} size={42}/>
                <div class="identity">
                  <small>{t('Owner')}</small>
                  <Name name={'@' + owner.name} look={owner.look} sign={19}/>
                </div>
              </div>
            {/if}
            {#if selected.focused}
              {#if selected.home}
                <button class="jump" onclick={() => current?.select({ plot: pet.plot, home: false })}><Locate size={15}/>{t('Follow')}</button>
              {:else}
                <button class="jump" onclick={() => current?.select({ plot: selected?.inside ?? pet.plot, home: true })}>
                  <House size={15}/>{selected.inside ? t('Peek inside') : t('See home')}
                </button>
              {/if}
              <button class="icon" aria-label={t('Close')} onclick={() => current?.select(null)}><Close size={16}/></button>
            {/if}
          </div>
        {/if}
        <div class="controls" class:indoors={selected?.room}>
          <div class="hud tools">
            {#if selected?.room}
              <button class="jump" aria-label={t('Back to village')} onclick={() => current?.select(null)}><Orbit size={17}/><span>{t('Back to village')}</span></button>
            {:else}
              <button class="icon" aria-label={t('Zoom out')} title={t('Zoom out')} onclick={() => current?.zoom(.8)}><Minus size={18}/></button>
              <button class="icon" aria-label={t('Zoom in')} title={t('Zoom in')} onclick={() => current?.zoom(1.25)}><Plus size={18}/></button>
            {/if}
            <button class="icon" aria-label={toggle} title={toggle} onclick={() => { paused = !paused; current?.pause(paused); }}>
              {#if paused}<Play size={16}/>{:else}<Pause size={16}/>{/if}
            </button>
          </div>
          <button class="shutter" title={t('Take a snapshot')} aria-label={t('Take a snapshot')} onclick={capture}>
            <Camera size={19} strokeWidth={2.25}/><span>{t('Take a snapshot')}</span>
          </button>
          <!-- On a phone, a row of its own under the map's tools: labelled, under the thumb. -->
          <div class="go">
            {#if world.mine && act}
              <button class="housebtn" onclick={() => housing = !housing} aria-pressed={housing} aria-label={t('Your Houses')}>
                <House size={18}/><span>{t('Your Houses')}</span>
              </button>
            {/if}
            {#if world.mine}
              <span class="findwrap">
                {#if picking && crowd}
                  <span class="picks" role="menu">
                    {#each roster as m (m.key)}
                      <button role="menuitem" onclick={() => findMine(m.key)}>{m.name ?? t('Your Orien')}</button>
                    {/each}
                  </span>
                {/if}
                <button class="finder" onclick={() => crowd ? void openList() : findMine()} disabled={busy}
                  aria-label={t('Find My Orien')} aria-haspopup={crowd ? 'menu' : undefined} aria-expanded={crowd ? picking : undefined}>
                  <Locate size={18} strokeWidth={2.25}/><span>{t('Find My Orien')}</span>
                </button>
              </span>
            {:else if touch}
              <button class="finder" onclick={adopt} aria-label={t('Adopt an Orien')}>
                <Heart size={18}/><span>{t('Adopt an Orien')}</span>
              </button>
            {/if}
          </div>
        </div>
      </footer>
    {/if}
    {#if error === 'login'}
      <div class="gate"><MembersOnly why={t('Sign in to Orien Network to visit the Orienverse.')} {signIn}/></div>
    {:else if error || !world || !world.residents.length}
      <div class="hud status" role="status">
        {#if error}
          {t('Orienverse is unavailable right now.')}
          <button class="action" disabled={busy} onclick={refresh}>{t('Try again')}</button>
        {:else if !world}{t('Loading…')}
        {:else}{t('No Oriens live here yet.')}{/if}
      </div>
    {/if}
    {#if nightMessage && !error && !quest}
      <div class="hud status quest-note" role="status">
        <Moon size={18}/><span>{tr(nightMessage)}</span>
        <button class="icon" aria-label={t('Close')} onclick={() => nightMessage = ''}><Close size={16}/></button>
      </div>
    {/if}
    {#if quest && !adventuring && !nesting}
      <div class="hud status quest-note" role="status">
        <Swords size={17}/>
        <span>{quest === 'login' ? t('Sign in to go on the adventure.') : t('Adopt an Orien to go on the adventure.')}</span>
        {#if quest === 'login'}
          <button class="action" onclick={() => { quest = undefined; signIn(); }}>{t('Sign in to Orien Network')}</button>
        {:else}
          <button class="action" onclick={() => { quest = undefined; adopt(); }}>{t('Adopt an Orien')}</button>
        {/if}
        <button class="icon" aria-label={t('Close')} title={t('Close')} onclick={() => quest = undefined}><Close size={16}/></button>
      </div>
    {/if}
    {#if housing && act && world?.mine}
      <HousePanel {act} {touch} close={() => housing = false} chat={() => { housing = false; adopt(); }} changed={() => void refresh()}/>
    {/if}
    {#if captureFailed}
      <div role="alert" class="hud status">{t('Couldn’t create the postcard. Try again.')}
        <button class="icon" aria-label={t('Close')} onclick={() => captureFailed = false}><Close size={16}/></button>
      </div>
    {/if}
  </main>
  {#if reading && world?.village}
    <Gazette {helpDue} village={world.village} residents={world.residents} district={world.district} {busy} {contribute}
      close={()=>reading=false}
      follow={plot=>{reading=false; current?.select({plot,home:false});}}
      locate={key=>{reading=false; current?.site(key);}}/>
  {/if}
  {#if adventuring && act}
    <Adventure bind:this={questView} {act} {touch} {viewer} close={() => adventuring = false} {picture}/>
  {/if}
  {#if nesting && act}
    <NestingPage bind:this={nestView} {act} {touch} close={() => nesting = false} changed={() => void refresh()}/>
  {/if}
  {#if shot}
    {@const where = shot.district === 0 ? 'Ornlandia' : t('Neighborhood') + ' ' + (shot.district + 1)}
    {@const occasion = shot.period.event ? tr(activities[shot.period.event]) : t(sky[shot.period.weather])}
    <Postcard {legacy} {shot} {chat} {community} {viewer} close={() => shot = undefined}
      line={[where, t(seasons[shot.period.season]), occasion].join('   ·   ')}/>
  {/if}
</div>

<style>
  .verse { height: 100%; display: grid; grid-template-rows: 50px minmax(0,1fr); grid-template-columns: minmax(0,1fr); }
  header, h1, .hud, .jump { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic,26px); color: var(--dim); }
  h1, .location { font-size: 13px; font-weight: 540; color: var(--ink); }
  .drag { flex: 1; align-self: stretch; }
  main { position: relative; grid-row: 2; grid-column: 1; margin-left: var(--inset, 0px); overflow: hidden; container-type: inline-size; }
  canvas { display: block; width: 100%; height: 100%; image-rendering: pixelated; touch-action: none; opacity: 0; cursor: grab; }
  canvas.visible { opacity: 1; }
  .hud { position: absolute; background: var(--panel); color: var(--ink); box-shadow: 0 3px 12px #20112333; border: 1px solid var(--stroke); border-radius: 14px; font-size: 13px; }
  .gazette { left:18px; top:69px; padding:10px 14px; font-weight:650; color:#442d2b; background:#fff0cd; }
  .hud-row { position:absolute; left:18px; top:69px; display:flex; flex-wrap:wrap; gap:8px; max-width:calc(100% - 36px); }
  .hud-row .hud { position:relative; inset:auto; }
  /* Under the adventure the map stays as a blurred backdrop; its controls would only show through as dark smudges. */
  main.away .hud { visibility:hidden; }
  .quest { padding:10px 14px; font-weight:650; color:#1f2a52; background:#dbe6ff; }
  .quest:hover { background:#ebf1ff; }
  .nest { padding:10px 14px; font-weight:650; color:#4a2030; background:#ffe0e8; }
  .nest:hover { background:#ffedf2; }
  .quest-note { gap:10px; flex-wrap:wrap; justify-content:center; max-width:calc(100% - 32px); }
  .quest-note > :global(svg) { color:var(--dim); }
  .gazette:hover { background:#fffae7; }
  .gazette i { width:7px; height:7px; border-radius:50%; background:#b7492b; }
  .nest i { width:7px; height:7px; border-radius:50%; background:#d6336c; }
  .location { left: 18px; top: 18px; padding: 10px 14px; }
  .season, .outing { display: inline-flex; align-items: center; gap: 6px; color: var(--dim); border-inline-start: 1px solid var(--stroke); padding-inline-start: 10px; }
  .outing { cursor: pointer; color: var(--ink); font: inherit; }
  .outing:hover { text-decoration: underline; }
  .description b { color: #eb6784; }
  .location :global(.select) { min-width: 0; min-height: 28px; margin-block: -6px; padding: 0 7px; color: inherit; font: inherit; }
  .location :global(.select span) { display: block; }
  .friends { top: 18px; right: 18px; padding: 2px; gap: 0; max-width: calc(100% - 395px); overflow-x: auto; }
  .friends .jump { padding: 4px 9px; gap: 5px; font-size: 12px; }
  .friends small { display: block; color: var(--dim); font-size: 10px; }
  .friends span { display: block; text-align: start; }
  @container (max-width: 780px) { .friends { max-width: 39%; } .friends span { display: none; } }
  footer {
    position: absolute; inset: auto 18px 18px; display: flex; flex-wrap: wrap; gap: 12px;
    align-items: flex-end; justify-content: flex-end; pointer-events: none;
  }
  footer .hud { position: relative; }
  .controls { display: flex; align-items: center; gap: 10px; pointer-events: auto; }
  .go { display: contents; }
  .findwrap { position: relative; display: flex; }
  .picks { position: absolute; bottom: calc(100% + 8px); left: 0; display: flex; flex-direction: column; gap: 2px; padding: 6px; min-width: 100%;
    border-radius: 14px; background: #ffe881; border: 1px solid #402e4066; box-shadow: 0 6px 18px #20112360; z-index: 5; }
  .picks button { padding: 10px 12px; min-height: 40px; border-radius: 10px; text-align: left; white-space: nowrap; font-size: 13px; font-weight: 650; color: #322533; }
  .picks button:hover { background: #fff1aa; }
  .picks button:active { background: #ffd459; }
  .finder, .shutter {
    display: flex; align-items: center; gap: 8px; padding: 0 15px; min-height: 44px;
    border-radius: 14px; background: #ffe881; color: #322533; border: 1px solid #402e4066;
    font-size: 13px; font-weight: 650; white-space: nowrap;
    box-shadow: inset 0 1px #fff8, 0 3px 12px #20112340;
  }
  .finder:enabled:hover { background: #fff1aa; }
  .finder:enabled:active { background: #ffd459; }
  .shutter { color: #322047; background: #d9c5ff; }
  .housebtn {
    display: flex; align-items: center; gap: 8px; padding: 0 15px; min-height: 44px; border-radius: 14px; white-space: nowrap;
    background: #c4f1dc; color: #1a3d2f; border: 1px solid #402e4066; font-size: 13px; font-weight: 650;
    box-shadow: inset 0 1px #fff8, 0 3px 12px #20112340;
  }
  .housebtn:hover, .housebtn[aria-pressed='true'] { background: #d9f7e9; }
  .housebtn:active { background: #9fe5c4; }
  .housebtn:focus-visible { outline: 3px solid #402e40; outline-offset: 2px; }
  @container (max-width: 760px) { .housebtn span { display: none; } }
  .shutter:hover { background: #e9dbff; }
  .shutter:active { background: #c5a6ff; }
  @container (max-width: 620px) {
    .shutter { padding: 0 12px; }
    .shutter span { display: none; }
  }
  .finder:focus-visible, .shutter:focus-visible { outline: 3px solid #402e40; outline-offset: 2px; }
  .tools { padding: 4px; gap: 2px; }
  .tools button { color: var(--ink); }
  .gate { position: absolute; inset: 0; z-index: 1; overflow-y: auto; padding: clamp(14px,3cqi,40px); background: var(--background); }
  .status { top: 50%; left: 50%; transform: translate(-50%,-50%); padding: 12px 18px; }
  .resident { margin-right: auto; padding: 6px 10px; max-width: 100%; flex-wrap: wrap; pointer-events: auto; }
  .hint { pointer-events: none; }
  .pet, .owner { display: flex; align-items: center; min-width: 0; gap: 9px; }
  .pet { padding-right: 5px; }
  .owner { position: relative; isolation: isolate; border-radius: 10px; padding: 6px 12px; }
  /* Over the owner's profile effect. */
  .owner > .identity, .owner > :global(span) { position: relative; }
  .owner.plain { border-inline-start: 1px solid var(--stroke); border-radius: 0; padding-inline-start: 16px; }
  .identity { position: relative; display: flex; flex-direction: column; align-items: flex-start; min-width: 0; font-size: 14px; font-weight: 600; }
  .identity small { color: var(--dim); font-weight: 450; }
  .description { display: grid; gap: 3px; min-width: 0; }
  .description strong, .description span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .description span { color: var(--dim); font-size: 12px; }
  .jump { gap: 6px; padding: 8px; border-radius: 8px; white-space: nowrap; }
  .jump:hover { background: var(--stroke); }
  .touch { grid-template-rows:52px minmax(0,1fr); }
  .touch > header { padding:0 10px 0 4px; gap:5px; }
  .touch h1 { font-size:16px; font-weight:650; gap:6px; }
  .touch .gazette { position:relative; inset:auto; padding:0 12px; height:40px; gap:6px; box-shadow:none; }
  .touch .quest { position:relative; inset:auto; padding:0 12px; height:40px; gap:6px; box-shadow:none; }
  /* Nesting sits in the top bar with them (it floated over the title before). */
  .touch .nest { position:relative; inset:auto; padding:0 12px; height:40px; gap:6px; box-shadow:none; }
  .touch .gazette i { position:absolute; right:-1px; top:0; width:9px; height:9px; border:1px solid #ffe9c5; }
  .touch .nest i { position:absolute; right:-1px; top:0; width:9px; height:9px; border:1px solid #ffe0e8; }
  .touch button { touch-action:manipulation; }
  .touch .hud { border-radius:16px; }
  .touch .icon, .touch .jump { min-width:44px; min-height:44px; justify-content:center; }
  .touch .location { inset:10px auto auto 10px; padding:0 12px; min-height:44px; max-width:calc(100% - 20px); gap:6px; }
  .touch .location > :global(svg) { display:none; }
  .touch .location :global(.select) { min-height:42px; margin-block:0; min-width:0; max-width:42vw; }
  .touch .season { white-space:nowrap; padding-inline-start:8px; }
  .touch .outing { position:absolute; top:50px; left:0; padding:0 12px; min-height:44px; max-width:calc(100vw - 32px); white-space:nowrap; border:1px solid var(--stroke); border-radius:15px; background:var(--panel); box-shadow:0 2px 8px #20112333; }
  .touch .outing span { min-width:0; overflow:hidden; text-overflow:ellipsis; }
  .touch .friends { inset:10px 10px auto auto; max-width:40%; padding:0; }
  .touch .friends .jump { padding:3px; }
  .touch .friends span { display:none; }
  @media(min-width:375px) {
    .touch .friends .jump:only-child { padding-inline-end:10px; }
    .touch .friends .jump:only-child span { display:block; max-width:21vw; white-space:nowrap; text-overflow:ellipsis; overflow:hidden; }
  }
  .touch footer { inset:auto 10px calc(10px + var(--safe-bottom,0px)); gap:8px; }
  /* Two rows on a phone: the map's tools and the camera, then Your house and
     Find My Orien with their labels, side by side under the thumb. A long
     language puts each on its own line; a label is never cut or hidden. */
  .touch .controls { flex:1; flex-wrap:wrap; gap:8px; justify-content:space-between; }
  .touch .tools { padding:1px; gap:0; }
  .touch .tools :is(.icon, .jump) { min-height:46px; }
  .touch .shutter span { display:none; }
  .touch .controls.indoors .tools .jump { color:#ffe6aa; background:#443354; border-radius:14px; padding-inline:10px 12px; }
  .touch .shutter { min-width:48px; min-height:48px; padding:0; justify-content:center; border-radius:16px; }
  .touch .go { display:flex; flex:1 1 100%; flex-wrap:wrap; gap:8px; }
  .touch .go > button { flex:1 1 0; min-width:max-content; }
  .touch .finder, .touch .housebtn { min-height:48px; min-width:48px; justify-content:center; padding:0 16px; gap:8px; border-radius:16px; }
  .touch .housebtn span { display:inline; }
  .touch .resident { width:100%; padding:8px; display:grid; grid-template-columns:minmax(0,1fr) auto 44px; gap:5px; }
  .touch .resident .pet { grid-column:1; grid-row:1; }
  .touch .resident .owner { grid-column:1 / 3; grid-row:2; padding:5px 8px; border-radius:12px; border:0; }
  .touch .resident .owner.plain { background:var(--surface); }
  .touch .resident .jump { grid-column:2 / 4; grid-row:1; font-size:12px; padding:4px 8px; }
  .touch .resident .icon { grid-column:3; grid-row:2; }
  .touch .resident .identity { overflow:hidden; padding:4px 0; }
  /* A long name or activity wraps; it is never cut. */
  .touch .description strong, .touch .description span { white-space:normal; overflow:visible; overflow-wrap:anywhere; }
  .touch .resident .identity :global(.look-name) { max-width:100%; }
  .touch .status { width:max-content; max-width:calc(100% - 32px); flex-wrap:wrap; justify-content:center; }
  @media(max-width:374px) {
    .touch .location.linked .season { display:none; }
  }
  @media(max-width:430px) {
    .touch .gazette, .touch .quest, .touch .nest { min-width:44px; justify-content:center; }
    .touch .gazette span, .touch .quest span, .touch .nest span { display:none; }
  }
  @media(max-width:520px) {
    .touch .location.linked { max-width:calc(59% - 22px); }
    .touch .location.linked :global(.select) { flex:1; }
    .touch .friends { border-radius:22px; }
    .touch .location.linked .season { font-size:11px; }
  }
  @media(orientation:landscape) and (max-height:560px) {
    .touch { grid-template-rows:44px minmax(0,1fr); }
    .touch footer { align-items:flex-end; bottom:max(6px,var(--safe-bottom,0px)); flex-wrap:nowrap; }
    .touch .resident { max-width:310px; }
    .touch .visiting .resident { max-width:min(38%,310px); }
    .touch .visiting .resident .jump { padding-inline:4px; }
    .touch .tools .jump span { display:none; }
    .touch .picked .finder span, .touch .picked .housebtn span { display:none; }
    .touch .location { top:6px; }
    .touch .friends { top:6px; }
    /* One row along the bottom: the screen is short, not narrow. */
    .touch .controls { flex:0 0 auto; align-self:end; flex-wrap:nowrap; }
    .touch .go { flex:0 0 auto; flex-wrap:nowrap; }
    .touch .go > button { flex:none; padding:0 12px; }
    .touch .resident .pet { overflow:hidden; }
  }
</style>

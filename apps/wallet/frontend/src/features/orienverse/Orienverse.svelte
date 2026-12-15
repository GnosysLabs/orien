<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import Gazette from './Gazette.svelte';
  import Newspaper from '@lucide/svelte/icons/newspaper';
  import type { Project } from './world.ts';
  import Camera from '@lucide/svelte/icons/camera';
  import Postcard from './Postcard.svelte';
  import type { Snapshot } from './postcard.ts';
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
  import { districtOf, readWorld, type Period, type World } from './world.ts';
  import { activities, scene, type Selection } from './scene.ts';

  let { read, picture, viewer, chat, community, menu, banner, signIn, adopt, exit }: {
    chat?: Messenger; community?: CommunityClient;
    picture?: Messenger['picture'];
    read: NonNullable<Messenger['world']>; viewer?: number; menu: Snippet;
    banner?: Snippet<[boolean?, boolean?]>; signIn: () => void; adopt: () => void; exit: () => void;
  } = $props();
  const { t, tr, format } = display();
  let canvas: HTMLCanvasElement;
  let shot = $state.raw<Snapshot>();
  let reading = $state(false);
  async function contribute(project: Project) {
    if (busy || !world?.village || !chat) throw 'unavailable';
    const { district, village } = world;
    busy = true;
    try {
      const projects = await chat.action(viewer ?? null, {kind:'worldhelp', district, project, day:village.projects.day});
      if (disposed || world?.district !== district) return;
      world = { ...world, village: { ...village, projects } };
      current?.village(world.village);
    } finally { busy = false; }
  }
  let captureFailed = $state(false);
  function capture() {
    try {
      shot = current?.snapshot();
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

  function clear() {
    current?.destroy();
    current = undefined;
    selected = null;
    world = undefined;
  }

  async function visit(district?: number, find = false) {
    if (busy || disposed) return;
    busy = true;
    const start = performance.now();
    try {
      const data = readWorld(await read(viewer ?? null, district));
      if (disposed) return;
      if (find && !data.residents.some(p => p.plot === data.mine)) throw 'unavailable';
      // Align the local monotonic clock with the server, allowing for the return trip.
      const offset = data.time - (start + performance.now()) / 2;
      const same = world?.district === data.district;
      if (!same || !current || JSON.stringify(data.residents) !== JSON.stringify(world?.residents)) {
        const previous = same ? current?.position() : undefined;
        clear();
        current = scene(canvas, data, s => selected = s, p => period = p);
        current.pause(paused);
        if (previous) current.restore(previous);
      }
      current.village(data.village);
      current.sync(performance.now() + offset, data.timeline);
      world = data;
      error = undefined;
      if (find && data.mine) current.select({ plot: data.mine, home: false });
    } catch (e) {
      if (disposed) return;
      const login = e === 'signed-out' || e === 'account-changed' || e === 'locked';
      if (login) { reading = false; shot = undefined; clear(); }
      error = login ? 'login' : 'unavailable';
    } finally { busy = false; }
  }

  function findMine() {
    if (!world?.mine) return;
    const plot = world.mine;
    if (current && world.residents.some(p => p.plot === plot)) current.select({ plot, home: false });
    else void visit(districtOf(plot), true);
  }
  export function refresh() { return visit(world?.district); }
  export function home() { current?.reset(); }
  export function keyboard(event: KeyboardEvent) {
    if (reading || shot || event.ctrlKey || event.metaKey || event.altKey) return;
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
    const timer = setInterval(wake, 30000);
    document.addEventListener('visibilitychange', wake);
    return () => {
      disposed = true;
      clearInterval(timer);
      document.removeEventListener('visibilitychange', wake);
      current?.destroy();
    };
  });
</script>

<div class="verse">
  <header data-tauri-drag-region>
    {@render menu()}
    <h1><Orbit size={17}/>Orienverse</h1>
    <div class="drag" data-tauri-drag-region></div>
    {#if world && !world.mine}
      <button class="action" onclick={adopt}>{t('Adopt an Orien')}</button>
    {/if}
    {@render banner?.(busy)}
  </header>
  <main aria-label="Orienverse" aria-busy={busy}>
    <canvas bind:this={canvas} aria-label={t('Drag to explore. Select an Orien or a house to follow its resident.')} class:visible={!!world}></canvas>
    {#if world}
      <div class="hud location">
        <Orbit size={18}/>
        {#if world.districts > 1}
          <select aria-label={t('Neighborhood')} value={world.district} disabled={busy}
            onchange={event => void visit(Number(event.currentTarget.value))}>
            {#each Array(world.districts) as _, i}
              <option value={i}>{i === 0 ? 'Ornlandia' : t('Neighborhood') + ' ' + (i + 1)}</option>
            {/each}
          </select>
        {:else}Ornlandia{/if}
        {#if period}
          {@const Weather = period.weather === 'clear' && period.turn % 8 >= 5 ? Moon : weather[period.weather]}
          <span class="season" title={t(sky[period.weather])}><Weather size={15} aria-label={t(sky[period.weather])}/>{t(seasons[period.season])}</span>
          {#if period.event}
            <button class="outing" onclick={() => current?.gathering()}><Locate size={14}/>{tr(activities[period.event])}</button>
          {/if}
        {/if}
      </div>
      {#if world.village && world.residents.length}
        <button class="hud gazette" onclick={() => reading=true}>
          <Newspaper size={17}/>{t('Gazette')}
          {#if !world.village.projects.helped && world.village.projects.items.some(item=>item.finished==null)}<i></i>{/if}
        </button>
      {/if}
      {#if selected?.focused && selected.resident.friends?.length}
        <div class="hud friends">
          {#each selected.resident.friends as link}
            {@const peer = world.residents.find(p => p.plot === link.plot)}
            {#if peer}
              <button class="jump" title={t(relationships[link.kind]) + " · " + (peer.name || "Orien")} onclick={() => current?.select({ plot: peer.plot, home: false })}>
                <Orien seed={peer.seed} stage={peer.stage} outfit={peer.outfit} size={32} portrait/>
                <span><small>{t(relationships[link.kind])}</small>{peer.name || 'Orien'}</span>
              </button>
            {/if}
          {/each}
        </div>
      {/if}
      {@const toggle = t(paused ? 'Return to live view' : 'Pause view')}
      <footer>
        {#if selected}
          {@const pet = selected.resident}
          <div class="hud resident" class:hint={!selected.focused} aria-live="polite">
            <div class="pet">
              <Orien seed={pet.seed} stage={pet.stage} outfit={pet.outfit} size={54} portrait/>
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
        <div class="controls">
          <div class="hud tools">
            {#if selected?.room}
              <button class="jump" onclick={() => current?.select(null)}><Orbit size={15}/>{t('Back to village')}</button>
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
          {#if world.mine}
            <button class="finder" onclick={findMine} disabled={busy}>
              <Locate size={18} strokeWidth={2.25}/>{t('Find My Orien')}
            </button>
          {/if}
        </div>
      </footer>
    {/if}
    {#if error || !world || !world.residents.length}
      <div class="hud status" role="status">
        {#if error === 'login'}
          <button class="action" onclick={signIn}>{t('Sign in to Orien Network')}</button>
        {:else if error}
          {t('Orienverse is unavailable right now.')}
          <button class="action" disabled={busy} onclick={refresh}>{t('Try again')}</button>
        {:else if !world}{t('Loading…')}
        {:else}{t('No Oriens live here yet.')}{/if}
      </div>
    {/if}
    {#if captureFailed}
      <div role="alert" class="hud status">{t('Couldn’t create the postcard. Try again.')}
        <button class="icon" aria-label={t('Close')} onclick={() => captureFailed = false}><Close size={16}/></button>
      </div>
    {/if}
  </main>
  {#if reading && world?.village}
    <Gazette village={world.village} residents={world.residents} district={world.district} {busy} {contribute}
      close={()=>reading=false}
      follow={plot=>{reading=false; current?.select({plot,home:false});}}
      locate={key=>{reading=false; current?.site(key);}}/>
  {/if}
  {#if shot}
    {@const where = shot.district === 0 ? 'Ornlandia' : t('Neighborhood') + ' ' + (shot.district + 1)}
    {@const occasion = shot.period.event ? tr(activities[shot.period.event]) : t(sky[shot.period.weather])}
    <Postcard {shot} {chat} {community} {viewer} close={() => shot = undefined}
      line={[where, t(seasons[shot.period.season]), occasion].join('   ·   ')}/>
  {/if}
</div>

<style>
  .verse { height: 100%; display: grid; grid-template-rows: 50px minmax(0,1fr); grid-template-columns: minmax(0,1fr); }
  header, h1, .hud, .jump { display: flex; align-items: center; gap: 9px; }
  header { border-bottom: 1px solid var(--stroke); padding: 0 20px 0 var(--traffic,26px); color: var(--dim); }
  h1, .location { font-size: 13px; font-weight: 540; color: var(--ink); }
  .drag { flex: 1; align-self: stretch; }
  main { position: relative; overflow: hidden; container-type: inline-size; }
  canvas { display: block; width: 100%; height: 100%; image-rendering: pixelated; touch-action: none; opacity: 0; cursor: grab; }
  canvas.visible { opacity: 1; }
  .hud { position: absolute; background: var(--panel); color: var(--ink); box-shadow: 0 3px 12px #20112333; border: 1px solid var(--stroke); border-radius: 14px; font-size: 13px; }
  .gazette { left:18px; top:69px; padding:10px 14px; font-weight:650; color:#442d2b; background:#fff0cd; }
  .gazette:hover { background:#fffae7; }
  .gazette i { width:7px; height:7px; border-radius:50%; background:#b7492b; }
  .location { left: 18px; top: 18px; padding: 10px 14px; }
  .season, .outing { display: inline-flex; align-items: center; gap: 6px; color: var(--dim); border-inline-start: 1px solid var(--stroke); padding-inline-start: 10px; }
  .outing { cursor: pointer; color: var(--ink); font: inherit; }
  .outing:hover { text-decoration: underline; }
  .description b { color: #eb6784; }
  select { background: var(--panel); color: inherit; font: inherit; cursor: pointer; border: none; }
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
  .finder, .shutter {
    display: flex; align-items: center; gap: 8px; padding: 0 15px; min-height: 44px;
    border-radius: 14px; background: #ffe881; color: #322533; border: 1px solid #402e4066;
    font-size: 13px; font-weight: 650; white-space: nowrap;
    box-shadow: inset 0 1px #fff8, 0 3px 12px #20112340;
  }
  .finder:enabled:hover { background: #fff1aa; }
  .finder:enabled:active { background: #ffd459; }
  .shutter { color: #322047; background: #d9c5ff; }
  .shutter:hover { background: #e9dbff; }
  .shutter:active { background: #c5a6ff; }
  @container (max-width: 620px) {
    .shutter { padding: 0 12px; }
    .shutter span { display: none; }
  }
  .finder:focus-visible, .shutter:focus-visible { outline: 3px solid #402e40; outline-offset: 2px; }
  .tools { padding: 4px; gap: 2px; }
  .tools button { color: var(--ink); }
  .status { top: 50%; left: 50%; transform: translate(-50%,-50%); padding: 12px 18px; }
  .resident { margin-right: auto; padding: 6px 10px; max-width: 100%; flex-wrap: wrap; pointer-events: auto; }
  .hint { pointer-events: none; }
  .pet, .owner { display: flex; align-items: center; min-width: 0; gap: 9px; }
  .pet { padding-right: 5px; }
  .owner { position: relative; border-radius: 10px; padding: 6px 12px; }
  .owner.plain { border-inline-start: 1px solid var(--stroke); border-radius: 0; padding-inline-start: 16px; }
  .identity { position: relative; display: flex; flex-direction: column; align-items: flex-start; min-width: 0; font-size: 14px; font-weight: 600; }
  .identity small { color: var(--dim); font-weight: 450; }
  .description { display: grid; gap: 3px; min-width: 0; }
  .description strong, .description span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .description span { color: var(--dim); font-size: 12px; }
  .jump { gap: 6px; padding: 8px; border-radius: 8px; white-space: nowrap; }
  .jump:hover { background: var(--stroke); }
</style>

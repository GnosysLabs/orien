<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Check from '@lucide/svelte/icons/check';
  import Lock from '@lucide/svelte/icons/lock';
  import Heart from '@lucide/svelte/icons/heart';
  import Info from '@lucide/svelte/icons/info';
  import Swords from '@lucide/svelte/icons/swords';
  import MapIcon from '@lucide/svelte/icons/map';
  import Trophy from '@lucide/svelte/icons/trophy';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Sun from '@lucide/svelte/icons/sun';
  import Moon from '@lucide/svelte/icons/moon';
  import Wind from '@lucide/svelte/icons/wind';
  import Fog from '@lucide/svelte/icons/cloud-fog';
  import Lightning from '@lucide/svelte/icons/cloud-lightning';
  import Snowflake from '@lucide/svelte/icons/snowflake';
  import Drizzle from '@lucide/svelte/icons/cloud-rain';
  import Users from '@lucide/svelte/icons/users';
  import Sunrise from '@lucide/svelte/icons/sunrise';
  import MoonStar from '@lucide/svelte/icons/moon-star';
  import Ray from '../../components/Ray.svelte';
  import Toast from '../../components/Toast.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { zone } from '../../services/pets.ts';
  import type { Action, Messenger, Result } from '../../services/messages.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Orien from '../pets/Orien.svelte';
  import type { Stage as Level } from '../pets/orien.ts';
  import Battle from './Battle.svelte';
  import Arena from './Arena.svelte';
  import { market } from '../orienverse/market.ts';
  import ClassTag from './ClassTag.svelte';
  import Stray from './Stray.svelte';
  import { tip } from './tip.ts';
  import {
    CHAPTER_COLOURS, CLASS_COLOURS, LINE, MAX_BORROWED, failure, skyName,
    type Adventure, type BattleResponse, type Card, type Chapter, type Lender, type Member, type Orien as OwnOrien,
    type Stage, type StrayLook,
  } from './battle.ts';

  // The adventure "Back Through the Checkpoints", over the Orienverse: the
  // three chapters' paths, the chosen stage's Strays, your team of three and
  // today's battle Rays. A battle opens on top of it, and an unfinished one
  // is picked up again as it opens.
  let { act, close, picture, touch = false, viewer }: {
    act: <A extends Action>(action: A) => Promise<Result<A['kind']>>; close: () => void; picture?: Messenger['picture'];
    /** On a phone: full screen, laid out for a thumb. */
    touch?: boolean;
    /** The signed-in account, so the Carnival Arena can tell which ranking row is yours. */
    viewer?: number | null;
  } = $props();
  const { t, tr, format } = display();
  let data = $state.raw<Adventure>();
  let mode = $state<'adventure' | 'arena'>('adventure');
  let arenaView = $state<Arena>();
  // The Arena's door to Orien Network; in the phone app, the one its village goes through.
  const door = market();
  let problem = $state('');
  let notice = $state('');
  let chosen = $state<{ chapter: number; stage: number }>();
  let team = $state<Member[]>([]);
  let fight = $state.raw<BattleResponse>();
  let starting = $state(false);
  /** On a phone: the chosen stage's sheet (its Strays, your team and Start) is up. */
  let detail = $state(false);
  /** How far a finger has pulled the stage's sheet down, to put it away. */
  let pulled = $state(0);
  let sheet = $state<HTMLElement>();
  /** On a phone: the stage's sheet itself, and the team seat whose choices are open in it. */
  let stageSheet = $state<HTMLElement>();
  let swapping = $state<number>();
  let disposed = false;
  const weather = { clear: Sun, wind: Wind, rain: Drizzle, fog: Fog, storm: Lightning, snow: Snowflake };
  const WAVE = [64, 38, 58, 30, 52, 26, 46, 68, 42];
  // On a phone a chapter's path snakes over rows of five stages, so each one
  // gets a thumb's room: x in a 1000-wide box, y in pixels.
  const ROW = 5, FIRST = 30, NEXT = 86;
  function bend(i: number) {
    const row = Math.floor(i / ROW), col = row % 2 ? ROW - 1 - i % ROW : i % ROW;
    return { x: 100 + col * 200, y: FIRST + row * NEXT + (i % 2 ? 12 : 0) };
  }
  const trail = (c: Chapter) => c.stages.map((_, i) => { const { x, y } = bend(i); return x + ',' + y; }).join(' ');
  const trackHeight = (c: Chapter) => FIRST + (Math.ceil(c.stages.length / ROW) - 1) * NEXT + 52;

  type Pick = (OwnOrien | Lender) & { borrowed: boolean };
  const maxBorrowed = $derived(Math.min(MAX_BORROWED, Math.max(0, 3 - (data?.oriens.length ?? 0))));
  const pool = $derived<Pick[]>(data ? [
    ...data.oriens.map(o => ({ ...o, borrowed: false })),
    ...(maxBorrowed > 0 ? data.lenders.map(l => ({ ...l, borrowed: true })) : []),
  ] : []);
  const find = (m: Member) => pool.find(p => p.id === m.id && p.borrowed === m.borrowed);
  const borrowed = $derived(team.filter(m => m.borrowed).length);
  const ownCount = $derived(team.length - borrowed);
  const missingOwn = $derived(Math.max(0, (data?.oriens.length ?? 0) - ownCount));
  const chapter = $derived(chosen && data?.chapters.find(c => c.n === chosen!.chapter));
  const stage = $derived(chosen && chapter?.stages.find(s => s.n === chosen!.stage));
  const hungry = $derived(team.map(find).filter(p => p && !p.borrowed && !p.fed) as Pick[]);
  const ready = $derived(
    !!stage?.open && team.length > 0 && team.some(m => !m.borrowed)
    && (borrowed === 0 || (borrowed <= maxBorrowed && missingOwn === 0)) && !starting,
  );

  function frontier(next: Adventure) {
    const open = next.chapters.flatMap(c => c.stages.filter(s => s.open).map(s => ({ chapter: c.n, stage: s.n, cleared: s.cleared })));
    const ahead = open.find(s => !s.cleared) ?? open.at(-1);
    return ahead && { chapter: ahead.chapter, stage: ahead.stage };
  }
  /** The last team, keeping only Oriens still there: own first, and borrowed only for slots not owned. */
  function tidy(members: Member[], next: Adventure) {
    const allow = Math.min(MAX_BORROWED, Math.max(0, 3 - next.oriens.length));
    const known = (m: Member) => m.borrowed ? allow > 0 && next.lenders.some(l => l.id === m.id) : next.oriens.some(o => o.id === m.id);
    const kept: Member[] = [];
    for (const m of members) {
      if (kept.length >= 3 || !known(m) || kept.some(k => k.id === m.id)) continue;
      if (m.borrowed && kept.filter(k => k.borrowed).length >= allow) continue;
      kept.push({ id: m.id, borrowed: m.borrowed });
    }
    const ownIn = kept.filter(m => !m.borrowed).length;
    if (!kept.some(m => !m.borrowed) || (kept.some(m => m.borrowed) && ownIn < next.oriens.length)) {
      const filled: Member[] = next.oriens.slice(0, 3).map(o => ({ id: o.id, borrowed: false }));
      for (const m of kept) {
        if (filled.length >= 3) break;
        if (m.borrowed && filled.filter(k => k.borrowed).length < allow && !filled.some(k => k.id === m.id)) filled.push(m);
      }
      return filled;
    }
    return kept.slice(0, 3);
  }

  async function load(andReveal = false) {
    problem = '';
    try {
      const next = await act({ kind: 'adventure', tz: zone() });
      if (disposed) return;
      data = next;
      if (!team.length) team = tidy(next.team, next);
      const still = chosen && next.chapters.find(c => c.n === chosen!.chapter)?.stages.find(s => s.n === chosen!.stage);
      if (!still?.open) chosen = frontier(next);
      if (next.battle && !next.battle.result) fight = next.battle;
      else if (touch && andReveal) void tick().then(reveal);
    } catch (error) {
      if (!disposed) problem = failure(error);
    }
  }

  async function start(at = chosen) {
    if (!at || starting || !data) return;
    starting = true;
    notice = '';
    try {
      const answer = await act({ kind: 'battlestart', chapter: at.chapter, stage: at.stage, team: team.map(m => ({ ...m })) });
      if (disposed) return;
      chosen = { chapter: at.chapter, stage: at.stage };
      detail = false;
      fight = answer;
    } catch (error) {
      notice = failure(error);
      fight = undefined;
    } finally { starting = false; }
  }

  function add(p: Pick) {
    if (team.length >= 3 || team.some(m => m.id === p.id)) return;
    if (p.borrowed && (maxBorrowed === 0 || missingOwn > 0 || borrowed >= maxBorrowed)) return;
    team = [...team, { id: p.id, borrowed: p.borrowed }];
  }
  function remove(index: number) {
    const gone = team[index];
    const next = team.filter((_, i) => i !== index);
    // Dropping one of your own while borrowing leaves an own slot unfilled: drop borrowed slots too.
    team = gone && !gone.borrowed && next.some(m => m.borrowed) ? next.filter(m => !m.borrowed) : next;
  }
  function move(index: number, by: number) {
    const to = index + by;
    if (to < 0 || to >= team.length) return;
    const next = [...team];
    [next[index], next[to]] = [next[to]!, next[index]!];
    team = next;
  }
  function why(p: Pick) {
    if (team.some(m => m.id === p.id)) return '';
    if (team.length >= 3) return t('Your team is full. Take an Orien out first.');
    if (p.borrowed) {
      if (maxBorrowed === 0) return t('You already have three Oriens, so you can’t borrow any.');
      if (missingOwn > 0) return t('Add all of your own Oriens before borrowing.');
      if (borrowed >= maxBorrowed) return t('You can borrow up to 2 Oriens.');
    }
    return '';
  }
  /** On a phone: why this Orien can't take that seat, or '' when it can. The rules are add()'s, with the seat given up. */
  function whyAt(index: number, p: Pick) {
    if (team.some(m => m.id === p.id)) return '';
    const rest = team.filter((_, i) => i !== index);
    if (rest.length >= 3) return t('Your team is full. Take an Orien out first.');
    if (p.borrowed) {
      const lent = rest.filter(m => m.borrowed).length;
      if (maxBorrowed === 0) return t('You already have three Oriens, so you can’t borrow any.');
      if (rest.length - lent < (data?.oriens.length ?? 0)) return t('Add all of your own Oriens before borrowing.');
      if (lent >= maxBorrowed) return t('You can borrow up to 2 Oriens.');
    }
    return '';
  }
  /** On a phone: who could take that seat. Oriens outside the team first, then teammates to trade places with. */
  const choices = (index: number) => {
    const seated = (p: Pick) => team.some(m => m.id === p.id);
    const others = pool.filter(p => !seated(p));
    return index < team.length ? [...others, ...pool.filter(p => seated(p) && p.id !== team[index]!.id)] : others;
  };
  /** On a phone: puts an Orien in that seat. One already in the team trades places with whoever sits there. */
  function seatIn(index: number, p: Pick) {
    const at = team.findIndex(m => m.id === p.id);
    if (at >= 0) {
      if (at !== index && index < team.length) {
        const next = [...team];
        [next[index], next[at]] = [next[at]!, next[index]!];
        team = next;
      }
    } else {
      if (whyAt(index, p)) return;
      const member = { id: p.id, borrowed: p.borrowed };
      team = index < team.length ? team.map((m, i) => i === index ? member : m) : [...team, member];
    }
    swapping = undefined;
  }
  /** On a phone: the team step before a battle. The stage's sheet comes up from its top, team first. */
  function openTeam() {
    swapping = undefined;
    if (stageSheet) stageSheet.scrollTop = 0;
    detail = true;
  }
  const bossLook = (s: Stage) => s.strays.find(f => f.boss)?.look as StrayLook | undefined;
  const calmed = (c: Chapter) => c.stages.filter(s => s.cleared).length;
  const cardOf = (key: string): Card | undefined => data?.cards.find(c => c.key === key);
  const traitOf = (eyes: string | null) => eyes ? data?.traits.find(trait => trait.eyes === eyes) : undefined;

  /** On a phone, brings the stage you're up to into view, clear of the top bar and the dock. */
  function reveal() {
    const node = sheet?.querySelector('.node.selected');
    if (!sheet || !node) return;
    const box = node.getBoundingClientRect(), room = 30;
    const top = sheet.querySelector('.navbar')?.getBoundingClientRect().bottom ?? 0;
    const bottom = sheet.querySelector('.dock')?.getBoundingClientRect().top ?? innerHeight;
    if (box.bottom + room > bottom) sheet.scrollTop += box.bottom + room - bottom;
    else if (box.top - room < top) sheet.scrollTop -= top - box.top + room;
  }
  function pick(c: Chapter, s: Stage) {
    chosen = { chapter: c.n, stage: s.n };
    if (touch) openTeam();
  }
  /** On a phone, the sheet's head is its handle: pulled down far enough, the sheet goes. */
  function handle(node: HTMLElement) {
    if (!touch) return;
    let grip: { id: number; y: number } | undefined;
    const grab = (event: PointerEvent) => {
      if (event.pointerType === 'mouse' || (event.target as Element).closest('button')) return;
      grip = { id: event.pointerId, y: event.clientY };
      node.setPointerCapture(event.pointerId);
    };
    const pull = (event: PointerEvent) => { if (grip?.id === event.pointerId) pulled = Math.max(0, event.clientY - grip.y); };
    const release = (event: PointerEvent) => {
      if (grip?.id !== event.pointerId) return;
      grip = undefined;
      if (pulled > 80) detail = false;
      pulled = 0;
    };
    node.addEventListener('pointerdown', grab);
    node.addEventListener('pointermove', pull);
    node.addEventListener('pointerup', release);
    node.addEventListener('pointercancel', release);
    return {
      destroy() {
        node.removeEventListener('pointerdown', grab);
        node.removeEventListener('pointermove', pull);
        node.removeEventListener('pointerup', release);
        node.removeEventListener('pointercancel', release);
      },
    };
  }
  /** The phone's back gesture: puts the stage's sheet away first. False when there's nothing here to put away. */
  export function back() {
    if (fight) return true;
    // In the Arena, a battle's result or team editor goes away first.
    if (mode === 'arena') return arenaView?.back() ?? false;
    if (!detail) return false;
    // A seat's choices close first, then the sheet.
    if (swapping !== undefined) swapping = undefined;
    else detail = false;
    return true;
  }
  function setMode(next: 'adventure' | 'arena') {
    if (mode === next) return;
    mode = next;
    if (touch && sheet) sheet.scrollTop = 0;
  }
  function modeKeys(event: KeyboardEvent) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight' && event.key !== 'Home' && event.key !== 'End') return;
    event.preventDefault();
    const next = event.key === 'Home' ? 'adventure'
      : event.key === 'End' ? 'arena'
      : mode === 'adventure' ? 'arena' : 'adventure';
    setMode(next);
    (event.currentTarget as HTMLElement)?.querySelector<HTMLButtonElement>(`#mode-tab-${next}`)?.focus();
  }
  function keys(event: KeyboardEvent) {
    if (event.key !== 'Escape' || fight || event.defaultPrevented) return;
    event.preventDefault();
    if (!back()) close();
  }
  onMount(() => {
    void load(true);
    addEventListener('keydown', keys);
    return () => { disposed = true; removeEventListener('keydown', keys); };
  });
  // A sheet put away forgets which seat was being changed.
  $effect(() => { if (!detail) swapping = undefined; });
  $effect(() => {
    if (!notice) return;
    const timer = setTimeout(() => notice = '', 6000);
    return () => clearTimeout(timer);
  });
  // Back from a battle: the map shows what it changed.
  function map() {
    fight = undefined;
    untrack(() => void load(true));
  }
</script>

{#snippet guide(place: 'within' | 'after')}
  <!-- Under the map when there's room beside it; below everything else when the map stacks. -->
  <section class="guide {place}" aria-label={t('How a battle goes')}>
    <h4>{t('How a battle goes')}</h4>
    <ul>
      <li><Users size={16}/><span>{t('Field up to three Oriens, one of them your own. The front one battles first; the others wait on the bench.')}</span></li>
      <li><Swords size={16}/><span>{t('Each turn, pick one of four moves or swap in a bench Orien. Moves have limited uses, and a Bright move beats Wild, Wild beats Tempest, Tempest beats Bright.')}</span></li>
      <li><Sunrise size={16}/><span>{t('From turn 12, Dawn wears everyone down a little more each turn, so every battle ends.')}</span></li>
      <li><MoonStar size={16}/><span>{t('Oriens never get hurt. Knocked out, they fall asleep until the battle is over.')}</span></li>
    </ul>
  </section>
{/snippet}

<!-- The Strays a stage sends out. Beside the team on a computer; under it on a phone, where the team comes first. -->
{#snippet foes(stage: Stage)}
  <section class="strays">
    <h4>{t('Stray checkpoints')}</h4>
    <div class="line">
      {#each stage.strays as foe (foe.slot)}
        <div class="foe" style:--c={CLASS_COLOURS[foe.class]}>
          <small>{t(LINE[foe.slot] ?? 'Rear')}</small>
          <Stray look={foe.look as StrayLook} size={touch ? 56 : foe.boss ? 70 : 64} label={foe.name}/>
          <span class="title-line">
            <b>{tr(foe.name)}</b>
            <span class="meta"><ClassTag of={foe.class} size={12}/><span class="hp"><Heart size={12}/>{foe.max_hp}</span></span>
          </span>
          <ul class="cards">
            {#each foe.cards as key}
              {@const card = cardOf(key)}
              {#if card}
                <li style:--k={CLASS_COLOURS[card.class]} use:tip={tr(card.effect)} tabindex="-1">
                  <span class="gem" aria-hidden="true">{card.power || '–'}</span><span>{tr(card.name)}</span>
                </li>
              {/if}
            {/each}
          </ul>
        </div>
      {/each}
    </div>
  </section>
{/snippet}

<!-- One Orien you could field: its face, where it comes from and its moves. -->
{#snippet whoOf(p: Pick)}
  {@const trait = traitOf(p.eyes)}
  <Orien seed={p.seed} stage={p.stage as Level} evo={p.evo} outfit={p.outfit} size={42} close/>
  <div class="who">
    <b>{p.name} <ClassTag of={p.class} size={12}/>{#if p.battle_level} <small class="lvl">{format('Lv. {0}', p.battle_level)}</small>{/if}{#if p.evo} <small class="form">{format('Form {0}', p.evo + 1)}</small>{/if}</b>
    <span>
      {#if 'owner' in p && p.borrowed}
        <span class="owner"><Avatar name={p.owner.name} file={p.owner.picture} look={p.owner.look} load={picture} size={16}/>{format('Borrowed from {0}', p.owner.name)}</span>
        · {t(p.via === 'crew' ? 'Crewmate' : 'District neighbour')}
      {:else}
        {t('Your Orien')}{#if !p.fed}{' · '}<em>{t('Not fed today')}</em>{/if}
      {/if}
    </span>
    <span class="kit">
      {#each p.cards as key, n}{@const card = cardOf(key)}{#if card}{n ? ' · ' : ''}<span style:--k={CLASS_COLOURS[card.class]}>{tr(card.name)}</span>{/if}{/each}
      {#if trait}<span class="trait" use:tip={tr(trait.text)}> · {tr(trait.name)}</span>{/if}
    </span>
  </div>
{/snippet}

{#snippet warnings()}
  {#each hungry as p (p.id)}
    <p class="why"><Info size={15}/>{format('{0} hasn’t eaten today, so this battle won’t earn Rays.', p.name)}</p>
  {/each}
  {#if !team.some(m => !m.borrowed)}<p class="why"><Info size={15}/>{t('Bring at least one Orien of your own.')}</p>{/if}
{/snippet}

{#snippet startButton()}
  <button class="action primary start" disabled={!ready} onclick={() => start()}>
    <Swords size={17}/>{starting ? t('Starting…') : t('Start battle')}
  </button>
{/snippet}

<!-- The two ways to battle: the adventure against Strays, and the Carnival Arena against other players. -->
<!-- The name and the line under it, for both modes at once, in one cell: only the open mode's words
     show, but the bar is always as tall as the longer of the two. So the switch beside them stays put
     when it is pressed, and nothing under it jumps up or down. -->
{#snippet names()}
  <span class:away={mode !== 'adventure'}>{t('Back Through the Checkpoints')}</span>
  <span class:away={mode !== 'arena'}>{t('Carnival Arena')}</span>
{/snippet}
{#snippet abouts()}
  <span class:away={mode !== 'adventure'}>{t('Oriens travelling back through Orien’s history keep meeting stray checkpoints: lost, a little glitchy, never evil. Beat one and it calms down.')}</span>
  <span class:away={mode !== 'arena'}>{t('Send your team against other players’ teams and climb the season ranking.')}</span>
{/snippet}

{#snippet modes()}
  <div class="mode-tabs" role="tablist" tabindex="-1" aria-label={t('Battle mode')} onkeydown={modeKeys}>
    <button id="mode-tab-adventure" role="tab" aria-selected={mode === 'adventure'} aria-controls="battle-panel-adventure" tabindex={mode === 'adventure' ? 0 : -1} class:on={mode === 'adventure'} onclick={() => setMode('adventure')}><MapIcon size={15}/>{t('Adventure')}</button>
    <button id="mode-tab-arena" role="tab" aria-selected={mode === 'arena'} aria-controls="battle-panel-arena" tabindex={mode === 'arena' ? 0 : -1} class:on={mode === 'arena'} onclick={() => setMode('arena')}><Trophy size={15}/>{t('Arena')}</button>
  </div>
{/snippet}

<section class="adventure" class:touch aria-label={mode === 'arena' ? t('Carnival Arena') : t('Back Through the Checkpoints')}>
  <div class="veil"></div>
  {#if fight && data}
    <Battle response={fight} {act} cards={data.cards} traits={data.traits} sky={data.sky}
      chapterName={data.chapters.find(c => c.n === fight!.chapter)?.name ?? ''}
      {map} again={() => start({ chapter: fight!.chapter, stage: fight!.stage })} next={at => start(at)} {starting} {touch}/>
  {:else}
    <div class="sheet" bind:this={sheet}>
      {#if touch}
        <!-- A phone's own top bar, under the status bar: back to the village, the adventure's name, and the
             Adventure/Arena switch, which stays in sight however far the page scrolls. -->
        <div class="navbar">
          <button class="icon leave" aria-label={t('Back')} onclick={close}><ChevronLeft size={26}/></button>
          <h2 class="both">{@render names()}</h2>
          {@render modes()}
        </div>
        <p class="intro both">{@render abouts()}</p>
      {:else}
        <header>
          <span class="crest"><Swords size={20}/></span>
          <div class="title">
            <h2 class="both">{@render names()}</h2>
            <p class="both">{@render abouts()}</p>
          </div>
          {@render modes()}
          <button class="icon close" aria-label={t('Close')} title={t('Close')} onclick={close}><X size={18}/></button>
        </header>
      {/if}
      {#if !data}
        <div class="empty" role="status">
          {#if problem}
            <p>{tr(problem)}</p>
            <button class="action" onclick={() => load(true)}>{t('Try again')}</button>
          {:else}{t('Loading…')}{/if}
        </div>
      {:else if mode === 'arena'}
        <div class="arena-page" id="battle-panel-arena" role="tabpanel" aria-labelledby="mode-tab-arena">
          <Arena
            bind:this={arenaView}
            viewerId={viewer}
            {touch}
            oriens={data.oriens.map(o => ({ id: o.id, name: o.name, seed: o.seed, stage: o.stage as Level, evo: o.evo, outfit: o.outfit, class: o.class, battle_level: o.battle_level }))}
            call={async (method, path, body) => {
              try {
                return await door(method, path, body);
              } catch (e) {
                if (e === 'unavailable') throw new Error(t('Carnival Arena requires the Orien Wallet app.'));
                throw e;
              }
            }}
          />
        </div>
      {:else}
        {@const rays = data.rays}
        <div class="adventure-panel" id="battle-panel-adventure" role="tabpanel" aria-labelledby="mode-tab-adventure">
        <div class="today">
          <div class="meter-row">
            <span class="caption">{t('Battle Rays today')}</span>
            <span class="figure"><Ray size={16}/>{format('{0} of {1}', rays.today, rays.cap)}</span>
            <span class="meter" aria-hidden="true"><i style:width={Math.min(100, 100 * rays.today / Math.max(1, rays.cap)) + '%'}></i></span>
          </div>
          <div class="meter-row">
            <span class="caption">{t('Daily goal')}</span>
            <span class="figure">{format('{0} of {1} wins', Math.min(rays.wins, rays.goal), rays.goal)}</span>
            <span class="pips" aria-hidden="true">{#each Array(rays.goal) as _, i}<i class:on={i < rays.wins}></i>{/each}</span>
            <span class="reward">{#if rays.goal_paid}<Check size={14}/>{t('Paid today')}{:else}<Ray size={14}/>{format('{0} Rays', rays.goal_rays)}{/if}</span>
          </div>
          {#if data.sky.boost}
            {@const Weather = data.sky.night && data.sky.weather === 'clear' ? Moon : weather[data.sky.weather]}
            <div class="boost" use:tip={t('Fighters of this class, Strays too, deal 5% more damage today.')}>
              <Weather size={16}/><span>{tr(skyName(data.sky))}:</span><ClassTag of={data.sky.boost}/><b>+5%</b>
            </div>
          {/if}
          {#if !rays.earning && rays.why}
            <p class="why"><Info size={15}/>{tr(rays.why)}</p>
          {:else if rays.owed > 0}
            <p class="why"><Info size={15}/>{format('{0} Rays are waiting: they are paid on a later day.', rays.owed)}</p>
          {/if}
        </div>
        <div class="body">
          <div class="map" role="list" aria-label={t('Chapters')}>
            {#each data.chapters as c (c.n)}
              <div class="chapter" class:locked={!c.open} style:--c={CHAPTER_COLOURS[c.n - 1] ?? '#9fb4d8'} role="listitem">
                <div class="chapter-name">
                  <small>{format('Chapter {0}', c.n)}</small>
                  <b>{tr(c.name)}</b>
                  <span>{c.open ? format('{0} of {1} calmed', calmed(c), c.stages.length) : t('Locked')}</span>
                </div>
                <div class="track" style:height={touch ? trackHeight(c) + 'px' : undefined}>
                  {#if touch}
                    <svg class="trail" viewBox="0 0 1000 {trackHeight(c)}" preserveAspectRatio="none" aria-hidden="true">
                      <polyline points={trail(c)}/>
                    </svg>
                  {:else}
                    <svg class="trail" viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true">
                      <polyline points={c.stages.slice(0, 9).map((_, i) => (30 + i * 98) + ',' + WAVE[i]).join(' ') + ' 935,50'}/>
                    </svg>
                  {/if}
                  {#each c.stages as s, i (s.n)}
                    {@const selected = chosen?.chapter === c.n && chosen.stage === s.n}
                    {@const label = format('Stage {0}', s.n) + ' · ' + tr(s.name) + ' · ' + (s.cleared ? t('Calmed') : s.open ? t('Open') : t('Locked'))}
                    {@const spot = touch ? bend(i) : undefined}
                    {#if s.boss}
                      {@const look = bossLook(s)}
                      <button class="node boss" class:cleared={s.cleared} class:open={s.open && !s.cleared} class:shut={!s.open} class:selected
                        style:left={spot ? spot.x / 10 + '%' : '93.5%'} style:top={spot ? spot.y + 'px' : '50px'} aria-label={label} aria-pressed={selected} disabled={!s.open}
                        onclick={() => pick(c, s)} use:tip={touch ? null : tr(c.boss)}>
                        {#if look}<Stray {look} size={44}/>{:else}<Swords size={18}/>{/if}
                        {#if s.open && !s.rewarded}<span class="gain"><Ray size={11}/>+{s.rays}</span>{/if}
                      </button>
                    {:else}
                      <button class="node" class:cleared={s.cleared} class:open={s.open && !s.cleared} class:shut={!s.open} class:selected
                        style:left={spot ? spot.x / 10 + '%' : (3 + (s.n - 1) * 9.8) + '%'} style:top={spot ? spot.y + 'px' : WAVE[s.n - 1] + 'px'} aria-label={label} aria-pressed={selected}
                        disabled={!s.open} onclick={() => pick(c, s)}>
                        {#if s.cleared}<Check size={touch ? 17 : 15} strokeWidth={2.6}/>{:else if !s.open}<Lock size={touch ? 14 : 12}/>{:else}{s.n}{/if}
                        {#if s.open && !s.rewarded}<span class="gain"><Ray size={11}/>+{s.rays}</span>{/if}
                      </button>
                    {/if}
                  {/each}
                </div>
              </div>
            {/each}
            <div class="key" aria-hidden="true">
              <span><i class="node cleared"></i>{t('Calmed')}</span>
              <span><i class="node open"></i>{t('Open')}</span>
              <span><i class="node shut"></i>{t('Locked')}</span>
              <span><Ray size={13}/>{t('First win pays Rays')}</span>
            </div>
            {@render guide('within')}
          </div>

          {#if touch}
            <button class="scrim" class:raised={detail} tabindex="-1" aria-label={t('Close')} onclick={() => detail = false}></button>
          {/if}
          <aside class="stage" bind:this={stageSheet} class:raised={detail} class:pulled={pulled > 0} inert={touch && !detail}
            role={touch ? 'dialog' : undefined} aria-modal={touch && detail ? 'true' : undefined} aria-label={touch && stage ? tr(stage.name) : undefined}
            style:transform={pulled ? `translateY(${pulled}px)` : undefined}>
            {#if stage && chapter}
              <div class="stage-head" style:--c={CHAPTER_COLOURS[chapter.n - 1]} use:handle>
                <small>{tr(chapter.name)} · {format('Stage {0}', stage.n)}{#if stage.boss}{' · ' + t('Boss')}{/if}</small>
                <h3>{tr(stage.name)}</h3>
                <p>
                  {#if !stage.rewarded}<Ray size={14}/>{format('First win: {0} Rays', stage.rays)}
                  {:else}<Check size={14}/>{t('Calmed. Wins here still count toward the daily goal.')}{/if}
                </p>
                {#if touch}
                  <button class="icon dismiss" aria-label={t('Close')} onclick={() => detail = false}><X size={18}/></button>
                {/if}
              </div>
              {#if !touch}{@render foes(stage)}{/if}
              <section class="team">
                <h4>{t('Your team')}</h4>
                {#if touch}
                  <!-- On a phone this is the step before every battle: who goes in, a row each, front to rear.
                       Each seat opens its own choices, so changing one never means hunting down the sheet. -->
                  {@const spare = pool.some(c => !team.some(m => m.id === c.id))}
                  {#if pool.length > 1}<p class="lead">{t('This is your team. You can change any Orien before the battle starts.')}</p>{/if}
                  <ol class="slots">
                    {#each LINE as place, i}
                      {@const member = team[i]}
                      {@const p = member && find(member)}
                      {@const open = swapping === i}
                      <li class="seat" class:filled={!!p} class:open>
                        {#if p}<Orien seed={p.seed} stage={p.stage as Level} evo={p.evo} outfit={p.outfit} size={48} portrait/>
                        {:else}<span class="hole" aria-hidden="true"></span>{/if}
                        <small>{t(place)}</small>
                        {#if p}
                          <b>{p.name} <ClassTag of={p.class} size={12}/></b>
                          <span class="lent">
                            {#if 'owner' in p && p.borrowed}{format('Borrowed from {0}', p.owner.name)}
                            {:else}{t('Your Orien')}{#if !p.fed}{' · '}<em>{t('Not fed today')}</em>{/if}{/if}
                          </span>
                        {:else}
                          <b class="vacant">{t('Empty spot')}</b>
                        {/if}
                        {#if p ? pool.length > 1 : i === team.length && spare}
                          <button class="action change" class:on={open} aria-expanded={open} onclick={() => swapping = open ? undefined : i}>
                            {open ? t('Done') : p ? t('Change') : t('Add')}
                          </button>
                        {/if}
                      </li>
                      {#if open}
                        {@const rows = choices(i)}
                        {@const blocked = rows.map(c => whyAt(i, c)).find(Boolean)}
                        <li class="choices">
                          <p class="ask">{p ? format('Choose who replaces {0}', p.name) : t('Choose who joins the team')}</p>
                          <!-- A tap can't show a disabled button's tip, so say it once here. -->
                          {#if blocked}<p class="tell"><Info size={15}/>{blocked}</p>{/if}
                          <ul class="pool">
                            {#each rows as c (c.borrowed + ':' + c.id)}
                              {@const seated = team.some(m => m.id === c.id)}
                              <li class="pick">
                                {@render whoOf(c)}
                                <button class="action" disabled={!!whyAt(i, c)} onclick={() => seatIn(i, c)}>
                                  {seated ? t('Trade places') : p ? t('Swap in') : t('Add')}
                                </button>
                              </li>
                            {/each}
                          </ul>
                          {#if p && team.length > 1}
                            <button class="action out" onclick={() => { remove(i); swapping = undefined; }}><X size={16}/>{t('Take out of the team')}</button>
                          {/if}
                        </li>
                      {/if}
                    {/each}
                  </ol>
                {:else}
                  <ol class="slots">
                    {#each LINE as place, i}
                      {@const member = team[i]}
                      {@const p = member && find(member)}
                      <li class="slot" class:filled={!!p}>
                        <small>{t(place)}</small>
                        {#if p}
                          <Orien seed={p.seed} stage={p.stage as Level} evo={p.evo} outfit={p.outfit} size={60} portrait/>
                          <b>{p.name}</b>
                          <ClassTag of={p.class} size={12}/>
                          <span class="lent">{p.borrowed && 'owner' in p ? format('Borrowed from {0}', p.owner.name) : t('Your Orien')}</span>
                          <span class="moves">
                            <button class="icon" aria-label={t('Move forward')} title={t('Move forward')} disabled={i === 0} onclick={() => move(i, -1)}><ChevronLeft size={15}/></button>
                            <button class="icon" aria-label={t('Take out of the team')} title={t('Take out of the team')} onclick={() => remove(i)}><X size={15}/></button>
                            <button class="icon" aria-label={t('Move back')} title={t('Move back')} disabled={i >= team.length - 1} onclick={() => move(i, 1)}><ChevronRight size={15}/></button>
                          </span>
                        {:else}
                          <span class="hole" aria-hidden="true"></span>
                          <span class="lent">{t('Pick an Orien below')}</span>
                        {/if}
                      </li>
                    {/each}
                  </ol>
                  <ul class="pool">
                    {#each pool as p (p.borrowed + ':' + p.id)}
                      {@const inTeam = team.some(m => m.id === p.id)}
                      {@const reason = why(p)}
                      <li class="pick" class:in={inTeam}>
                        {@render whoOf(p)}
                        {#if inTeam}
                          <span class="state"><Check size={14}/>{t('In the team')}</span>
                        {:else}
                          <button class="action" disabled={!!reason} onclick={() => add(p)} use:tip={reason}>{t('Add')}</button>
                        {/if}
                      </li>
                    {/each}
                  </ul>
                {/if}
              </section>
              {#if touch}{@render foes(stage)}{/if}
              <div class="go">
                {@render warnings()}
                {@render startButton()}
              </div>
            {/if}
          </aside>
          {@render guide('after')}
        </div>
        {#if touch && stage && chapter}
          <!-- The chosen stage and the way on, under the thumb. Both open the stage's sheet: the team step
               every battle starts from, so nobody fights without having seen who they are sending in. -->
          <div class="dock">
            <div class="dock-row">
              <button class="chosen" style:--c={CHAPTER_COLOURS[chapter.n - 1]} onclick={openTeam}
                aria-label={format('Stage {0}', stage.n) + ' · ' + tr(stage.name)} aria-expanded={detail}>
                <span class="hexagon" class:boss={stage.boss}>
                  {#if stage.boss && bossLook(stage)}<Stray look={bossLook(stage)!} size={30}/>{:else}{stage.n}{/if}
                </span>
                <b class="chosen-name">{tr(stage.name)}{#if !stage.rewarded}<span class="prize"><Ray size={12}/>+{stage.rays}</span>{/if}</b>
              </button>
              <button class="action primary start lineup" onclick={openTeam} aria-haspopup="dialog" aria-expanded={detail}>
                <span class="faces" aria-hidden="true">
                  {#each team as m (m.borrowed + ':' + m.id)}{@const p = find(m)}{#if p}<Orien seed={p.seed} stage={p.stage as Level} evo={p.evo} outfit={p.outfit} size={26} close/>{/if}{/each}
                </span>
                {t('Choose team')}<ChevronRight size={17}/>
              </button>
            </div>
          </div>
        {/if}
        </div>
      {/if}
    </div>
  {/if}
  {#if notice}
    <Toast edge="top"><p class="toast" role="alert">{tr(notice)}</p></Toast>
  {/if}
</section>

<style>
  /* Its container queries size the map and the battle. Dialogs inside are lifted to the wallet's root, so they
     still centre on the window. */
  .adventure { grid-row: 2; grid-column: 1; position: relative; z-index: 4; min-height: 0; margin-left: var(--inset, 0px);
    display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); container: adventure / inline-size; }
  /* The village stays just behind, softened. The blur sits on its own layer,
     so dialogs inside still centre on the window. */
  /* (the plain colour first: iOS 16.0 and 16.1 have no color-mix() and would leave this see-through) */
  .veil { position: absolute; inset: 0; background: var(--background); background: color-mix(in srgb, var(--background) 76%, transparent);
    -webkit-backdrop-filter: blur(9px) saturate(1.05); backdrop-filter: blur(9px) saturate(1.05); }
  .sheet { --gutter: clamp(18px, 2.4vw, 34px); position: relative; min-height: 0; display: grid; grid-template-rows: auto auto minmax(0, 1fr);
    overflow: hidden; }
  header { display: flex; align-items: flex-start; gap: 14px; padding: 18px var(--gutter) 16px; border-bottom: 1px solid var(--stroke); }
  .crest { flex: none; width: 38px; height: 38px; display: grid; place-items: center; border-radius: 11px; color: #1f2a52;
    background: linear-gradient(150deg, #e6eeff, #b9c9ff); }
  .title { flex: 1; min-width: 0; display: grid; gap: 4px; }
  .both { display: grid; }
  .both > span { grid-area: 1 / 1; min-width: 0; }
  .both > .away { visibility: hidden; }
  h2 { font-size: 21px; line-height: 1.2; font-weight: 680; letter-spacing: -.028em; }
  .title p { color: var(--dim); font-size: 13.5px; line-height: 1.45; max-width: 78ch; }
  .close { flex: none; width: 34px; height: 34px; border-radius: 50%; background: var(--surface); }
  .empty { display: grid; place-content: center; justify-items: center; gap: 12px; padding: 40px; color: var(--dim); text-align: center; }

  .today { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 26px; padding: 12px var(--gutter); border-bottom: 1px solid var(--stroke); font-size: 13px; }
  .meter-row { display: flex; align-items: center; gap: 9px; }
  .caption { color: var(--dim); }
  .figure { display: inline-flex; align-items: center; gap: 5px; font-weight: 640; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .meter { width: 92px; height: 6px; border-radius: 9px; background: color-mix(in srgb, var(--ink) 10%, transparent); overflow: hidden; }
  .meter i { display: block; height: 100%; border-radius: 9px; background: linear-gradient(90deg, #ffd98a, #ffb35c); }
  .pips { display: inline-flex; gap: 4px; }
  .pips i { width: 9px; height: 9px; transform: rotate(45deg); border-radius: 2px; border: 1.5px solid color-mix(in srgb, #ffcf6a 60%, var(--stroke)); }
  .pips i.on { background: #ffcf6a; border-color: #ffcf6a; }
  .reward { display: inline-flex; align-items: center; gap: 4px; color: var(--dim); white-space: nowrap; }
  .boost { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
  .boost b { font-weight: 680; }
  .why { display: flex; align-items: flex-start; gap: 7px; color: color-mix(in srgb, #ffb35c 70%, var(--ink)); font-size: 13px; line-height: 1.4; }
  .why :global(svg) { margin-top: 1px; }
  .today .why { flex-basis: 100%; }

  /* The map and stage keep their own room; the Carnival Arena follows under them and the page scrolls to it. */
  .body { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(360px, 1fr); grid-template-rows: minmax(480px, 1fr) auto; min-height: 0; overflow-y: auto; }
  .map { --gutter-inner: var(--gutter); overflow-y: auto; padding: 0 var(--gutter) 18px; min-height: 0; }
  .chapter { display: grid; grid-template-columns: minmax(150px, 190px) minmax(0, 1fr); align-items: center; gap: 18px;
    margin-inline: calc(var(--gutter) * -1); padding: 16px var(--gutter); border-bottom: 1px solid var(--stroke); }
  .chapter-name { display: grid; gap: 2px; border-inline-start: 3px solid var(--c); padding-inline-start: 12px; }
  .chapter-name small { color: color-mix(in srgb, var(--c) 75%, var(--ink)); font-size: 12px; font-weight: 600; }
  .chapter-name b { font-size: 15.5px; font-weight: 650; letter-spacing: -.015em; line-height: 1.25; }
  .chapter-name span { color: var(--dim); font-size: 12.5px; }
  .locked .chapter-name b { color: var(--dim); }
  .track { position: relative; height: 100px; min-width: 300px; }
  .trail { position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; }
  .trail polyline { fill: none; stroke: color-mix(in srgb, var(--c) 45%, var(--stroke)); stroke-width: 2; stroke-dasharray: 3 5; vector-effect: non-scaling-stroke; }
  .locked .trail polyline { stroke: var(--stroke); }
  .node { position: absolute; width: 32px; height: 32px; margin: -16px 0 0 -16px; display: grid; place-items: center; font-size: 12.5px; font-weight: 720;
    font-style: normal; clip-path: polygon(50% 0, 93% 25%, 93% 75%, 50% 100%, 7% 75%, 7% 25%); transition: transform .14s ease; }
  .node.cleared { background: linear-gradient(160deg, #ffffff66, transparent 60%), var(--c, #a6ead6); color: #15121e; }
  .node.open { background: var(--c, #ffcf6a); color: #15121e; animation: ping 2.2s ease-out infinite; }
  .node.shut { background: color-mix(in srgb, var(--ink) 9%, transparent); color: var(--dim); }
  .node:enabled:hover { transform: scale(1.12); }
  .node.selected { transform: scale(1.22); filter: drop-shadow(0 0 6px color-mix(in srgb, var(--c) 80%, transparent)); }
  .node.selected:not(.boss) { outline: none; background: #fff; color: #15121e; }
  .node.boss { width: 58px; height: 58px; margin: -29px 0 0 -29px; clip-path: none; border-radius: 50%; background: none; animation: none;
    border: 2px solid color-mix(in srgb, var(--c) 60%, transparent); }
  .node.boss.cleared { background: color-mix(in srgb, var(--c) 18%, transparent); }
  .node.boss.shut { border-style: dashed; border-color: var(--stroke); filter: grayscale(.8) opacity(.6); }
  .node.boss.selected { border-color: #fff; background: color-mix(in srgb, var(--c) 22%, transparent); }
  .gain { position: absolute; top: 100%; left: 50%; transform: translate(-50%, 3px); display: inline-flex; align-items: center; gap: 2px;
    font-size: 11px; font-weight: 650; color: var(--ink); white-space: nowrap; }
  .node:not(.boss) .gain { top: auto; bottom: -19px; transform: translateX(-50%); }
  .node:not(.boss) { overflow: visible; }
  /* A hexagon clip would cut the label under a node: draw the hexagon on a layer behind instead. */
  .node:not(.boss) { clip-path: none; background: none !important; isolation: isolate; }
  .node:not(.boss)::before { content: ''; position: absolute; inset: 0; z-index: -1; clip-path: polygon(50% 0, 93% 25%, 93% 75%, 50% 100%, 7% 75%, 7% 25%); background: inherit; }
  .node.cleared:not(.boss)::before { background: linear-gradient(160deg, #ffffff66, transparent 60%), var(--c, #a6ead6); }
  .node.open:not(.boss)::before { background: var(--c, #ffcf6a); }
  .node.shut:not(.boss)::before { background: color-mix(in srgb, var(--ink) 10%, transparent); }
  .node.selected:not(.boss)::before { background: #fff; }
  @keyframes ping { 0% { filter: drop-shadow(0 0 0 color-mix(in srgb, var(--c) 90%, transparent)); } 70%, 100% { filter: drop-shadow(0 0 9px transparent); } }
  .key { display: flex; flex-wrap: wrap; gap: 8px 18px; padding-top: 14px; font-size: 12.5px; color: var(--dim); }
  .key span { display: inline-flex; align-items: center; gap: 7px; }
  .key .node { position: relative; width: 14px; height: 14px; margin: 0; animation: none; }
  .guide { margin: 18px calc(var(--gutter) * -1) 0; padding: 16px var(--gutter) 4px; border-top: 1px solid var(--stroke); }
  .guide ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 12px 28px; }
  .guide li { display: flex; align-items: flex-start; gap: 10px; font-size: 13px; line-height: 1.45; color: color-mix(in srgb, var(--ink) 82%, var(--dim)); }
  .guide li :global(svg) { flex: none; margin-top: 2px; color: var(--dim); }
  .guide.after { display: none; margin: 0; padding: 16px var(--gutter) 26px; }

  .stage { border-inline-start: 1px solid var(--stroke); overflow-y: auto; min-height: 0; display: flex; flex-direction: column; }
  .stage > * { padding-inline: var(--gutter); }
  .stage-head { padding-top: 16px; padding-bottom: 14px; border-bottom: 1px solid var(--stroke); display: grid; gap: 4px; }
  .stage-head small { color: color-mix(in srgb, var(--c) 72%, var(--ink)); font-size: 12px; font-weight: 600; }
  h3 { font-size: 19px; font-weight: 660; letter-spacing: -.022em; }
  .stage-head p { display: flex; align-items: center; gap: 6px; color: var(--dim); font-size: 13px; }
  h4 { font-size: 12.5px; font-weight: 600; color: var(--dim); margin: 0 0 10px; }
  .strays { padding-top: 14px; padding-bottom: 16px; border-bottom: 1px solid var(--stroke); }
  .line { display: grid; grid-template-columns: repeat(auto-fit, minmax(104px, 1fr)); gap: 14px 10px; }
  .foe { display: flex; flex-direction: column; align-items: center; gap: 3px; text-align: center; min-width: 0; }
  .foe small, .slot small { font-size: 11.5px; color: var(--dim); }
  .title-line { display: contents; }
  .foe b { font-size: 13.5px; font-weight: 640; line-height: 1.2; }
  .meta { display: flex; flex-wrap: wrap; justify-content: center; gap: 3px 8px; font-size: 12px; }
  .hp { display: inline-flex; align-items: center; gap: 3px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .cards { list-style: none; margin: 4px 0 0; padding: 0; display: grid; gap: 3px; width: 100%; }
  .cards li { display: flex; align-items: center; gap: 6px; padding: 3px 6px; border-radius: 7px; font-size: 12px; text-align: start;
    background: color-mix(in srgb, var(--k) 10%, transparent); border-inline-start: 2px solid var(--k); cursor: default; }
  .gem { flex: none; min-width: 26px; height: 16px; padding: 0 2px; display: grid; place-items: center; font-size: 10.5px; font-weight: 750; color: #14100a; background: var(--k);
    clip-path: polygon(50% 0, 100% 28%, 100% 72%, 50% 100%, 0 72%, 0 28%); }
  .team { padding-top: 14px; padding-bottom: 6px; }
  .slots { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
  .slot { display: flex; flex-direction: column; align-items: center; gap: 3px; text-align: center; padding: 4px 2px; min-width: 0; }
  .slot b { font-size: 13.5px; font-weight: 640; }
  .hole { width: 60px; height: 60px; border-radius: 50%; border: 1px dashed var(--stroke); margin: 2px 0; }
  .lent { font-size: 11.5px; color: var(--dim); line-height: 1.3; }
  .moves { display: flex; gap: 2px; margin-top: auto; padding-top: 2px; }
  .moves .icon { min-width: 28px; min-height: 28px; padding: 0; border-radius: 8px; }
  .pool { list-style: none; margin: 12px 0 0; padding: 0; }
  .pick { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 10px; padding: 9px var(--gutter);
    margin-inline: calc(var(--gutter) * -1); border-top: 1px solid var(--stroke); }
  .who { display: grid; gap: 2px; min-width: 0; font-size: 12px; color: var(--dim); }
  .who b { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; font-size: 13.5px; font-weight: 640; color: var(--ink); }
  .who .lvl, .who .form { font-size: 11px; font-weight: 640; padding: 1px 6px; border-radius: 999px; background: var(--surface); border: 1px solid var(--stroke); color: var(--dim); font-variant-numeric: tabular-nums; }
  .who .form { color: var(--ink); border-color: color-mix(in srgb, #ffcf6a 55%, var(--stroke)); background: color-mix(in srgb, #ffcf6a 14%, transparent); }
  /* Adventure or Arena: the chosen one is solid gold, so the switch reads at a glance. */
  .mode-tabs { display: inline-flex; gap: 3px; padding: 3px; border-radius: 999px; border: 1px solid var(--stroke); flex: none; margin: -2px 6px 0 0; align-self: flex-start; }
  .mode-tabs button { display: inline-flex; align-items: center; justify-content: center; gap: 6px; min-height: 34px; padding: 0 15px; border-radius: 999px;
    font-size: 13.5px; font-weight: 650; color: var(--ink); background: none; border: 0; cursor: pointer; }
  .mode-tabs button:hover:not(.on) { background: color-mix(in srgb, #ffcf6a 14%, transparent); }
  .mode-tabs button.on { background: #ffcf6a; color: #2a1d00; }
  /* On a phone the switch is the top bar's second row (the bar's own left padding is 4px, for the chevron). */
  .touch .mode-tabs { flex: 1 1 100%; min-width: 0; display: grid; grid-template-columns: 1fr 1fr; margin: 0 0 10px calc(var(--gutter) - 4px); }
  .touch .mode-tabs button { min-height: 44px; font-size: 14.5px; }
  /* The arena fills the sheet under the header, on the same glass, and scrolls inside it like the adventure's body. */
  .adventure-panel { display: grid; grid-template-rows: auto minmax(0, 1fr); grid-row: 2 / -1; min-height: 0; }
  .arena-page { grid-row: 2 / -1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; width: 100%; }
  .touch .adventure-panel { display: flex; flex-direction: column; flex: 1 0 auto; }
  .touch .arena-page { overflow: visible; }
  .who em { font-style: normal; color: color-mix(in srgb, #ffb35c 70%, var(--ink)); }
  .owner { display: inline-flex; align-items: center; gap: 5px; vertical-align: middle; }
  .kit span[style] { color: color-mix(in srgb, var(--k) 70%, var(--ink)); }
  .trait { text-decoration: none; cursor: default; }
  .state { display: inline-flex; align-items: center; gap: 4px; font-size: 12px; color: var(--dim); white-space: nowrap; }
  .pick .action { white-space: nowrap; }
  .go { margin-top: auto; padding-top: 12px; padding-bottom: 18px; display: grid; gap: 8px; position: sticky; bottom: 0;
    background: linear-gradient(transparent, var(--panel) 18px); }
  .start { min-height: 44px; border-radius: 12px; font-size: 14.5px; font-weight: 620; background: var(--ink); color: var(--background); border-color: transparent; }
  .start:enabled:hover { background: var(--accent); }
  .start:disabled { opacity: .4; }
  .toast { padding: 10px 16px; border-radius: 12px; background: var(--rail); color: var(--ink); border: 1px solid var(--stroke); box-shadow: 0 10px 30px #0005; font-size: 13px; }

  @container adventure (max-width: 900px) {
    /* One scrolling column. A grid here would squeeze the map to fit the window. */
    .sheet { display: block; overflow-y: auto; overscroll-behavior: contain; }
    .adventure-panel { display: block; }
    .body { grid-template-columns: minmax(0, 1fr); grid-template-rows: none; overflow: visible; }
    .map, .stage { overflow: visible; }
    .stage { border-inline-start: 0; border-top: 1px solid var(--stroke); }
    .guide.within { display: none; }
    .guide.after { display: block; }
  }
  @container adventure (max-width: 560px) {
    .chapter { grid-template-columns: minmax(0, 1fr); gap: 8px; }
    .track { min-width: 0; height: 96px; }
    .node { width: 28px; height: 28px; margin: -14px 0 0 -14px; font-size: 11.5px; }
    .node.boss { width: 48px; height: 48px; margin: -24px 0 0 -24px; }
    .node.boss :global(.stray-art) { width: 38px !important; height: 38px !important; }
    .today { gap: 8px 18px; }
    .title p { font-size: 13px; }
    h2 { font-size: 18px; }
  }
  /* ---- On a phone: the whole screen, laid out for a thumb ---- */
  /* One scroller under the phone's own top bar, with the chosen stage and Start docked under the thumb. The
     stage's Strays and your team come up in a sheet over the map. Lines run edge to edge; words keep the gutter. */
  .touch { position: fixed; inset: 0; z-index: 4; margin: 0; }
  .touch .veil { background: color-mix(in srgb, var(--background) 84%, transparent); }
  /* A battle takes the same screen, kept clear of the notch and the home bar here, once: inside, the safe areas are 0. */
  .touch .sheet { --gutter: 18px; height: 100%; display: flex; flex-direction: column; overflow: hidden auto; overscroll-behavior: contain; }
  .touch .sheet > * { flex-shrink: 0; }
  .navbar { position: sticky; top: 0; z-index: 2; display: flex; flex-wrap: wrap; align-items: center; gap: 2px; min-height: calc(var(--safe-top, 0px) + 52px);
    padding: var(--safe-top, 0px) var(--gutter) 0 4px; border-bottom: 1px solid var(--stroke);
    background: var(--background); background: color-mix(in srgb, var(--background) 92%, transparent);
    -webkit-backdrop-filter: blur(20px) saturate(1.3); backdrop-filter: blur(20px) saturate(1.3); }
  .navbar h2 { flex: 1; min-width: 0; min-height: 52px; display: flex; align-items: center; padding: 9px 0; font-size: 17px; line-height: 1.25; font-weight: 640; letter-spacing: -.024em; }
  .navbar h2.both { display: grid; align-content: center; }
  .leave { flex: none; color: var(--ink); }
  .intro { padding: 14px var(--gutter) 14px; color: var(--dim); font-size: 14px; line-height: 1.45; }
  .touch .empty { flex: 1; min-height: 50vh; padding: 32px var(--gutter); }

  .touch .today { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); align-items: stretch; gap: 0; margin: 0; padding: 0; border-top: 1px solid var(--stroke);
    font-size: 13.5px; font-weight: inherit; color: inherit; }
  .touch .meter-row { display: flex; flex-wrap: wrap; align-content: flex-start; align-items: center; gap: 6px 10px; min-width: 0; padding: 12px var(--gutter) 14px; }
  .touch .meter-row + .meter-row { border-inline-start: 1px solid var(--stroke); }
  .touch .caption, .touch .figure { flex-basis: 100%; }
  .touch .figure { font-size: 16px; }
  .touch .meter { flex: 1; width: auto; min-width: 48px; }
  .touch .reward { white-space: normal; }
  .touch .boost, .touch .today .why { grid-column: 1 / -1; padding: 11px var(--gutter); border-top: 1px solid var(--stroke); }
  .touch .boost { flex-wrap: wrap; white-space: normal; }
  .touch .why { font-size: 13.5px; }

  .touch .map { padding: 0 var(--gutter) 6px; }
  .touch .chapter { grid-template-columns: minmax(0, 1fr); gap: 4px; padding: 14px var(--gutter) 4px; }
  .touch .chapter-name { grid-template-columns: minmax(0, 1fr) auto; align-items: baseline; gap: 2px 12px; }
  .touch .chapter-name small { grid-area: 1 / 1; font-size: 12.5px; }
  .touch .chapter-name span { grid-area: 1 / 2; text-align: end; font-size: 12.5px; }
  .touch .chapter-name b { grid-column: 1 / -1; font-size: 17px; }
  .touch .track { min-width: 0; }
  .touch .track .node { width: 44px; height: 44px; margin: -22px 0 0 -22px; font-size: 15px; }
  .touch .track .node.boss { width: 56px; height: 56px; margin: -28px 0 0 -28px; }
  .touch .node.boss :global(.stray-art) { width: 46px !important; height: 46px !important; }
  /* A tap leaves :hover on; only the chosen stage stands out. */
  .touch .node:enabled:hover:not(.selected) { transform: none; }
  .touch .node.selected { transform: scale(1.1); }
  .touch .gain { font-size: 12px; }
  .touch .node:not(.boss) .gain { bottom: -21px; }
  .touch .key { gap: 10px 18px; padding-top: 12px; font-size: 13px; }
  .touch .guide.after { padding: 16px var(--gutter) 22px; }
  .touch .guide li { font-size: 13.5px; }

  .scrim { position: fixed; inset: 0; z-index: 5; background: #0009; opacity: 0; visibility: hidden; cursor: default; touch-action: none;
    transition: opacity .25s ease, visibility 0s .25s; }
  .scrim.raised { opacity: 1; visibility: visible; transition: opacity .25s ease; }
  .touch .stage { position: fixed; inset: auto 0 0; z-index: 6; max-height: calc(100% - var(--safe-top, 0px) - 60px); overflow: hidden auto; overscroll-behavior: contain;
    border: 0; border-top: 1px solid var(--stroke); border-radius: 20px 20px 0 0; background: var(--panel); box-shadow: 0 -18px 50px #0006;
    transform: translateY(105%); visibility: hidden; transition: transform .3s cubic-bezier(.2, .8, .2, 1), visibility 0s .3s; }
  .touch .stage.raised { transform: none; visibility: visible; transition: transform .3s cubic-bezier(.2, .8, .2, 1); }
  .touch .stage.pulled { transition: none; }
  /* Its head holds the sheet: pulled down, the sheet goes. */
  .touch .stage-head { position: sticky; top: 0; z-index: 1; grid-template-columns: minmax(0, 1fr) auto; gap: 3px 6px; padding-top: 20px;
    padding-inline-end: 6px; background: var(--panel); touch-action: none; }
  .touch .stage-head::before { content: ''; position: absolute; top: 7px; left: 50%; width: 36px; height: 5px; border-radius: 3px;
    transform: translateX(-50%); background: color-mix(in srgb, var(--ink) 22%, transparent); }
  .touch .stage-head > :not(.dismiss) { grid-column: 1; }
  .touch .stage-head p { align-items: flex-start; font-size: 13.5px; line-height: 1.4; }
  .touch .stage-head p :global(svg) { flex: none; margin-top: 2px; }
  .dismiss { grid-area: 1 / 2 / span 3; align-self: start; margin-top: -8px; border-radius: 50%; color: var(--ink); }
  .touch h4 { font-size: 13px; margin-bottom: 8px; }

  .touch .strays { padding-top: 14px; padding-bottom: 6px; }
  .touch .line { display: block; }
  .touch .foe { display: grid; grid-template-columns: 60px minmax(0, 1fr); grid-template-areas: 'art place' 'art name' 'art cards';
    align-items: center; justify-items: start; gap: 3px 14px; text-align: start;
    margin-inline: calc(var(--gutter) * -1); padding: 12px var(--gutter); border-top: 1px solid var(--stroke); }
  .touch .foe > small { grid-area: place; font-size: 12px; }
  .touch .foe > :global(.stray-art) { grid-area: art; justify-self: center; }
  .touch .title-line { grid-area: name; display: flex; flex-wrap: wrap; align-items: center; gap: 2px 12px; }
  .touch .foe b { font-size: 15px; }
  .touch .meta { gap: 3px 10px; font-size: 12.5px; }
  .touch .cards { grid-area: cards; display: flex; flex-wrap: wrap; gap: 5px; width: auto; margin-top: 4px; }
  .touch .cards li { padding: 4px 9px 4px 5px; font-size: 12.5px; }

  .touch .team { padding-top: 16px; padding-bottom: 10px; }
  .touch .slots { display: block; }
  .lead { margin: 0 0 12px; color: color-mix(in srgb, var(--ink) 86%, var(--dim)); font-size: 14px; line-height: 1.4; }
  /* A seat's Change button sits beside the place and name; where the Orien comes from runs on under them. */
  .seat { display: grid; grid-template-columns: 52px minmax(0, 1fr) auto; grid-template-areas: 'art place act' 'art name act' 'art lent act';
    align-items: center; gap: 1px 12px; min-height: 68px;
    margin-inline: calc(var(--gutter) * -1); padding: 8px var(--gutter) 9px; border-top: 1px solid var(--stroke); }
  .seat.open { background: color-mix(in srgb, #ffcf6a 9%, transparent); }
  .seat > :global(.creature), .seat > .hole { grid-area: art; justify-self: center; }
  .seat small { grid-area: place; align-self: end; font-size: 13px; color: var(--dim); }
  .seat b { grid-area: name; align-self: start; display: flex; flex-wrap: wrap; align-items: center; gap: 2px 8px; font-size: 15px; font-weight: 640; }
  .seat .vacant { grid-row: 2 / span 2; color: var(--dim); font-weight: 560; }
  .seat .lent { grid-area: lent; font-size: 13px; }
  .seat .lent em { font-style: normal; color: color-mix(in srgb, #ffb35c 70%, var(--ink)); }
  .seat .hole { width: 46px; height: 46px; margin: 0; border-color: color-mix(in srgb, var(--ink) 34%, transparent); }
  .seat .change { grid-area: act; min-width: 86px; min-height: 44px; padding: 0 16px; border-radius: 12px; font-size: 14px; font-weight: 600;
    color: var(--ink); background: none; border: 1px solid color-mix(in srgb, var(--ink) 30%, transparent); }
  /* An empty spot asks to be filled; an open seat's button closes it again. */
  .seat:not(.filled) .change, .seat .change.on { color: #2a1d00; background: #ffcf6a; border-color: transparent; }
  /* The seat's choices open right under it, tied to it by the same gold. */
  .choices { margin-inline: calc(var(--gutter) * -1); padding: 12px var(--gutter) 10px; border-inline-start: 3px solid #ffcf6a;
    background: color-mix(in srgb, #ffcf6a 5%, transparent); }
  .ask { font-size: 14.5px; font-weight: 640; letter-spacing: -.01em; }
  .choices .tell { padding-top: 6px; }
  .touch .choices .pool { margin-top: 8px; }
  .choices .pick { padding-inline-start: calc(var(--gutter) - 3px); }
  .touch .choices .pick .action { color: var(--ink); background: none; border: 1px solid color-mix(in srgb, var(--ink) 30%, transparent); }
  .touch .choices .pick .action:disabled { opacity: .4; }
  .out { display: flex; align-items: center; justify-content: center; gap: 7px; width: 100%; min-height: 44px; margin-top: 2px; padding: 0 16px;
    border-radius: 12px; font-size: 14px; font-weight: 560; color: var(--ink); background: none;
    border: 1px solid color-mix(in srgb, var(--ink) 22%, transparent); }
  .tell { display: flex; align-items: flex-start; gap: 7px; padding-top: 12px; color: var(--dim); font-size: 13.5px; line-height: 1.4; }
  .tell :global(svg) { flex: none; margin-top: 1px; }
  .touch .pool { margin-top: 16px; }
  /* Add sits beside the name; who lent it and its cards run on to the edge under it. */
  .touch .pick { grid-template-columns: 44px minmax(0, 1fr) auto; grid-template-areas: 'art name act' 'art info info' 'art kit kit';
    gap: 2px 12px; padding-block: 10px 12px; }
  .touch .pick > :global(.creature) { grid-area: art; align-self: start; margin-top: 2px; }
  .touch .who { display: contents; font-size: 12.5px; }
  .touch .who > b { grid-area: name; font-size: 15px; }
  .touch .who > span:not(.kit) { grid-area: info; }
  .touch .who > .kit { grid-area: kit; }
  .touch .pick > .action, .touch .pick > .state { grid-area: act; }
  .touch .kit span[style] { white-space: nowrap; }
  .touch .pick .action { min-height: 44px; padding: 0 16px; border-radius: 12px; font-size: 14px; font-weight: 560; }
  .touch .state { font-size: 13px; }
  .touch .go { margin-top: 0; padding-top: 12px; padding-bottom: calc(12px + var(--safe-bottom, 0px)); border-top: 1px solid var(--stroke); background: var(--panel); }
  /* Over the old app's .primary, which would add its own height and glow. */
  .touch .start { width: 100%; height: auto; min-height: 50px; border-radius: 14px; font-size: 16px; box-shadow: none; }
  .touch .start:enabled:hover { background: var(--ink); }

  .dock { position: sticky; bottom: 0; z-index: 2; margin-top: auto; display: grid; gap: 8px; padding: 10px var(--gutter) calc(10px + var(--safe-bottom, 0px));
    border-top: 1px solid var(--stroke); background: var(--background); background: color-mix(in srgb, var(--background) 92%, transparent);
    -webkit-backdrop-filter: blur(20px) saturate(1.3); backdrop-filter: blur(20px) saturate(1.3); }
  .dock-row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; }
  .chosen { flex: 999 1 120px; min-width: 0; min-height: 50px; display: flex; align-items: center; gap: 10px; text-align: start; color: var(--ink); }
  .hexagon { flex: none; width: 40px; height: 40px; display: grid; place-items: center; font-size: 15px; font-weight: 720; color: #15121e;
    background: var(--c); clip-path: polygon(50% 0, 93% 25%, 93% 75%, 50% 100%, 7% 75%, 7% 25%); }
  .hexagon.boss { clip-path: none; border-radius: 50%; background: color-mix(in srgb, var(--c) 20%, transparent); border: 2px solid color-mix(in srgb, var(--c) 60%, transparent); }
  .chosen-name { flex: 1; min-width: 0; font-size: 15.5px; font-weight: 650; line-height: 1.3; letter-spacing: -.012em; }
  .prize { display: inline-flex; align-items: center; gap: 2px; margin-inline-start: 8px; font-size: 12.5px; font-weight: 650; color: var(--dim);
    white-space: nowrap; vertical-align: 1px; }
  .dock .start { flex: 1 0 auto; width: auto; max-width: 100%; padding: 0 16px; font-size: 15.5px; }
  /* The way on shows who is going in: the team's faces, then where the button leads. */
  .dock .lineup { display: inline-flex; align-items: center; justify-content: center; gap: 8px; padding: 0 10px 0 9px; }
  .faces { display: inline-flex; flex: none; }
  .faces :global(.creature) { border-radius: 50%; overflow: hidden; background: color-mix(in srgb, var(--background) 88%, var(--ink));
    box-shadow: 0 0 0 2px var(--ink); }
  .faces :global(.creature + .creature) { margin-inline-start: -7px; }
  @media (prefers-reduced-motion: reduce) {
    .node, .node.open { animation: none; transition: none; }
    .scrim, .touch .stage { transition: none; }
  }
</style>

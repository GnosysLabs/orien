<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Check from '@lucide/svelte/icons/check';
  import Lock from '@lucide/svelte/icons/lock';
  import Heart from '@lucide/svelte/icons/heart';
  import Info from '@lucide/svelte/icons/info';
  import Swords from '@lucide/svelte/icons/swords';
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
  import Layers from '@lucide/svelte/icons/layers';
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
  let { act, close, picture, touch = false }: {
    act: <A extends Action>(action: A) => Promise<Result<A['kind']>>; close: () => void; picture?: Messenger['picture'];
    /** On a phone: full screen, laid out for a thumb. */
    touch?: boolean;
  } = $props();
  const { t, tr, format } = display();
  let data = $state.raw<Adventure>();
  let problem = $state('');
  let notice = $state('');
  let chosen = $state<{ chapter: number; stage: number }>();
  let team = $state<Member[]>([]);
  let fight = $state.raw<BattleResponse>();
  let starting = $state(false);
  let disposed = false;
  const weather = { clear: Sun, wind: Wind, rain: Drizzle, fog: Fog, storm: Lightning, snow: Snowflake };
  const WAVE = [64, 38, 58, 30, 52, 26, 46, 68, 42];

  type Pick = (OwnOrien | Lender) & { borrowed: boolean };
  const pool = $derived<Pick[]>(data ? [
    ...data.oriens.map(o => ({ ...o, borrowed: false })),
    ...data.lenders.map(l => ({ ...l, borrowed: true })),
  ] : []);
  const find = (m: Member) => pool.find(p => p.id === m.id && p.borrowed === m.borrowed);
  const borrowed = $derived(team.filter(m => m.borrowed).length);
  const chapter = $derived(chosen && data?.chapters.find(c => c.n === chosen!.chapter));
  const stage = $derived(chosen && chapter?.stages.find(s => s.n === chosen!.stage));
  const hungry = $derived(team.map(find).filter(p => p && !p.borrowed && !p.fed) as Pick[]);
  const ready = $derived(!!stage?.open && team.length > 0 && team.some(m => !m.borrowed) && !starting);

  function frontier(next: Adventure) {
    const open = next.chapters.flatMap(c => c.stages.filter(s => s.open).map(s => ({ chapter: c.n, stage: s.n, cleared: s.cleared })));
    const ahead = open.find(s => !s.cleared) ?? open.at(-1);
    return ahead && { chapter: ahead.chapter, stage: ahead.stage };
  }
  /** The last team, keeping only Oriens still there: at most 3, at most 2 borrowed. */
  function tidy(members: Member[], next: Adventure) {
    const known = (m: Member) => m.borrowed ? next.lenders.some(l => l.id === m.id) : next.oriens.some(o => o.id === m.id);
    const kept: Member[] = [];
    for (const m of members) {
      if (kept.length >= 3 || !known(m) || kept.some(k => k.id === m.id)) continue;
      if (m.borrowed && kept.filter(k => k.borrowed).length >= MAX_BORROWED) continue;
      kept.push({ id: m.id, borrowed: m.borrowed });
    }
    if (!kept.some(m => !m.borrowed) && next.oriens[0]) kept.unshift({ id: next.oriens[0].id, borrowed: false });
    return kept.slice(0, 3);
  }

  async function load() {
    problem = '';
    try {
      const next = await act({ kind: 'adventure', tz: zone() });
      if (disposed) return;
      data = next;
      if (!team.length) team = tidy(next.team, next);
      const still = chosen && next.chapters.find(c => c.n === chosen!.chapter)?.stages.find(s => s.n === chosen!.stage);
      if (!still?.open) chosen = frontier(next);
      if (next.battle && !next.battle.result) fight = next.battle;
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
      fight = answer;
    } catch (error) {
      notice = failure(error);
      fight = undefined;
    } finally { starting = false; }
  }

  function add(p: Pick) {
    if (team.length >= 3 || team.some(m => m.id === p.id) || (p.borrowed && borrowed >= MAX_BORROWED)) return;
    team = [...team, { id: p.id, borrowed: p.borrowed }];
  }
  function remove(index: number) { team = team.filter((_, i) => i !== index); }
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
    if (p.borrowed && borrowed >= MAX_BORROWED) return t('You can borrow up to 2 Oriens.');
    return '';
  }
  const bossLook = (s: Stage) => s.strays.find(f => f.boss)?.look as StrayLook | undefined;
  const calmed = (c: Chapter) => c.stages.filter(s => s.cleared).length;
  const cardOf = (key: string): Card | undefined => data?.cards.find(c => c.key === key);
  const traitOf = (eyes: string | null) => eyes ? data?.traits.find(trait => trait.eyes === eyes) : undefined;

  function keys(event: KeyboardEvent) {
    if (event.key === 'Escape' && !fight && !event.defaultPrevented) { event.preventDefault(); close(); }
  }
  onMount(() => {
    void load();
    addEventListener('keydown', keys);
    return () => { disposed = true; removeEventListener('keydown', keys); };
  });
  $effect(() => {
    if (!notice) return;
    const timer = setTimeout(() => notice = '', 6000);
    return () => clearTimeout(timer);
  });
  // Back from a battle: the map shows what it changed.
  function map() {
    fight = undefined;
    untrack(() => void load());
  }
</script>

{#snippet guide(place: 'within' | 'after')}
  <!-- Under the map when there's room beside it; below everything else when the map stacks. -->
  <section class="guide {place}" aria-label={t('How a battle goes')}>
    <h4>{t('How a battle goes')}</h4>
    <ul>
      <li><Users size={16}/><span>{t('Field up to three Oriens, one of them your own. The front one takes the hits first.')}</span></li>
      <li><Layers size={16}/><span>{t('Each round, pick cards in the order they should play. You start with 3 energy and get 2 more each round.')}</span></li>
      <li><Sunrise size={16}/><span>{t('From round 10, Dawn wears everyone down a little more each round, so every battle ends.')}</span></li>
      <li><MoonStar size={16}/><span>{t('Oriens never get hurt. Knocked out, they fall asleep until the battle is over.')}</span></li>
    </ul>
  </section>
{/snippet}

<section class="adventure" aria-label={t('Back Through the Checkpoints')}>
  <div class="veil"></div>
  {#if fight && data}
    <Battle response={fight} {act} cards={data.cards} traits={data.traits} sky={data.sky}
      chapterName={data.chapters.find(c => c.n === fight!.chapter)?.name ?? ''}
      {map} again={() => start({ chapter: fight!.chapter, stage: fight!.stage })} next={at => start(at)} {starting} {touch}/>
  {:else}
    <div class="sheet">
      <header>
        <span class="mark"><Swords size={20}/></span>
        <div class="title">
          <h2>{t('Back Through the Checkpoints')}</h2>
          <p>{t('Oriens travelling back through Orien’s history keep meeting stray checkpoints: lost, a little glitchy, never evil. Beat one and it calms down.')}</p>
        </div>
        <button class="icon close" aria-label={t('Close')} title={t('Close')} onclick={close}><X size={18}/></button>
      </header>
      {#if !data}
        <div class="empty" role="status">
          {#if problem}
            <p>{tr(problem)}</p>
            <button class="action" onclick={load}>{t('Try again')}</button>
          {:else}{t('Loading…')}{/if}
        </div>
      {:else}
        {@const rays = data.rays}
        <div class="day">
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
                <div class="track">
                  <svg class="trail" viewBox="0 0 1000 100" preserveAspectRatio="none" aria-hidden="true">
                    <polyline points={c.stages.slice(0, 9).map((_, i) => (30 + i * 98) + ',' + WAVE[i]).join(' ') + ' 935,50'}/>
                  </svg>
                  {#each c.stages as s (s.n)}
                    {@const selected = chosen?.chapter === c.n && chosen.stage === s.n}
                    {@const label = format('Stage {0}', s.n) + ' · ' + tr(s.name) + ' · ' + (s.cleared ? t('Calmed') : s.open ? t('Open') : t('Locked'))}
                    {#if s.boss}
                      {@const look = bossLook(s)}
                      <button class="node boss" class:cleared={s.cleared} class:open={s.open && !s.cleared} class:shut={!s.open} class:selected
                        style:left="93.5%" style:top="50px" aria-label={label} aria-pressed={selected} disabled={!s.open}
                        onclick={() => chosen = { chapter: c.n, stage: s.n }} use:tip={tr(c.boss)}>
                        {#if look}<Stray {look} size={44}/>{:else}<Swords size={18}/>{/if}
                        {#if s.open && !s.rewarded}<span class="gain"><Ray size={11}/>+{s.rays}</span>{/if}
                      </button>
                    {:else}
                      <button class="node" class:cleared={s.cleared} class:open={s.open && !s.cleared} class:shut={!s.open} class:selected
                        style:left={(3 + (s.n - 1) * 9.8) + '%'} style:top={WAVE[s.n - 1] + 'px'} aria-label={label} aria-pressed={selected}
                        disabled={!s.open} onclick={() => chosen = { chapter: c.n, stage: s.n }}>
                        {#if s.cleared}<Check size={15} strokeWidth={2.6}/>{:else if !s.open}<Lock size={12}/>{:else}{s.n}{/if}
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

          <aside class="stage">
            {#if stage && chapter}
              <div class="stage-head" style:--c={CHAPTER_COLOURS[chapter.n - 1]}>
                <small>{tr(chapter.name)} · {format('Stage {0}', stage.n)}{#if stage.boss} · {t('Boss')}{/if}</small>
                <h3>{tr(stage.name)}</h3>
                <p>
                  {#if !stage.rewarded}<Ray size={14}/>{format('First win: {0} Rays', stage.rays)}
                  {:else}<Check size={14}/>{t('Calmed. Wins here still count toward the daily goal.')}{/if}
                </p>
              </div>
              <section class="strays">
                <h4>{t('Stray checkpoints')}</h4>
                <div class="line">
                  {#each stage.strays as foe (foe.slot)}
                    <div class="foe" style:--c={CLASS_COLOURS[foe.class]}>
                      <small>{t(LINE[foe.slot] ?? 'Rear')}</small>
                      <Stray look={foe.look as StrayLook} size={foe.boss ? 70 : 64} label={foe.name}/>
                      <b>{tr(foe.name)}</b>
                      <span class="meta"><ClassTag of={foe.class} size={12}/><span class="hp"><Heart size={12}/>{foe.max_hp}</span></span>
                      <ul class="cards">
                        {#each foe.cards as key}
                          {@const card = cardOf(key)}
                          {#if card}
                            <li style:--k={CLASS_COLOURS[card.class]} use:tip={tr(card.effect)} tabindex="-1">
                              <span class="gem">{card.energy}</span><span>{tr(card.name)}</span>
                            </li>
                          {/if}
                        {/each}
                      </ul>
                    </div>
                  {/each}
                </div>
              </section>
              <section class="team">
                <h4>{t('Your team')}</h4>
                <ol class="slots">
                  {#each LINE as place, i}
                    {@const member = team[i]}
                    {@const p = member && find(member)}
                    <li class="slot" class:filled={!!p}>
                      <small>{t(place)}</small>
                      {#if p}
                        <Orien seed={p.seed} stage={p.stage as Level} outfit={p.outfit} size={60} portrait/>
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
                <ul class="bench">
                  {#each pool as p (p.borrowed + ':' + p.id)}
                    {@const inTeam = team.some(m => m.id === p.id)}
                    {@const reason = why(p)}
                    {@const trait = traitOf(p.eyes)}
                    <li class="pick" class:in={inTeam}>
                      <Orien seed={p.seed} stage={p.stage as Level} outfit={p.outfit} size={42} close/>
                      <div class="who">
                        <b>{p.name} <ClassTag of={p.class} size={12}/></b>
                        <span>
                          {#if 'owner' in p && p.borrowed}
                            <span class="owner"><Avatar name={p.owner.name} file={p.owner.picture} look={p.owner.look} load={picture} size={16}/>{format('Borrowed from {0}', p.owner.name)}</span>
                            · {t(p.via === 'crew' ? 'Crewmate' : 'District neighbour')}
                          {:else}
                            {t('Your Orien')}{#if !p.fed} · <em>{t('Not fed today')}</em>{/if}
                          {/if}
                        </span>
                        <span class="kit">
                          {#each p.cards as key, n}{@const card = cardOf(key)}{#if card}{n ? ' · ' : ''}<span style:--k={CLASS_COLOURS[card.class]}>{tr(card.name)}</span>{/if}{/each}
                          {#if trait}<span class="trait" use:tip={tr(trait.text)}> · {tr(trait.name)}</span>{/if}
                        </span>
                      </div>
                      {#if inTeam}
                        <span class="state"><Check size={14}/>{t('In the team')}</span>
                      {:else}
                        <button class="action" disabled={!!reason} onclick={() => add(p)} use:tip={reason}>{t('Add')}</button>
                      {/if}
                    </li>
                  {/each}
                </ul>
              </section>
              <div class="go">
                {#each hungry as p (p.id)}
                  <p class="why"><Info size={15}/>{format('{0} hasn’t eaten today, so this battle won’t earn Rays.', p.name)}</p>
                {/each}
                {#if !team.some(m => !m.borrowed)}<p class="why"><Info size={15}/>{t('Bring at least one Orien of your own.')}</p>{/if}
                <button class="action primary start" disabled={!ready} onclick={() => start()}>
                  <Swords size={17}/>{starting ? t('Starting…') : t('Start battle')}
                </button>
              </div>
            {/if}
          </aside>
          {@render guide('after')}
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
  .veil { position: absolute; inset: 0; background: color-mix(in srgb, var(--background) 76%, transparent);
    -webkit-backdrop-filter: blur(9px) saturate(1.05); backdrop-filter: blur(9px) saturate(1.05); }
  .sheet { --gutter: clamp(18px, 2.4vw, 34px); position: relative; min-height: 0; display: grid; grid-template-rows: auto auto minmax(0, 1fr);
    overflow: hidden; }
  header { display: flex; align-items: flex-start; gap: 14px; padding: 18px var(--gutter) 16px; border-bottom: 1px solid var(--stroke); }
  .mark { flex: none; width: 38px; height: 38px; display: grid; place-items: center; border-radius: 11px; color: #1f2a52;
    background: linear-gradient(150deg, #e6eeff, #b9c9ff); }
  .title { flex: 1; min-width: 0; display: grid; gap: 4px; }
  h2 { font-size: 21px; line-height: 1.2; font-weight: 680; letter-spacing: -.028em; }
  .title p { color: var(--dim); font-size: 13.5px; line-height: 1.45; max-width: 78ch; }
  .close { flex: none; width: 34px; height: 34px; border-radius: 50%; background: var(--surface); }
  .empty { display: grid; place-content: center; justify-items: center; gap: 12px; padding: 40px; color: var(--dim); text-align: center; }

  .day { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 26px; padding: 12px var(--gutter); border-bottom: 1px solid var(--stroke); font-size: 13px; }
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
  .day .why { flex-basis: 100%; }

  .body { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(360px, 1fr); min-height: 0; }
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
  .foe b { font-size: 13.5px; font-weight: 640; line-height: 1.2; }
  .meta { display: flex; flex-wrap: wrap; justify-content: center; gap: 3px 8px; font-size: 12px; }
  .hp { display: inline-flex; align-items: center; gap: 3px; color: var(--dim); font-variant-numeric: tabular-nums; }
  .cards { list-style: none; margin: 4px 0 0; padding: 0; display: grid; gap: 3px; width: 100%; }
  .cards li { display: flex; align-items: center; gap: 6px; padding: 3px 6px; border-radius: 7px; font-size: 12px; text-align: start;
    background: color-mix(in srgb, var(--k) 10%, transparent); border-inline-start: 2px solid var(--k); cursor: default; }
  .gem { flex: none; width: 15px; height: 16px; display: grid; place-items: center; font-size: 10.5px; font-weight: 750; color: #14100a; background: var(--k);
    clip-path: polygon(50% 0, 100% 28%, 100% 72%, 50% 100%, 0 72%, 0 28%); }
  .team { padding-top: 14px; padding-bottom: 6px; }
  .slots { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; }
  .slot { display: flex; flex-direction: column; align-items: center; gap: 3px; text-align: center; padding: 4px 2px; min-width: 0; }
  .slot b { font-size: 13.5px; font-weight: 640; }
  .hole { width: 60px; height: 60px; border-radius: 50%; border: 1px dashed var(--stroke); margin: 2px 0; }
  .lent { font-size: 11.5px; color: var(--dim); line-height: 1.3; }
  .moves { display: flex; gap: 2px; margin-top: auto; padding-top: 2px; }
  .moves .icon { min-width: 28px; min-height: 28px; padding: 0; border-radius: 8px; }
  .bench { list-style: none; margin: 12px 0 0; padding: 0; }
  .pick { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 10px; padding: 9px var(--gutter);
    margin-inline: calc(var(--gutter) * -1); border-top: 1px solid var(--stroke); }
  .who { display: grid; gap: 2px; min-width: 0; font-size: 12px; color: var(--dim); }
  .who b { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; font-size: 13.5px; font-weight: 640; color: var(--ink); }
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
    .body { grid-template-columns: minmax(0, 1fr); }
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
    .day { gap: 8px 18px; }
    .title p { font-size: 13px; }
    h2 { font-size: 18px; }
  }
  @media (prefers-reduced-motion: reduce) {
    .node, .node.open { animation: none; transition: none; }
  }
</style>

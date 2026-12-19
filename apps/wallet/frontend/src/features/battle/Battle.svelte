<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Sunrise from '@lucide/svelte/icons/sunrise';
  import DoorOpen from '@lucide/svelte/icons/door-open';
  import FastForward from '@lucide/svelte/icons/fast-forward';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
  import Heart from '@lucide/svelte/icons/heart';
  import Trophy from '@lucide/svelte/icons/trophy';
  import MapIcon from '@lucide/svelte/icons/map';
  import Info from '@lucide/svelte/icons/info';
  import MoonStar from '@lucide/svelte/icons/moon-star';
  import CircleQuestion from '@lucide/svelte/icons/circle-question-mark';
  import Sun from '@lucide/svelte/icons/sun';
  import Moon from '@lucide/svelte/icons/moon';
  import Wind from '@lucide/svelte/icons/wind';
  import Fog from '@lucide/svelte/icons/cloud-fog';
  import Lightning from '@lucide/svelte/icons/cloud-lightning';
  import Snowflake from '@lucide/svelte/icons/snowflake';
  import Drizzle from '@lucide/svelte/icons/cloud-rain';
  import Modal from '../../components/Modal.svelte';
  import Ray from '../../components/Ray.svelte';
  import Toast from '../../components/Toast.svelte';
  import { lift } from '../../components/popup.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Action, Result } from '../../services/messages.ts';
  import Orien from '../pets/Orien.svelte';
  import type { Stage as Level } from '../pets/orien.ts';
  import ClassTag from './ClassTag.svelte';
  import HpBar from './HpBar.svelte';
  import MoveButton from './MoveButton.svelte';
  import StatusIcon from './StatusIcon.svelte';
  import Stray from './Stray.svelte';
  import TypeChart from './TypeChart.svelte';
  import { tip } from './tip.ts';
  import {
    BOSS_TEXTS, CLASS_COLOURS, STATUS_NAMES, STATUS_TEXTS, apply, dawnBite, failure, fighterAt, skyName, swapPick,
    type BattleEvent, type BattleResponse, type Card, type Fighter, type Move, type Shown, type Sky, type StatusKey, type Trait,
  } from './battle.ts';

  // One battle, the classic way: their Orien up on the right, yours down on the left, each side's bench in small
  // portraits. A text box tells what happens one line at a time; under it are your four moves and Swap. Each turn
  // you send one pick (a move, or a swap) and the Market answers with the log of what happened, which plays out
  // here line by line before the new state shows. When it ends, what it paid and where to go next.
  let { response, act, cards, traits, sky, chapterName, map, again, next, starting = false, touch = false }: {
    response: BattleResponse; act: <A extends Action>(action: A) => Promise<Result<A['kind']>>;
    cards: Card[]; traits: Trait[]; sky: Sky; chapterName: string;
    map: () => void; again: () => void; next: (at: { chapter: number; stage: number }) => void; starting?: boolean;
    /** On a phone: laid out for a thumb. */
    touch?: boolean;
  } = $props();
  const { t, tr, format, join } = display();

  // Class names stay clear of the phone page's own (.status, .note), which would otherwise style these.
  type Tone = 'hit' | 'crit' | 'heal' | 'miss' | 'tag' | 'stand' | 'sleep' | 'hurt';
  type Floater = { id: number; at: string; text: string; tone: Tone; lane: number; note?: string; edge?: -1 | 0 | 1 };

  let current = $state.raw<BattleResponse>(untrack(() => response));
  let shown = $state.raw<Shown>(view(untrack(() => response)));
  let playing = $state(false);
  let sending = $state(false);
  let notice = $state('');
  let leaving = $state<'ask' | 'busy'>();
  let chart = $state(false);
  let menu = $state<'moves' | 'swap'>('moves');
  let info = $state.raw<Card>();
  let floaters = $state.raw<Floater[]>([]);
  let banner = $state.raw<{ text: string; kind: 'dawn' | 'boss' | 'won' | 'lost' }>();
  let dawnLight = $state(false);
  let said = $state('');
  let width = $state(0);
  let height = $state(0);
  let field = $state<HTMLElement>();
  let skipping = false, disposed = false, serial = 0;
  let hurry: (() => void) | undefined;
  const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  // On a phone the dialogs go over the battle's own layers in the phone page.
  const ABOVE_PHONE_LAYER = 10050;
  const weatherIcons = { clear: Sun, wind: Wind, rain: Drizzle, fog: Fog, storm: Lightning, snow: Snowflake };

  function view(r: BattleResponse): Shown {
    return { round: r.state.round, turn: r.state.turn, active: [...r.state.active] as [number, number], sides: r.state.sides };
  }
  const cardOf = (key: string) => cards.find(card => card.key === key);
  const traitOf = (eyes: string | null) => eyes ? traits.find(trait => trait.eyes === eyes) : undefined;
  const board = $derived(current.state);
  const result = $derived(!playing ? current.result : null);
  const compact = $derived(width > 0 ? width < 720 : typeof innerWidth === 'number' && innerWidth < 720);
  const thumb = $derived(touch && compact);
  const slim = $derived(thumb && (width || innerWidth) < 380);
  const mine = $derived(fighterAt(shown.sides, 0, shown.active[0]));
  const foe = $derived(fighterAt(shown.sides, 1, shown.active[1]));
  const benchOf = (side: 0 | 1) => shown.sides[side]?.filter(f => f.slot !== shown.active[side]) ?? [];
  const standing = $derived(board.sides[0].filter(f => f.slot !== board.active[0] && !f.asleep));
  // The arena's art grows with the room: the foe a little smaller, as it is farther away. On a phone the width limits it too.
  const art = $derived.by(() => {
    const tall = (height / 2 - (compact ? 14 : 22)) / 1.06, wide = compact ? ((width || innerWidth) - 32) * .42 : 260;
    return Math.floor(Math.max(72, Math.min(240, tall, wide)) / 4) * 4;
  });
  const foeArt = $derived(Math.round(art * .78 / 4) * 4);
  const dawnAt = $derived(board.dawn);
  const Weather = $derived(sky.night && sky.weather === 'clear' ? Moon : weatherIcons[sky.weather]);
  const busy = $derived(playing || sending || !!current.result);
  const forced = $derived(board.must_swap && !playing && !current.result);
  const swapping = $derived(!result && (forced || menu === 'swap') && !playing);
  // While a turn plays, the moves show what the log has used so far; between turns, what the Market says is usable.
  const moves = $derived.by((): (Omit<Move, 'card'> & { card: Card })[] => {
    const rows: (Omit<Move, 'card'> & { card: Card })[] = [];
    if (playing && mine) {
      mine.cards.forEach((key, i) => {
        const card = cardOf(key);
        if (card) rows.push({ i, card: card, uses: mine.uses?.[i] ?? card.uses, max: card.uses, edge: 0, usable: false });
      });
      return rows;
    }
    for (const move of board.moves) {
      const card = cardOf(move.card);
      if (card) rows.push({ ...move, card });
    }
    return rows;
  });
  // Every move out of uses: one Scuffle button stands in.
  const scuffle = $derived(!playing && moves.length > 0 && moves.every(move => !move.usable) ? moves[0] : undefined);

  // Adventure passes a new battle (Try again, Next stage): start over with it.
  $effect(() => {
    const fresh = response;
    untrack(() => {
      if (fresh === current) return;
      skip();
      current = fresh;
      shown = view(fresh);
      notice = said = '';
      menu = 'moves';
    });
  });
  // A described move clears itself after a while (on a phone nothing "leaves" it).
  $effect(() => {
    if (!info) return;
    const timer = setTimeout(() => info = undefined, 9000);
    return () => clearTimeout(timer);
  });

  function describe(card: Card, on: boolean) {
    if (on) info = card;
    else if (info === card) info = undefined;
  }

  async function choose(pick: number) {
    if (busy) return;
    sending = true;
    notice = '';
    info = undefined;
    const before = current;
    try {
      const answer = await act({ kind: 'battleround', id: before.id, round: before.state.round, picks: [pick] });
      if (disposed) return;
      sending = false;
      menu = 'moves';
      await play(before, answer);
    } catch (error) {
      if (disposed) return;
      notice = failure(error);
      // The turn may have been played after all: show the battle as the Market has it.
      if (error === 'unconfirmed' || (typeof error === 'string' && /^That (round|turn) was already played/.test(error))) await resync();
    } finally { sending = false; }
  }

  async function resync() {
    try {
      const answer = await act({ kind: 'battle', id: current.id });
      if (disposed) return;
      current = answer;
      shown = view(answer);
    } catch { /* The notice already says what went wrong. */ }
  }

  async function leave() {
    leaving = 'busy';
    try {
      const answer = await act({ kind: 'battleleave', id: current.id });
      if (disposed) return;
      skip();
      current = answer;
      shown = view(answer);
      leaving = undefined;
    } catch (error) {
      if (disposed) return;
      leaving = undefined;
      notice = failure(error);
    }
  }

  // ---- Playing the log ----

  /** Waits `ms` (shorter when motion is reduced), or not at all once skipped. */
  function pause(ms: number) {
    return new Promise<void>(done => {
      if (skipping || disposed) { done(); return; }
      const timer = setTimeout(finish, reduced ? ms * .45 : ms);
      function finish() { clearTimeout(timer); hurry = undefined; done(); }
      hurry = finish;
    });
  }
  /** Tapping the text box: on to the next line. */
  function nudge() { if (playing) hurry?.(); }
  function skip() { skipping = true; hurry?.(); }

  function float(side: number, slot: number, text: string, tone: Tone, note?: string, edge?: -1 | 0 | 1) {
    if (skipping) return;
    const id = ++serial, at = side + ':' + slot;
    // Each floater keeps the lane it starts in, so two never meet.
    const taken = new Set(floaters.filter(item => item.at === at).map(item => item.lane));
    let lane = 0;
    while (taken.has(lane)) lane++;
    floaters = [...floaters, { id, at, text, tone, note, edge, lane }];
    setTimeout(() => floaters = floaters.filter(item => item.id !== id), reduced ? 1100 : 1550);
  }
  function motion(at: string, frames: Keyframe[], duration: number) {
    if (reduced || skipping) return;
    field?.querySelector(`[data-at="${at}"] .figure`)?.animate(frames, { duration, easing: 'cubic-bezier(.3,.7,.3,1)' });
  }
  const shake = [{ transform: 'none' }, { transform: 'translateX(-9px) rotate(-3deg)' }, { transform: 'translateX(8px) rotate(2deg)' },
    { transform: 'translateX(-4px)' }, { transform: 'none' }];
  const blink = (colour: string) => [{ filter: 'none' }, { filter: `brightness(2.6) saturate(.3) drop-shadow(0 0 14px ${colour})` },
    { filter: 'none' }, { filter: `brightness(1.8) drop-shadow(0 0 10px ${colour})` }, { filter: 'none' }];

  async function play(before: BattleResponse, answer: BattleResponse) {
    playing = true;
    skipping = false;
    shown = view(before);
    said = '';
    for (const event of answer.log) {
      if (disposed) return;
      await step(event);
      if (skipping) {
        // Skipped: the rest of the log lands at once.
        const rest = answer.log.slice(answer.log.indexOf(event) + 1);
        for (const later of rest) shown = apply(shown, later);
        break;
      }
    }
    floaters = [];
    banner = undefined;
    dawnLight = false;
    current = answer;
    shown = view(answer);
    playing = false;
    skipping = false;
    said = '';
  }

  async function step(event: BattleEvent) {
    const was = shown;
    const nameAt = (side: number, slot: number) => {
      const fighter = fighterAt(was.sides, side, slot);
      return fighter ? side ? tr(fighter.name) : fighter.name : '';
    };
    const moveName = (key: string) => { const card = cardOf(key); return card ? tr(card.name) : ''; };
    const commit = () => { shown = apply(shown, event); };
    switch (event.t) {
      case 'turn':
        commit();
        return;
      case 'swap': {
        const name = nameAt(event.side, event.slot);
        // The Orien leaving steps back before the next one comes in.
        motion(event.side + ':' + event.from, [{ transform: 'none', opacity: 1 }, { transform: `translateX(${event.side ? 34 : -34}px) scale(.6)`, opacity: 0 }], 300);
        if (!skipping && !reduced) await pause(300);
        commit();
        said = event.side ? format('{0} appears!', name) : format('Go, {0}!', name);
        return pause(900);
      }
      case 'move': {
        commit();
        said = format('{0} used {1}!', nameAt(event.side, event.slot), moveName(event.card));
        motion(event.side + ':' + event.slot, [{ transform: 'none' }, { transform: `translate(${event.side ? -26 : 26}px, ${event.side ? 10 : -10}px) scale(1.06)` }, { transform: 'none' }], 420);
        return pause(850);
      }
      case 'hit': {
        commit();
        const at = event.side + ':' + event.slot;
        float(event.side, event.slot, '−' + event.damage, event.crit ? 'crit' : 'hit', undefined, event.edge);
        motion(at, shake, 420);
        motion(at, blink(event.edge === 1 ? '#8fdc7a' : event.edge === -1 ? '#ff8f8f' : '#ffd36b'), 520);
        const lines = [event.crit ? t('A critical hit!') : '', event.edge === 1 ? t('It’s super effective!')
          : event.edge === -1 ? t('It’s not very effective…') : ''].filter(Boolean);
        if (!lines.length) return pause(700);
        for (const line of lines) { said = line; await pause(850); if (skipping) return; }
        return;
      }
      case 'miss':
        said = format('{0}’s attack missed!', nameAt(event.side, event.slot));
        float(event.side ? 0 : 1, event.side ? was.active[0] : was.active[1], t('Missed'), 'miss', t(STATUS_NAMES[event.why]));
        motion(event.side ? '0:' + was.active[0] : '1:' + was.active[1], [{ transform: 'none' }, { transform: `translateX(${event.side ? -14 : 14}px)` }, { transform: 'none' }], 380);
        return pause(800);
      case 'hurt': {
        commit();
        float(event.side, event.slot, '−' + event.damage, 'hurt', { burn: t('Burn'), dawn: t('Dawn'), reflect: t('Reflect'), recoil: t('Recoil') }[event.why]);
        motion(event.side + ':' + event.slot, shake, 360);
        const name = nameAt(event.side, event.slot);
        if (event.why === 'burn') said = format('{0} is hurt by the burn.', name);
        else if (event.why === 'recoil') said = format('{0} is hurt by the recoil.', name);
        else if (event.why === 'reflect') said = format('{0} takes the damage back.', name);
        return pause(event.why === 'dawn' ? 420 : 780);
      }
      case 'heal':
        commit();
        float(event.side, event.slot, '+' + event.amount, 'heal');
        said = format('{0} recovered health.', nameAt(event.side, event.slot));
        return pause(800);
      case 'status': {
        commit();
        if (!event.on) return;
        float(event.side, event.slot, t(STATUS_NAMES[event.status]), 'tag');
        said = format('{0} is {1}!', nameAt(event.side, event.slot), t(STATUS_NAMES[event.status]));
        return pause(700);
      }
      case 'stand':
        commit();
        float(event.side, event.slot, t('Second wind'), 'stand');
        said = format('{0} stands with 1 health', nameAt(event.side, event.slot));
        return pause(900);
      case 'sleep':
        commit();
        said = format('{0} fainted.', nameAt(event.side, event.slot));
        float(event.side, event.slot, event.side ? t('Calmed') : t('Asleep'), 'sleep');
        return pause(1100);
      case 'boss': {
        commit();
        const name = nameAt(event.side, event.slot);
        banner = { text: event.what === 'split' ? format('{0} strikes twice', name) : format('{0} turns back time', name), kind: 'boss' };
        said = banner.text;
        if (event.what === 'rewind') float(event.side, event.slot, String(event.hp), 'heal');
        await pause(1000);
        banner = undefined;
        return;
      }
      case 'fail':
        said = t('But it failed!');
        return pause(800);
      case 'dawn':
        banner = { text: format('Dawn: {0} to everyone standing', event.damage), kind: 'dawn' };
        said = banner.text;
        dawnLight = true;
        await pause(1050);
        banner = undefined;
        dawnLight = false;
        return;
      case 'end':
        banner = { text: event.outcome === 'won' ? t('Won') : t('Lost'), kind: event.outcome };
        said = banner.text;
        await pause(900);
        return;
    }
  }

  function statusTip(status: { status: StatusKey; rounds?: number }) {
    return join(t(STATUS_NAMES[status.status]) + ':', t(STATUS_TEXTS[status.status]),
      status.rounds ? format('{0} rounds left.', status.rounds) : undefined);
  }

  /** On a touch screen: how far the notch and the home bar reach into the battle, wherever its host puts it,
   *  as --inset-top and --inset-bottom. */
  function clearance(node: HTMLElement, on: boolean) {
    if (!on) return;
    const probe = document.createElement('i');
    probe.setAttribute('aria-hidden', 'true');
    probe.style.cssText = 'position:absolute;top:0;left:0;width:0;visibility:hidden;pointer-events:none;'
      + 'height:var(--safe-top,0px);padding-bottom:var(--safe-bottom,0px)';
    node.append(probe);
    const measure = () => {
      const style = getComputedStyle(probe), box = node.getBoundingClientRect();
      const top = (parseFloat(style.height) || 0) - box.top, bottom = (parseFloat(style.paddingBottom) || 0) - (innerHeight - box.bottom);
      node.style.setProperty('--inset-top', Math.max(0, Math.round(top)) + 'px');
      node.style.setProperty('--inset-bottom', Math.max(0, Math.round(bottom)) + 'px');
    };
    measure();
    const watch = new ResizeObserver(measure);
    watch.observe(node);
    addEventListener('resize', measure);
    // Once a host's opening slide has settled.
    const settled = setTimeout(measure, 450);
    return { destroy() { clearTimeout(settled); watch.disconnect(); removeEventListener('resize', measure); probe.remove(); } };
  }

  function keys(event: KeyboardEvent) {
    if (event.defaultPrevented || leaving || chart) return;
    if (event.key === 'Escape' && current.result && !playing) { event.preventDefault(); map(); }
  }
  onMount(() => {
    addEventListener('keydown', keys);
    return () => { disposed = true; hurry?.(); removeEventListener('keydown', keys); };
  });
  $effect(() => {
    if (!notice) return;
    const timer = setTimeout(() => notice = '', 6000);
    return () => clearTimeout(timer);
  });

  const ending = $derived.by(() => {
    if (!result) return '';
    if (result.outcome === 'lost') return t('Your Oriens are resting. They’re fine, and you can try again any time.');
    if (current.chapter === 3 && current.stage === 10) return t('You made it all the way back to launch day. Every checkpoint is calm.');
    return format(result.first_clear ? '{0} is calm again. The way ahead is open.' : '{0} is calm again.', tr(current.stage_name));
  });
</script>

{#snippet portrait(f: Fighter, size: number)}
  {@const look = f.look}
  {#if look.kind === 'orien'}
    <Orien seed={look.seed} stage={look.stage as Level} evo={look.evo} outfit={look.outfit} size={size} mood={f.asleep ? 'asleep' : undefined}/>
  {:else}
    <Stray {look} size={size} asleep={f.asleep}/>
  {/if}
{/snippet}

<!-- An Orien in the arena: it stands on its ground, and what happens to it (numbers, hits) shows over it. -->
{#snippet stand(f: Fighter | undefined, side: 0 | 1)}
  {#if f}
    {@const at = side + ':' + f.slot}
    {#key at}
      <div class="stand" class:down={f.asleep} class:boss={!!f.boss} data-at={at} style:--c={CLASS_COLOURS[f.class]}
        style:--from={(side ? 46 : -46) + 'px'} style:--size={(side ? foeArt : art) + 'px'}>
        <div class="figure">
          {@render portrait(f, side ? foeArt : art)}
        </div>
        {#each floaters.filter(item => item.at === at) as item (item.id)}
          <span class="float {item.tone}" style:--i={item.lane % 3}>
            {#if item.edge === 1}<span class="edge up" title={t('Strong hit')}><ArrowUp size={13} strokeWidth={2.8}/></span>{/if}
            {#if item.edge === -1}<span class="edge down" title={t('Weak hit')}><ArrowDown size={13} strokeWidth={2.8}/></span>{/if}
            {#if item.tone === 'heal'}<Heart size={14} strokeWidth={2.4}/>{/if}
            {#if item.tone === 'sleep'}<MoonStar size={14} strokeWidth={2.4}/>{/if}
            <b>{item.text}</b>
            {#if item.note}<small>{item.note}</small>{/if}
          </span>
        {/each}
      </div>
    {/key}
  {/if}
{/snippet}

<!-- The nameplate: name, class, health and what is on it; the bench under it. -->
{#snippet plate(f: Fighter | undefined, side: 0 | 1)}
  {#if f}
    {@const look = f.look}
    {@const trait = traitOf(f.eyes)}
    <div class="plate" class:down={f.asleep} style:--c={CLASS_COLOURS[f.class]}>
      <div class="who">
        <b class="name">{side ? tr(f.name) : f.name}</b>
        <ClassTag of={f.class} size={13} bare={thumb}/>
        {#if f.boss}<span class="trait boss-rule" tabindex="-1" use:tip={t(BOSS_TEXTS[f.boss])}>{t('Boss')}</span>{/if}
        {#if trait && !thumb}<span class="trait" tabindex="-1" use:tip={tr(trait.text)}>{tr(trait.name)}</span>{/if}
      </div>
      <HpBar hp={f.hp} max={f.max_hp}/>
      {#if look.kind === 'orien' && look.owner && !thumb}<span class="lent">{format('Borrowed from {0}', look.owner.name)}</span>{/if}
      <div class="under">
        {@render bench(side)}
        <span class="statuses">
          {#if f.asleep}
            <span class="rest">{side ? t('Calmed') : t('Asleep')}</span>
          {:else}
            {#each f.statuses as status (status.status)}
              <span class="condition" tabindex="-1" use:tip={statusTip(status)} aria-label={statusTip(status)}>
                <StatusIcon status={status.status} size={thumb ? 16 : 14}/>{#if status.rounds}<sup>{status.rounds}</sup>{/if}
              </span>
            {/each}
          {/if}
        </span>
      </div>
    </div>
  {/if}
{/snippet}

{#snippet bench(side: 0 | 1)}
  {@const rest = benchOf(side)}
  {#if rest.length}
    <span class="bench" role="group" aria-label={side ? t('Stray checkpoints') : t('Your team')}>
      {#each rest as f (f.slot)}
        {#snippet mate()}
          <span class="mini" style:--c={CLASS_COLOURS[f.class]}>
            <span class="face">{@render portrait(f, 34)}</span>
            <HpBar hp={f.hp} max={f.max_hp} mini/>
          </span>
        {/snippet}
        {#if side === 0}
          <button class="mate" class:down={f.asleep} disabled={busy} onclick={() => menu = 'swap'}
            aria-label={join(f.name, f.asleep ? t('Asleep') : format('{0} / {1}', f.hp, f.max_hp))}>{@render mate()}</button>
        {:else}
          <span class="mate" class:down={f.asleep} role="img" aria-label={join(tr(f.name), f.asleep ? t('Calmed') : format('{0} / {1}', f.hp, f.max_hp))}>{@render mate()}</span>
        {/if}
      {/each}
    </span>
  {/if}
{/snippet}

<div class="battle" class:night={board.night} class:compact class:touch class:thumb class:playing use:clearance={touch}>
  <header class="top">
    <div class="where">
      <small>{tr(chapterName)} · <span class="whole">{format('Stage {0}', current.stage)}</span></small>
      <b>{tr(current.stage_name)}</b>
    </div>
    <div class="gauges">
      <span class="round">{format('Turn {0}', shown.turn)}</span>
      <span class="dawn" class:active={shown.turn >= dawnAt} tabindex="-1"
        use:tip={t('From Dawn on, everyone standing loses health at the end of each turn, a little more each turn, so every battle ends.')}>
        <Sunrise size={15}/>
        {#if shown.turn >= dawnAt}{format('Dawn: {0} each turn', dawnBite(shown.turn, dawnAt))}
        {:else if dawnAt - shown.turn === 1}{t('Dawn next turn')}
        {:else}{format('Dawn in {0} turns', dawnAt - shown.turn)}{/if}
      </span>
      {#if board.weather}
        <span class="boost" tabindex="-1" aria-label={thumb ? tr(skyName(sky)) : undefined}
          use:tip={thumb ? join(tr(skyName(sky)) + ':', t('Fighters of this class, Strays too, deal 5% more damage today.'))
            : t('Fighters of this class, Strays too, deal 5% more damage today.')}>
          {#if !thumb}<Weather size={15}/><span>{tr(skyName(sky))}:</span>{/if}<ClassTag of={board.weather} size={13}/><b>+5%</b>
        </span>
      {/if}
    </div>
    <div class="exits">
      <button class="action help" onclick={() => chart = true} aria-label={t('How classes match up')} title={t('How classes match up')}>
        <CircleQuestion size={thumb ? 20 : 17}/>
      </button>
      {#if !current.result}
        <!-- On the narrowest phones the door alone, so the stage's name keeps its line; the dialog says what it does. -->
        <button class="action leave" onclick={() => leaving = 'ask'} disabled={sending || playing}
          aria-label={slim ? t('Leave battle') : undefined} title={slim ? t('Leave battle') : undefined}>
          <DoorOpen size={slim ? 18 : 15}/>{#if !slim}{t('Leave battle')}{/if}
        </button>
      {/if}
    </div>
  </header>

  <div class="field" bind:this={field} bind:clientWidth={width} bind:clientHeight={height} style:--art={art + 'px'}>
    <section class="zone foe" aria-label={t('Stray checkpoints')}>
      {@render plate(foe, 1)}
      <div class="spot">{@render stand(foe, 1)}</div>
    </section>
    <section class="zone me" aria-label={t('Your team')}>
      <div class="spot">{@render stand(mine, 0)}</div>
      {@render plate(mine, 0)}
    </section>
    {#if dawnLight}<div class="dawn-light" aria-hidden="true"></div>{/if}
    {#if banner}
      {#key banner}<div class="banner {banner.kind}" aria-hidden="true">{banner.text}</div>{/key}
    {/if}
  </div>

  {#if result}
    <section class="result {result.outcome}" aria-label={result.outcome === 'won' ? t('Won') : t('Lost')}>
      <div class="verdict">
        <span class="seal">{#if result.outcome === 'won'}<Trophy size={22}/>{:else}<MoonStar size={22}/>{/if}</span>
        <div>
          <h3>{result.outcome === 'won' ? t('Won') : t('Lost')}</h3>
          <p>{ending}</p>
        </div>
      </div>
      <ul class="earned">
        {#if result.rays.first > 0}<li><Ray size={15}/><b>+{result.rays.first}</b><span>{t('First win of this stage')}</span></li>{/if}
        {#if result.rays.goal > 0}<li><Ray size={15}/><b>+{result.rays.goal}</b><span>{t('Daily goal: 3 wins')}</span></li>{/if}
        {#if result.rays.paid > 0}<li class="total"><Ray size={15}/><b>{result.rays.paid}</b><span>{t('Paid now')}</span></li>{/if}
        {#if result.xp && result.xp.gained > 0}
          <li class="xp-row"><b class="xp-gain">{format('+{0} XP', result.xp.gained)}</b><span>{t('Every Orien you own earned XP.')}</span></li>
        {/if}
        {#if result.rays.owed > 0}<li class="aside"><Info size={15}/><span>{format('{0} Rays are waiting: they are paid on a later day.', result.rays.owed)}</span></li>{/if}
        {#if result.rays.why}
          <li class="aside"><Info size={15}/><span>{tr(result.rays.why)}</span></li>
        {:else if result.outcome === 'won' && !result.rays.first && !result.rays.goal && !result.rays.paid}
          <li class="aside"><Info size={15}/><span>{t('This stage paid its first win before. Wins here still count toward the daily goal.')}</span></li>
        {/if}
      </ul>
      {#if result.xp && result.xp.oriens.some(o => o.evolved)}
        <div class="evo-strip">
          {#each result.xp.oriens.filter(o => o.evolved) as o (o.id)}
            <div class="evo-card">
              <span class="evo-glow"><Orien seed={o.seed} stage={o.stage as Level} evo={o.after_evo} outfit={o.outfit} size={74} portrait hop/></span>
              <div>
                <strong>{t('Evolved!')} · {o.name}</strong>
                <span>{format('Lv. {0}', o.before_level)} → {format('Lv. {0}', o.after_level)} · {format('Form {0}', o.after_evo + 1)}</span>
              </div>
            </div>
          {/each}
        </div>
      {/if}
      <div class="next">
        {#if result.outcome === 'won' && result.next}
          {@const ahead = result.next}
          <button class="action primary" disabled={starting} onclick={() => next(ahead)}>
            {starting ? t('Starting…') : t('Next stage')}<ArrowRight size={16}/>
          </button>
        {:else if result.outcome === 'lost'}
          <button class="action primary" disabled={starting} onclick={again}><RotateCcw size={16}/>{starting ? t('Starting…') : t('Try again')}</button>
        {/if}
        <button class="action" disabled={starting} onclick={map}><MapIcon size={16}/>{t('Back to the map')}</button>
      </div>
    </section>
  {:else}
    <section class="console" aria-label={t('Your moves')}>
      <!-- The text box: what is happening, one line at a time (a tap goes on to the next); between turns, what to do,
           or what the move you point at does. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="talk" class:live={playing} onclick={nudge}>
        {#if playing}
          <p class="line">{said}</p>
          <button class="skip" onclick={(event) => { event.stopPropagation(); skip(); }}><FastForward size={15}/>{t('Skip')}</button>
        {:else if forced}
          <p class="line">{t('Choose your next Orien')}</p>
        {:else if info}
          <p class="line"><b>{tr(info.name)}</b> {tr(info.effect)}</p>
          <span class="facts">
            {#if info.power > 0}<span>{format('Power {0}', info.power)}</span>{/if}
            <ClassTag of={info.class} size={13}/>
          </span>
        {:else if swapping}
          <p class="line">{t('Choose an Orien to send out.')}</p>
        {:else}
          <p class="line">{format('What will {0} do?', mine?.name ?? '')}</p>
        {/if}
      </div>
      <p class="said" aria-live="polite">{said}</p>

      <div class="panel" class:quiet={playing}>
        {#if swapping}
          <div class="bench-list">
            {#if !forced}
              <div class="list-head">
                <b>{t('Swap')}</b>
                <button class="action back" onclick={() => menu = 'moves'}><ArrowLeft size={15}/>{t('Back')}</button>
              </div>
            {/if}
            {#each board.sides[0].filter(f => f.slot !== board.active[0]) as f (f.slot)}
              <button class="row" class:down={f.asleep} style:--c={CLASS_COLOURS[f.class]} disabled={f.asleep || busy}
                aria-label={join(f.name, t(f.asleep ? 'Asleep' : 'Send out'))} onclick={() => choose(swapPick(f.slot))}>
                <span class="face">{@render portrait(f, 44)}</span>
                <span class="meta">
                  <span class="line1"><b>{f.name}</b><ClassTag of={f.class} size={12}/></span>
                  <HpBar hp={f.hp} max={f.max_hp}/>
                </span>
                <span class="go">{f.asleep ? t('Asleep') : t('Send out')}</span>
              </button>
            {/each}
          </div>
        {:else if scuffle}
          <div class="moves">
            <MoveButton card={scuffle.card} uses={0} max={0} wide disabled={busy} onpick={() => choose(0)}
              ondescribe={on => describe(scuffle.card, on)}/>
          </div>
          <button class="swap" disabled={busy || !standing.length} onclick={() => menu = 'swap'}><ArrowLeftRight size={17}/>{t('Swap')}</button>
        {:else}
          <div class="moves">
            {#each moves as move (move.i)}
              <MoveButton card={move.card} uses={move.uses} max={move.max} edge={move.edge}
                disabled={busy || !move.usable} onpick={() => choose(move.i)} ondescribe={on => describe(move.card, on)}/>
            {/each}
          </div>
          <button class="swap" disabled={busy || !standing.length} onclick={() => menu = 'swap'}>
            <ArrowLeftRight size={17}/>{t('Swap')}
            <span class="count" aria-hidden="true">{#if standing.length}{standing.length}{/if}</span>
          </button>
        {/if}
      </div>
    </section>
  {/if}
</div>

{#if chart}
  <div class="mount"><div use:lift>
    <Modal size="sm" title={t('How classes match up')} close={() => chart = false} z={touch ? ABOVE_PHONE_LAYER : undefined}>
      <TypeChart/>
    </Modal>
  </div></div>
{/if}
{#if leaving}
  <div class="mount"><div use:lift>
    <Modal size="sm" title={t('Leave this battle?')} busy={leaving === 'busy'} close={() => leaving = undefined} z={touch ? ABOVE_PHONE_LAYER : undefined}>
      {#snippet footer()}
        <button class="action primary danger" disabled={leaving === 'busy'} onclick={leave}><DoorOpen size={15}/>{t('Leave battle')}</button>
        <button class="action" disabled={leaving === 'busy'} onclick={() => leaving = undefined}>{t('Keep playing')}</button>
      {/snippet}
      <p class="leave-text">{t('It ends as lost. Your Oriens are fine, and you can try again any time.')}</p>
    </Modal>
  </div></div>
{/if}
{#if notice}
  <Toast edge="top"><p class="toast" role="alert">{tr(notice)}</p></Toast>
{/if}

<style>
  .battle { --gutter: clamp(16px, 2.2vw, 30px); position: relative; min-height: 0; min-width: 0; display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto; overflow: hidden;
    background: linear-gradient(180deg, color-mix(in srgb, var(--background) 42%, transparent), color-mix(in srgb, var(--background) 82%, transparent)); }
  .mount { display: contents; }

  /* ---- Top bar ---- */
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 22px; padding: 12px var(--gutter); border-bottom: 1px solid var(--stroke); }
  .where { display: grid; gap: 1px; min-width: 0; }
  .where small { font-size: 12px; color: var(--dim); }
  .where b { font-size: 16.5px; font-weight: 660; letter-spacing: -.02em; line-height: 1.2; }
  .gauges { flex: 1; display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 8px 20px; font-size: 13px; }
  .round { font-weight: 680; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .dawn { display: inline-flex; align-items: center; gap: 6px; color: var(--dim); white-space: nowrap; }
  .dawn.active { color: #ffb35c; font-weight: 620; }
  .boost { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
  .boost b { font-weight: 680; }
  .exits { display: flex; gap: 8px; margin-inline-start: auto; }
  .exits .action { white-space: nowrap; }
  .help { min-width: 36px; padding: 0 8px; }

  /* ---- The field: theirs up on the right, yours down on the left ---- */
  .field { position: relative; min-height: 0; display: grid; grid-template-rows: minmax(0, 1fr) minmax(0, 1fr); gap: 4px;
    padding: 14px var(--gutter) 10px; overflow: hidden; }
  .field::before { content: ''; position: absolute; inset: 0; pointer-events: none;
    background:
      radial-gradient(ellipse 34% 11% at 80% 46%, color-mix(in srgb, var(--ink) 9%, transparent), transparent 80%),
      radial-gradient(ellipse 40% 13% at 20% 96%, color-mix(in srgb, var(--ink) 11%, transparent), transparent 80%),
      radial-gradient(ellipse 60% 70% at 50% 100%, color-mix(in srgb, #ffcf6a 8%, transparent), transparent 70%); }
  .night .field::before {
    background:
      radial-gradient(ellipse 34% 11% at 80% 46%, color-mix(in srgb, var(--ink) 9%, transparent), transparent 80%),
      radial-gradient(ellipse 40% 13% at 20% 96%, color-mix(in srgb, var(--ink) 11%, transparent), transparent 80%),
      radial-gradient(ellipse 60% 70% at 50% 100%, color-mix(in srgb, #b9a6ff 12%, transparent), transparent 70%); }
  .zone { position: relative; min-height: 0; display: flex; align-items: flex-start; justify-content: space-between; gap: 18px; }
  .me { align-items: flex-end; }
  .spot { position: relative; flex: none; display: flex; align-items: flex-end; justify-content: center; align-self: stretch; }
  .foe .spot { align-items: center; padding-inline-end: clamp(0px, 5vw, 70px); }
  .me .spot { padding-inline-start: clamp(0px, 5vw, 70px); }
  .stand { position: relative; display: grid; place-items: end center; width: var(--size); height: calc(var(--size) * 1.06); animation: enter .55s cubic-bezier(.2, .8, .3, 1.15); }
  .stand::after { content: ''; position: absolute; left: 50%; bottom: -4px; width: 86%; height: 12px; transform: translateX(-50%); border-radius: 50%;
    background: color-mix(in srgb, var(--c) 28%, transparent); filter: blur(5px); z-index: -1; }
  .figure { display: grid; place-items: end center; }
  .down .figure { animation: faint .8s ease-in forwards; }
  @keyframes enter { from { opacity: 0; transform: translateX(var(--from)) scale(.5); } }
  @keyframes faint { 0% { opacity: 1; transform: none; filter: none; } 35% { filter: grayscale(1); } 100% { opacity: 0; transform: translateY(46%) scale(.82); filter: grayscale(1); } }

  /* The nameplate: a square-cornered panel with the class colour down its edge. */
  .plate { flex: 0 1 min(340px, 46%); min-width: 0; display: grid; gap: 7px; padding: 11px 14px 12px; border: 1px solid var(--stroke);
    border-inline-start: 4px solid var(--c); border-radius: 4px; background: color-mix(in srgb, var(--panel) 92%, transparent); }
  .plate.down { opacity: .6; }
  .who { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 9px; min-width: 0; }
  .name { font-size: 17px; font-weight: 700; letter-spacing: -.02em; line-height: 1.2; overflow-wrap: anywhere; }
  .trait { font-size: 12px; color: var(--dim); border-bottom: 1px dotted color-mix(in srgb, var(--dim) 60%, transparent); cursor: help; }
  .boss-rule { color: color-mix(in srgb, var(--c) 75%, var(--ink)); }
  .lent { font-size: 11.5px; color: var(--dim); line-height: 1.25; }
  .under { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 46px; padding-top: 7px; border-top: 1px solid var(--stroke); }
  .statuses { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 4px; min-width: 0; }
  .condition { position: relative; display: inline-flex; align-items: center; gap: 1px; padding: 3px 6px; border-radius: 6px; cursor: help;
    background: color-mix(in srgb, var(--ink) 8%, transparent); }
  .condition sup { font-size: 9.5px; font-weight: 700; line-height: 1; }
  .rest { font-size: 12px; color: var(--dim); font-style: italic; }
  .bench { display: flex; gap: 8px; }
  .mate { position: relative; display: block; padding: 2px 2px 3px; border-radius: 6px; }
  button.mate:enabled:hover { background: color-mix(in srgb, var(--c, var(--ink)) 14%, transparent); }
  button.mate:focus-visible { outline: 2px solid var(--ink); outline-offset: 1px; }
  .mini { display: grid; gap: 3px; width: 38px; }
  .face { display: grid; place-items: center; width: 100%; overflow: hidden; }
  .mate.down .face { opacity: .4; filter: grayscale(1); }

  /* Numbers over the target: they start low and rise. */
  .float { --x: -50%; position: absolute; left: 50%; top: calc(14% + var(--i) * 30px); z-index: 6; display: inline-flex; align-items: center; gap: 4px;
    white-space: nowrap; pointer-events: none; text-shadow: 0 2px 6px #000, 0 0 2px #000; animation: rise 1.5s cubic-bezier(.2, .7, .3, 1) forwards; }
  .float b { font-size: 24px; font-weight: 800; letter-spacing: -.02em; font-variant-numeric: tabular-nums; }
  .float small { font-size: 11.5px; font-weight: 650; opacity: .9; }
  .float.hit b, .float.hurt b { color: #ff9a8a; }
  .float.crit b { color: #ffd36b; font-size: 30px; }
  .float.heal { color: #8fdc7a; }
  .float.miss { color: var(--ink); }
  .float.miss b { font-size: 18px; }
  .float.tag b, .float.stand b, .float.sleep b { font-size: 15px; color: #ffe9a0; }
  .float.sleep, .float.sleep b { color: #c9bcff; }
  .edge { display: inline-grid; place-items: center; width: 19px; height: 19px; border-radius: 50%; }
  .edge.up { background: #8fdc7a; color: #10220c; }
  .edge.down { background: #ff8f8f; color: #2a0d0d; }
  @keyframes rise { 0% { opacity: 0; transform: translate(var(--x), 6px) scale(.8); } 8% { opacity: 1; transform: translate(var(--x), 0) scale(1.1); }
    20% { transform: translate(var(--x), -3px) scale(1); } 78% { opacity: 1; } 100% { opacity: 0; transform: translate(var(--x), -30px); } }

  .banner { position: absolute; left: 50%; top: 46%; z-index: 5; transform: translate(-50%, -50%); padding: 10px 22px; border-radius: 6px;
    font-size: 22px; font-weight: 760; letter-spacing: -.02em; white-space: nowrap; pointer-events: none;
    background: color-mix(in srgb, var(--panel) 88%, transparent); border: 1px solid var(--stroke); box-shadow: 0 16px 40px #0006;
    animation: banner .5s cubic-bezier(.3, .7, .3, 1.2); }
  .banner.dawn { color: #ffcf8a; border-color: #ffb35c88; }
  .banner.boss { color: #ffd0c2; border-color: #ff8a5c88; }
  .banner.won { color: #ffd36b; font-size: 30px; }
  .banner.lost { color: #c9bcff; font-size: 30px; }
  @keyframes banner { from { opacity: 0; transform: translate(-50%, -30%) scale(.9); } }
  .dawn-light { position: absolute; inset: 0; z-index: 2; pointer-events: none;
    background: radial-gradient(ellipse 90% 70% at 50% 110%, #ffcf8a66, #ff9a5c22 50%, transparent 75%);
    animation: dawn 1.05s ease-in-out forwards; }
  @keyframes dawn { 0% { opacity: 0; } 35% { opacity: 1; } 100% { opacity: 0; } }
  .said { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }

  /* ---- The console: the text box beside the commands ---- */
  .console { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 480px); align-items: stretch; border-top: 1px solid var(--stroke); min-width: 0; }
  .talk { position: relative; display: flex; flex-direction: column; justify-content: center; gap: 8px; min-height: 120px; padding: 18px var(--gutter);
    border-inline-end: 1px solid var(--stroke); background: color-mix(in srgb, var(--ink) 3%, transparent); }
  .talk.live { cursor: pointer; }
  .line { margin: 0; font-size: clamp(17px, 1.8vw, 22px); font-weight: 560; letter-spacing: -.015em; line-height: 1.35; overflow-wrap: break-word; }
  .line b { font-weight: 720; margin-inline-end: 4px; }
  .facts { display: flex; align-items: center; gap: 12px; font-size: 12.5px; color: var(--dim); }
  .skip { position: absolute; inset-inline-end: 12px; bottom: 10px; display: inline-flex; align-items: center; gap: 6px; padding: 5px 10px; border-radius: 99px;
    font-size: 12.5px; color: var(--dim); border: 1px solid var(--stroke); }
  .skip:hover { color: var(--ink); }
  .panel { display: grid; gap: 10px; align-content: start; padding: 14px var(--gutter) 14px 16px; }
  .panel.quiet { opacity: .55; pointer-events: none; }
  .moves { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
  .swap { position: relative; display: flex; align-items: center; justify-content: center; gap: 8px; min-height: 46px; border-radius: 10px;
    font-size: 15px; font-weight: 640; border: 1px solid var(--stroke); color: var(--ink); background: color-mix(in srgb, var(--ink) 5%, transparent); }
  .swap:enabled:hover { border-color: var(--ink); }
  .swap:disabled { opacity: .45; cursor: not-allowed; }
  .swap:focus-visible { outline: 2px solid var(--ink); outline-offset: 2px; }
  .count { min-width: 20px; height: 20px; padding: 0 6px; border-radius: 99px; display: grid; place-items: center; font-size: 12px; font-weight: 720;
    color: var(--background); background: var(--ink); }
  .count:empty { display: none; }
  .bench-list { display: grid; gap: 8px; }
  .list-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 36px; }
  .list-head b { font-size: 15px; font-weight: 680; }
  .back { min-height: 36px; border-radius: 9px; }
  .row { display: grid; grid-template-columns: 52px minmax(0, 1fr) auto; align-items: center; gap: 12px; padding: 8px 14px 8px 8px; text-align: start; color: var(--ink);
    border-radius: 10px; border: 1px solid color-mix(in srgb, var(--c) 38%, var(--stroke)); border-inline-start: 5px solid var(--c);
    background: linear-gradient(160deg, color-mix(in srgb, var(--c) 14%, var(--panel)), var(--panel) 70%); }
  .row:enabled:hover { border-color: var(--c); }
  .row:focus-visible { outline: 2px solid var(--ink); outline-offset: 2px; }
  .row:disabled { cursor: not-allowed; }
  .row.down { opacity: .5; filter: grayscale(.7); }
  .row .meta { display: grid; gap: 5px; min-width: 0; }
  .row .line1 { display: flex; align-items: center; gap: 9px; flex-wrap: wrap; }
  .row .line1 b { font-size: 15px; font-weight: 680; }
  .row .go { font-size: 13px; font-weight: 650; color: color-mix(in srgb, var(--c) 70%, var(--ink)); white-space: nowrap; }
  .row.down .go { color: var(--dim); font-weight: 500; font-style: italic; }

  /* ---- Results ---- */
  .result { display: grid; grid-template-columns: minmax(220px, 1fr) minmax(220px, 1.1fr) auto; align-items: center; gap: 16px 30px;
    padding: 18px var(--gutter) 20px; border-top: 1px solid var(--stroke); }
  .verdict { display: flex; align-items: center; gap: 14px; min-width: 0; }
  .seal { flex: none; width: 48px; height: 48px; display: grid; place-items: center; border-radius: 50%; }
  .won .seal { color: #2a1d00; background: radial-gradient(circle at 35% 30%, #fff3c4, #ffcf6a 60%, #e0a33a); }
  .lost .seal { color: #1d1636; background: radial-gradient(circle at 35% 30%, #ece6ff, #b9a6ff 60%, #7d6bd0); }
  .verdict h3 { font-size: 22px; font-weight: 720; letter-spacing: -.025em; }
  .verdict p { color: var(--dim); font-size: 13px; line-height: 1.45; }
  .earned { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; font-size: 13px; }
  .earned li { display: flex; align-items: center; gap: 8px; }
  .earned b { font-weight: 720; font-variant-numeric: tabular-nums; min-width: 3ch; }
  .earned .total { padding-top: 6px; border-top: 1px solid var(--stroke); }
  .earned .aside { align-items: flex-start; color: color-mix(in srgb, #ffb35c 70%, var(--ink)); line-height: 1.4; }
  .earned .aside :global(svg) { margin-top: 1px; }
  .earned .xp-row { padding-top: 4px; color: color-mix(in srgb, var(--accent, #b9a6ff) 78%, var(--ink)); }
  .earned .xp-gain { color: var(--ink); }
  .evo-strip { grid-column: 1 / -1; display: flex; flex-wrap: wrap; gap: 10px; }
  .evo-card { display: flex; align-items: center; gap: 12px; padding: 10px 16px 10px 10px; border-radius: 16px;
    border: 1px solid color-mix(in srgb, #ffcf6a 55%, var(--stroke));
    background: linear-gradient(135deg, color-mix(in srgb, #ffcf6a 16%, var(--surface)), color-mix(in srgb, #b9a6ff 16%, var(--surface)));
    animation: evo-pop .55s cubic-bezier(.25, 1.4, .4, 1); }
  .evo-glow { display: grid; place-items: center; filter: drop-shadow(0 0 12px #ffcf6a88); }
  .evo-card strong { display: block; font-size: 14px; font-weight: 720; color: var(--ink); }
  .evo-card span:not(.evo-glow) { font-size: 12.5px; color: var(--dim); font-variant-numeric: tabular-nums; }
  @keyframes evo-pop { 0% { opacity: 0; transform: scale(.88) translateY(8px); } 100% { opacity: 1; transform: scale(1) translateY(0); } }
  .next { display: flex; flex-direction: column; gap: 8px; }
  .next .action { min-height: 42px; border-radius: 11px; padding: 0 18px; font-size: 13.5px; white-space: nowrap; }
  .next .primary { background: var(--ink); color: var(--background); border-color: transparent; font-weight: 640; }
  .next .primary:enabled:hover { background: var(--accent); }
  .toast { padding: 10px 16px; border-radius: 12px; background: var(--rail, var(--surface)); color: var(--ink); border: 1px solid var(--stroke); box-shadow: 0 10px 30px #0005; font-size: 13px; }
  .danger { background: #c4372f !important; color: #fff !important; border-color: transparent !important; }
  .danger:enabled:hover { background: #d9453c !important; }
  .leave-text { color: var(--dim); line-height: 1.5; }

  @container adventure (max-width: 900px) {
    .result { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
    .next { grid-column: 1 / -1; flex-direction: row; flex-wrap: wrap; }
    .next .action { flex: 1; }
    .console { grid-template-columns: minmax(0, 1fr); }
    .talk { min-height: 84px; padding-block: 14px; border-inline-end: 0; border-bottom: 1px solid var(--stroke); }
    .panel { padding-inline: var(--gutter); }
  }
  @container adventure (max-width: 560px) {
    .top { gap: 8px 14px; padding-block: 10px; }
    .gauges { justify-content: flex-start; gap: 6px 14px; order: 3; flex-basis: 100%; }
    .result { grid-template-columns: minmax(0, 1fr); gap: 14px; }
  }

  /* ---- Touch screens: the phone app's page styles every <header> as its own top bar; this one is the battle's. ---- */
  .touch .top { position: static; height: auto; margin: 0; justify-content: normal; -webkit-app-region: no-drag; }
  .touch .action.primary { width: auto; height: auto; box-shadow: none; }

  /* ---- Compact (a phone, or a narrow window): the plates sit beside the art, the benches under the names ---- */
  .compact { --gutter: 16px; }
  .compact .field { padding: 8px var(--gutter) 6px; }
  .compact .zone { gap: 8px; }
  .compact .plate { flex: 1 1 0; max-width: 58%; padding: 8px 11px 8px; gap: 5px; }
  .compact .under { padding-top: 5px; min-height: 0; }
  .compact .foe .spot, .compact .me .spot { padding-inline: 0; flex: none; }
  .compact .name { font-size: 16px; }
  .compact .float b { font-size: 20px; }
  .compact .float.crit b { font-size: 25px; }
  .compact .float { padding: 1px 9px; border-radius: 999px; background: color-mix(in srgb, #0b0a12 78%, transparent); box-shadow: 0 2px 10px #0006; }
  .compact .banner { font-size: 18px; white-space: normal; text-align: center; max-width: 86%; }
  .compact .banner.won, .compact .banner.lost { font-size: 26px; }
  .compact .console { grid-template-columns: minmax(0, 1fr); }

  /* The phone: the command panel sits at the thumb's end of the screen, the text box a line above it. Hairlines
     run edge to edge, words keep the gutter. */
  .thumb .top { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 6px 12px;
    padding: calc(8px + var(--inset-top, 0px)) var(--gutter) 10px; }
  .thumb .where { grid-area: 1 / 1; }
  .thumb .where .whole { white-space: nowrap; }
  .thumb .where b { font-size: 17px; }
  .thumb .exits { grid-area: 1 / 2; margin: 0; }
  .thumb .exits .action { min-height: 44px; padding: 0 12px; border-radius: 10px; font-size: 13.5px; }
  .thumb .exits .help { min-width: 44px; padding: 0; }
  .thumb .exits .leave[aria-label] { min-width: 44px; padding: 0; }
  .thumb .gauges { grid-area: 2 / 1 / 3 / 3; order: 0; flex-basis: auto; justify-content: flex-start; gap: 4px 16px; font-size: 13px; }
  .thumb .talk { min-height: 66px; padding: 12px var(--gutter); }
  .thumb .line { font-size: 17px; }
  .thumb .skip { bottom: 8px; min-height: 32px; }
  .thumb .panel { padding: 10px var(--gutter) calc(12px + var(--inset-bottom, 0px)); }
  .thumb .moves { gap: 8px; }
  .thumb .swap { min-height: 50px; font-size: 16px; }
  .thumb .condition::before { content: ''; position: absolute; inset: -6px -2px; }
  .thumb .mate { padding: 3px; }
  .thumb .mini { width: 40px; }
  .thumb .row { grid-template-columns: 48px minmax(0, 1fr) auto; min-height: 60px; }

  /* The result: the verdict, then each Ray on its own line, then where to go, each band between hairlines. */
  .thumb .result { grid-template-columns: minmax(0, 1fr); gap: 0; padding: 0 0 calc(12px + var(--inset-bottom, 0px)); }
  .thumb .verdict { padding: 14px var(--gutter); }
  .thumb .seal { width: 44px; height: 44px; }
  .thumb .verdict h3 { font-size: 21px; }
  .thumb .verdict p { font-size: 14px; }
  .thumb .earned { gap: 0; font-size: 14px; }
  .thumb .earned li { padding: 10px var(--gutter); border-top: 1px solid var(--stroke); }
  .thumb .earned .total { padding-top: 10px; }
  .thumb .earned:empty { display: none; }
  .thumb .next { grid-column: auto; flex-direction: row-reverse; flex-wrap: wrap; gap: 8px; padding: 12px var(--gutter) 0; border-top: 1px solid var(--stroke); }
  .thumb .next .action { flex: 1 1 140px; width: auto; min-height: 48px; padding: 6px 14px; font-size: 15px; white-space: normal; }
  /* A tap leaves :hover behind on a phone: the buttons keep their own colours. */
  .touch .next .primary:enabled:hover { background: var(--ink); color: var(--background); }

  @media (max-height: 700px) {
    .thumb .talk { min-height: 54px; padding-block: 8px; }
    .thumb .line { font-size: 16px; }
  }
  @media (prefers-reduced-motion: reduce) {
    .float { animation: fade 1.1s ease forwards; }
    .banner, .stand { animation: none; }
    .down .figure { animation: none; opacity: 0; }
    .dawn-light { animation: fade 1s ease forwards; }
    @keyframes fade { 0%, 80% { opacity: 1; transform: translate(var(--x, 0), 0); } 100% { opacity: 0; transform: translate(var(--x, 0), 0); } }
  }
</style>

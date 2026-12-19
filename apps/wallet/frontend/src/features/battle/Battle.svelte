<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Swords from '@lucide/svelte/icons/swords';
  import Shield from '@lucide/svelte/icons/shield';
  import Heart from '@lucide/svelte/icons/heart';
  import Zap from '@lucide/svelte/icons/zap';
  import Sunrise from '@lucide/svelte/icons/sunrise';
  import DoorOpen from '@lucide/svelte/icons/door-open';
  import FastForward from '@lucide/svelte/icons/fast-forward';
  import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import Trophy from '@lucide/svelte/icons/trophy';
  import MapIcon from '@lucide/svelte/icons/map';
  import Layers from '@lucide/svelte/icons/layers';
  import Info from '@lucide/svelte/icons/info';
  import MoonStar from '@lucide/svelte/icons/moon-star';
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
  import type { Template } from '../../labels.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Action, Result } from '../../services/messages.ts';
  import Orien from '../pets/Orien.svelte';
  import type { Stage as Level } from '../pets/orien.ts';
  import BattleCard from './BattleCard.svelte';
  import ClassTag from './ClassTag.svelte';
  import StatusIcon from './StatusIcon.svelte';
  import Stray from './Stray.svelte';
  import { tip } from './tip.ts';
  import {
    BOSS_TEXTS, CLASS_COLOURS, LINE, STATUS_NAMES, STATUS_TEXTS, apply, costNow, dawnBite, energyLeft, failure, fighterAt,
    skyName, unplayable,
    type BattleEvent, type BattleResponse, type Card, type Fighter, type HandCard, type Shown, type Sky, type StatusKey,
    type Trait,
  } from './battle.ts';

  // One battle: your Oriens on the left facing the Strays on the right, the
  // front of each line nearest the middle. Pick cards from the hand, in
  // order, and Fight; the Market plays the round and answers what happened,
  // which plays out here event by event before the new state shows. When
  // it ends, what it paid and where to go next.
  let { response, act, cards, traits, sky, chapterName, map, again, next, starting = false, touch = false }: {
    response: BattleResponse; act: <A extends Action>(action: A) => Promise<Result<A['kind']>>;
    cards: Card[]; traits: Trait[]; sky: Sky; chapterName: string;
    map: () => void; again: () => void; next: (at: { chapter: number; stage: number }) => void; starting?: boolean;
    /** On a phone: laid out for a thumb. */
    touch?: boolean;
  } = $props();
  const { t, tr, format, join } = display();

  // Class names stay clear of the phone page's own (.status, .note), which would otherwise style these.
  type Tone = 'hit' | 'crit' | 'shield' | 'heal' | 'miss' | 'tag' | 'stand' | 'sleep' | 'hurt';
  type Floater = { id: number; at: string; text: string; tone: Tone; lane: number; note?: string; edge?: -1 | 0 | 1 };

  let current = $state.raw<BattleResponse>(untrack(() => response));
  let shown = $state.raw<Shown>(view(untrack(() => response)));
  let queued = $state.raw<HandCard[]>([]);
  let picked = $state.raw(new Set<number>());
  let playing = $state(false);
  let sending = $state(false);
  let notice = $state('');
  let hint = $state('');
  let leaving = $state<'ask' | 'busy'>();
  let floaters = $state.raw<Floater[]>([]);
  let acting = $state('');
  let played = $state.raw<{ at: string; card: Card }>();
  let banner = $state.raw<{ text: string; kind: 'round' | 'dawn' | 'boss' | 'won' | 'lost' }>();
  let dawnLight = $state(false);
  let energyNote = $state('');
  let drawNote = $state('');
  let said = $state('');
  let width = $state(0);
  let height = $state(0);
  let room = $state(0);
  let tags = $state<Record<string, number>>({});
  let handBox = $state<HTMLElement>();
  let handHold = $state(0);
  let field = $state<HTMLElement>();
  let skipping = false, disposed = false, serial = 0;
  let hurry: (() => void) | undefined;
  const reduced = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  // On a phone the adventure lives in the phone page's full-screen layer (z-index 10000) inside the wallet's
  // root; the Leave dialog, lifted to that root, goes above it (and so do the tips and the toast, below).
  const ABOVE_PHONE_LAYER = 10050;
  const weatherIcons = { clear: Sun, wind: Wind, rain: Drizzle, fog: Fog, storm: Lightning, snow: Snowflake };

  function view(r: BattleResponse): Shown {
    return { round: r.state.round, energy: r.state.energy, sides: r.state.sides };
  }
  const cardOf = (key: string) => cards.find(card => card.key === key);
  const energyOf = (key: string) => cardOf(key)?.energy ?? 0;
  const traitOf = (eyes: string | null) => eyes ? traits.find(trait => trait.eyes === eyes) : undefined;
  const board = $derived(current.state);
  const result = $derived(!playing ? current.result : null);
  const left = $derived(energyLeft(board.energy, queued, energyOf));
  const hand = $derived(board.hand.filter(card => !picked.has(card.uid)));
  const narrow = $derived(width > 0 && width < 720);
  // A phone (a touch screen under 720 wide): the teams face each other across the screen, front to rear, and
  // the hand and Fight sit under the thumb. Before the field is measured, the window says which it will be.
  const thumb = $derived(touch && (width > 0 ? width < 720 : typeof innerWidth === 'number' && innerWidth < 720));
  const slim = $derived(thumb && (width || innerWidth) < 380);
  // The field's height, held while a round plays so nothing jumps.
  $effect(() => { if (!playing) room = height; });
  // A short phone (or the result open under the field): health and its numbers share a line, the line between the
  // teams slims down. Judged by the field's height alone, so it never flips back and forth with the art.
  const tight = $derived(thumb && room > 0 && room < 300);
  // The art grows with the room the field has. On a phone two rows of three share the field's height with
  // the tallest nameplate of each row and the line between them; a boss, a quarter wider, still fits its column.
  const plates = $derived(shown.sides.reduce((sum, side, s) => sum + Math.max(0, ...side.map(f => tags[s + ':' + f.slot] ?? 0)), 0));
  function fit(tall: number, wide: number) {
    const rows = (tall - plates - (tight ? 38 : 58)) / 2.12, columns = ((wide - 32) / 3 - 6) / 1.25;
    return Math.floor(Math.max(tight ? 28 : 32, Math.min(108, rows, columns)) / 4) * 4;
  }
  const art = $derived(thumb ? fit(room, width || innerWidth) : narrow ? 50 : Math.round(Math.max(64, Math.min(168, (height - 196) * .7))));
  const dawnAt = $derived(board.dawn);
  const Weather = $derived(sky.night && sky.weather === 'clear' ? Moon : weatherIcons[sky.weather]);

  // Adventure passes a new battle (Try again, Next stage): start over with it.
  $effect(() => {
    const fresh = response;
    untrack(() => {
      if (fresh === current) return;
      skip();
      current = fresh;
      shown = view(fresh);
      queued = [];
      picked = new Set();
      notice = hint = '';
    });
  });

  function reasonOf(card: HandCard) {
    const why = unplayable(card, queued, left, fighterAt(board.sides, 0, card.slot), energyOf);
    if (!why) return '';
    return why.values.length ? format(why.key as Template, ...why.values) : t(why.key);
  }

  function toggle(card: HandCard) {
    if (playing || sending || current.result) return;
    if (queued.some(other => other.uid === card.uid)) {
      queued = queued.filter(other => other.uid !== card.uid);
      hint = '';
      return;
    }
    const why = reasonOf(card);
    if (why) { hint = why; return; }
    hint = '';
    queued = [...queued, card];
  }

  async function fight() {
    if (playing || sending || current.result) return;
    sending = true;
    notice = hint = '';
    const before = current, picks = queued.map(card => card.uid);
    try {
      const answer = await act({ kind: 'battleround', id: before.id, round: before.state.round, picks });
      if (disposed) return;
      // The played cards leave the hand; on a phone it keeps its height until the round is over.
      handHold = handBox?.offsetHeight ?? 0;
      picked = new Set(picks);
      queued = [];
      sending = false;
      await play(before, answer);
    } catch (error) {
      if (disposed) return;
      notice = failure(error);
      // The round may have been played after all: show the battle as the Market has it.
      if (error === 'unconfirmed' || (typeof error === 'string' && error.startsWith('That round was already played'))) await resync();
    } finally { sending = false; }
  }

  async function resync() {
    try {
      const answer = await act({ kind: 'battle', id: current.id });
      if (disposed) return;
      current = answer;
      shown = view(answer);
      queued = [];
      picked = new Set();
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
      queued = [];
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
    field?.querySelector(`[data-at="${at}"] .art`)?.animate(frames, { duration, easing: 'cubic-bezier(.3,.7,.3,1)' });
  }

  async function play(before: BattleResponse, answer: BattleResponse) {
    playing = true;
    skipping = false;
    let now = view(before);
    shown = now;
    for (const event of answer.log) {
      if (disposed) return;
      const was = now;
      now = apply(now, event);
      shown = now;
      await step(event, was);
      if (skipping) break;
    }
    floaters = [];
    acting = '';
    played = undefined;
    banner = undefined;
    dawnLight = false;
    energyNote = '';
    current = answer;
    shown = view(answer);
    picked = new Set();
    handHold = 0;
    playing = false;
    skipping = false;
    if (answer.result) said = answer.result.outcome === 'won' ? t('Won') : t('Lost');
  }

  async function step(event: BattleEvent, was: Shown) {
    const nameAt = (side: number, slot: number) => {
      const fighter = fighterAt(was.sides, side, slot);
      return fighter ? side ? tr(fighter.name) : fighter.name : '';
    };
    switch (event.t) {
      case 'round':
        banner = { text: format('Round {0}', event.n), kind: 'round' };
        said = banner.text;
        acting = '';
        played = undefined;
        await pause(720);
        banner = undefined;
        return;
      case 'play': {
        const card = cardOf(event.card);
        const at = event.side + ':' + event.slot;
        acting = at;
        played = card && { at, card };
        said = format('{0} plays {1}', nameAt(event.side, event.slot), card ? tr(card.name) : '');
        motion(at, [{ transform: 'none' }, { transform: `translateX(${event.side ? -16 : 16}px) scale(1.04)` }, { transform: 'none' }], 420);
        return pause(560);
      }
      case 'shield':
        float(event.side, event.slot, '+' + event.amount, 'shield');
        return pause(360);
      case 'hit': {
        const at = event.side + ':' + event.slot;
        float(event.side, event.slot, '−' + event.damage, event.crit ? 'crit' : 'hit',
          event.crit ? t('Critical hit') : undefined, event.edge);
        if (event.blocked > 0) setTimeout(() => float(event.side, event.slot, format('Shield took {0}', event.blocked), 'shield'), reduced ? 0 : 140);
        motion(at, [{ transform: 'none' }, { transform: 'translateX(-7px) rotate(-3deg)' }, { transform: 'translateX(6px) rotate(2deg)' }, { transform: 'none' }], 360);
        said = format('{0} takes {1}', nameAt(event.side, event.slot), event.damage);
        return pause(event.crit ? 720 : 600);
      }
      case 'miss':
        float(event.side, event.slot, t('Missed'), 'miss', t(STATUS_NAMES[event.why]));
        motion(event.side + ':' + event.slot, [{ transform: 'none' }, { transform: `translateX(${event.side ? 14 : -14}px)` }, { transform: 'none' }], 380);
        return pause(520);
      case 'hurt': {
        const why = { burn: t('Burn'), dawn: t('Dawn'), reflect: t('Reflect'), splash: t('Splash') }[event.why];
        float(event.side, event.slot, '−' + event.damage, 'hurt', why);
        return pause(event.why === 'dawn' ? 260 : 440);
      }
      case 'heal':
        float(event.side, event.slot, '+' + event.amount, 'heal');
        return pause(440);
      case 'status':
        if (!event.on) return pause(60);
        float(event.side, event.slot, t(STATUS_NAMES[event.status]), 'tag');
        return pause(360);
      case 'stand':
        float(event.side, event.slot, event.why === 'second_wind' ? t('Second wind') : t('Last stand'), 'stand');
        said = format('{0} stands with 1 health', nameAt(event.side, event.slot));
        return pause(720);
      case 'sleep': {
        const name = nameAt(event.side, event.slot);
        said = event.side ? format('{0} calmed down', name) : format('{0} fell asleep', name);
        float(event.side, event.slot, event.side ? t('Calmed') : t('Asleep'), 'sleep');
        return pause(780);
      }
      case 'boss': {
        const name = nameAt(event.side, event.slot);
        banner = { text: event.what === 'split' ? format('{0} strikes twice', name) : format('{0} turns back time', name), kind: 'boss' };
        said = banner.text;
        if (event.what === 'rewind') float(event.side, event.slot, String(event.hp), 'heal');
        await pause(980);
        banner = undefined;
        return;
      }
      case 'dawn':
        banner = { text: format('Dawn: {0} to everyone standing', event.damage), kind: 'dawn' };
        said = banner.text;
        dawnLight = true;
        await pause(1050);
        banner = undefined;
        dawnLight = false;
        return;
      case 'energy':
        energyNote = format('+{0} energy', event.gained);
        setTimeout(() => energyNote = '', 1400);
        return pause(380);
      case 'draw':
        drawNote = event.count === 1 ? t('Drew a card') : format('Drew {0} cards', event.count);
        setTimeout(() => drawNote = '', 2600);
        return pause(300);
      case 'end':
        acting = '';
        played = undefined;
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
    if (event.defaultPrevented || leaving) return;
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
  $effect(() => {
    if (!hint) return;
    const timer = setTimeout(() => hint = '', 3500);
    return () => clearTimeout(timer);
  });

  const ending = $derived.by(() => {
    if (!result) return '';
    if (result.outcome === 'lost') return t('Your Oriens are resting. They’re fine, and you can try again any time.');
    if (current.chapter === 3 && current.stage === 10) return t('You made it all the way back to launch day. Every checkpoint is calm.');
    return format(result.first_clear ? '{0} is calm again. The way ahead is open.' : '{0} is calm again.', tr(current.stage_name));
  });
</script>

{#snippet fighter(f: Fighter, side: 0 | 1)}
  {@const at = side + ':' + f.slot}
  {@const look = f.look}
  {@const trait = traitOf(f.eyes)}
  {@const health = Math.max(0, Math.min(100, 100 * f.hp / Math.max(1, f.max_hp)))}
  <div class="fighter s{Math.min(2, f.slot)}" class:asleep={f.asleep} class:acting={acting === at} class:boss={!!f.boss} data-at={at}
    style:--c={CLASS_COLOURS[f.class]}>
    <div class="art">
      {#if look.kind === 'orien'}
        <Orien seed={look.seed} stage={look.stage as Level} outfit={look.outfit} size={art} mood={f.asleep ? 'asleep' : undefined}/>
      {:else}
        <Stray {look} size={art} asleep={f.asleep}/>
      {/if}
      {#if played?.at === at}
        <span class="played" style:--k={CLASS_COLOURS[played.card.class]}>
          <span class="gem">{played.card.energy}</span>{tr(played.card.name)}
        </span>
      {/if}
      {#each floaters.filter(item => item.at === at) as item (item.id)}
        <span class="float {item.tone}" style:--i={item.lane % 4}>
          {#if item.edge === 1}<span class="edge up" title={t('Strong hit')}><ArrowUp size={13} strokeWidth={2.6}/></span>{/if}
          {#if item.edge === -1}<span class="edge down" title={t('Weak hit')}><ArrowDown size={13} strokeWidth={2.6}/></span>{/if}
          {#if item.tone === 'shield'}<Shield size={14} strokeWidth={2.4}/>{/if}
          {#if item.tone === 'heal'}<Heart size={14} strokeWidth={2.4}/>{/if}
          {#if item.tone === 'sleep'}<MoonStar size={14} strokeWidth={2.4}/>{/if}
          <b>{item.text}</b>
          {#if item.note}<small>{item.note}</small>{/if}
        </span>
      {/each}
    </div>
    <div class="info" bind:clientHeight={tags[at]}>
      <small class="place">{t(LINE[f.slot] ?? 'Rear')}</small>
      <!-- On a phone the class's sign leads the name, and the line under it only comes for a trait or a boss. -->
      <b class="name">{#if thumb}<span class="sign"><ClassTag of={f.class} size={13} bare/></span>{/if}{side ? tr(f.name) : f.name}</b>
      {#if !thumb || trait || f.boss}
        <span class="sub">
          {#if !thumb}<ClassTag of={f.class} size={12} bare={narrow}/>{/if}
          {#if trait}<span class="trait" tabindex="-1" use:tip={tr(trait.text)}>{tr(trait.name)}</span>{/if}
          {#if f.boss}<span class="trait boss-rule" tabindex="-1" use:tip={t(BOSS_TEXTS[f.boss])}>{t('Boss')}</span>{/if}
        </span>
      {/if}
      {#if look.kind === 'orien'}<span class="lent">{look.owner ? format('Borrowed from {0}', look.owner.name) : t('Your Orien')}</span>{/if}
      <span class="life">
        <span class="health" role="meter" aria-label={t('Health')} aria-valuemin={0} aria-valuemax={f.max_hp} aria-valuenow={f.hp}
          class:low={health < 34}><i style:width={health + '%'}></i></span>
        <span class="hp">{format('{0} / {1}', f.hp, f.max_hp)}</span>
        {#if f.shield > 0}<span class="shield" tabindex="-1" use:tip={t('Shield')}><Shield size={12} strokeWidth={2.4}/>{f.shield}</span>{/if}
      </span>
      <span class="statuses" class:resting={f.asleep}>
        {#if f.asleep}
          <span class="rest">{side ? t('Calmed') : t('Asleep')}</span>
        {:else}
          {#each f.statuses as status (status.status)}
            <span class="condition" tabindex="-1" use:tip={statusTip(status)} aria-label={statusTip(status)}>
              <StatusIcon status={status.status} size={thumb ? 15 : 13}/>{#if status.rounds}<sup>{status.rounds}</sup>{/if}
            </span>
          {/each}
        {/if}
      </span>
    </div>
  </div>
{/snippet}

{#snippet gauge()}
  {@const energy = playing ? shown.energy : left}
  <span class="energy" role="meter" aria-label={t('Energy')} aria-valuemin={0} aria-valuemax={board.energy_max} aria-valuenow={energy}
    use:tip={format('{0} of {1} energy', energy, board.energy_max)}>
    <Zap size={15} strokeWidth={2.4}/>
    <span class="pips">
      {#each Array(board.energy_max) as _, i}
        <i class:on={i < energy} class:spent={!playing && i >= energy && i < board.energy}></i>
      {/each}
    </span>
    <b>{energy}</b>
    {#if energyNote}<span class="gain">{energyNote}</span>{/if}
  </span>
{/snippet}

<div class="battle" class:night={board.night} class:narrow={narrow && !thumb} class:touch class:thumb class:tight class:playing use:clearance={touch}>
  <header class="top">
    <div class="where">
      <small>{tr(chapterName)} · <span class="whole">{format('Stage {0}', current.stage)}</span></small>
      <b>{tr(current.stage_name)}</b>
    </div>
    <div class="gauges">
      <span class="round">{format('Round {0}', shown.round)}</span>
      {#if !thumb}{@render gauge()}{/if}
      <span class="dawn" class:active={shown.round >= dawnAt} tabindex="-1"
        use:tip={t('From Dawn on, everyone standing loses health at the end of each round, a little more each round, so every battle ends.')}>
        <Sunrise size={15}/>
        {#if shown.round >= dawnAt}{format('Dawn: {0} each round', dawnBite(shown.round, dawnAt))}
        {:else if dawnAt - shown.round === 1}{t('Dawn next round')}
        {:else}{format('Dawn in {0} rounds', dawnAt - shown.round)}{/if}
      </span>
      {#if board.weather}
        <!-- On a phone the sky moves into the tip, so the round, Dawn and the boost share one line. -->
        <span class="boost" tabindex="-1" aria-label={thumb ? tr(skyName(sky)) : undefined}
          use:tip={thumb ? join(tr(skyName(sky)) + ':', t('Fighters of this class, Strays too, deal 5% more damage today.'))
            : t('Fighters of this class, Strays too, deal 5% more damage today.')}>
          {#if !thumb}<Weather size={15}/><span>{tr(skyName(sky))}:</span>{/if}<ClassTag of={board.weather} size={13}/><b>+5%</b>
        </span>
      {/if}
    </div>
    <div class="exits">
      {#if playing && !thumb}
        <button class="action" onclick={skip}><FastForward size={15}/>{t('Skip')}</button>
      {:else if !current.result}
        <!-- On the narrowest phones the door alone, so the stage's name keeps its line; the dialog says what it does. -->
        <button class="action leave" onclick={() => leaving = 'ask'} disabled={sending || playing}
          aria-label={slim ? t('Leave battle') : undefined} title={slim ? t('Leave battle') : undefined}>
          <DoorOpen size={slim ? 18 : 15}/>{#if !slim}{t('Leave battle')}{/if}
        </button>
      {/if}
    </div>
  </header>

  <div class="field" bind:this={field} bind:clientWidth={width} bind:clientHeight={height} style:--art={art + 'px'}>
    <div class="side mine" aria-label={t('Your team')} role="group">
      {#each shown.sides[0] ?? [] as f (f.slot)}{@render fighter(f, 0)}{/each}
    </div>
    <div class="versus" aria-hidden="true">
      {#if !thumb}
        <Swords size={narrow ? 16 : 20}/>
      {:else if playing}
        <span class="call"><b>{banner ? '' : said}</b></span>
      {:else}
        {#each LINE as line (line)}<span><b>{t(line)}</b></span>{/each}
      {/if}
    </div>
    <div class="side theirs" aria-label={t('Stray checkpoints')} role="group">
      {#each shown.sides[1] ?? [] as f (f.slot)}{@render fighter(f, 1)}{/each}
    </div>
    {#if dawnLight}<div class="dawn-light" aria-hidden="true"></div>{/if}
    {#if banner}
      {#key banner}<div class="banner {banner.kind}" aria-hidden="true">{banner.text}</div>{/key}
    {/if}
  </div>
  <p class="said" aria-live="polite">{said}</p>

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
        {#if result.rays.owed > 0}<li class="aside"><Info size={15}/><span>{format('{0} Rays are waiting: they are paid on a later day.', result.rays.owed)}</span></li>{/if}
        {#if result.rays.why}
          <li class="aside"><Info size={15}/><span>{tr(result.rays.why)}</span></li>
        {:else if result.outcome === 'won' && !result.rays.first && !result.rays.goal && !result.rays.paid}
          <li class="aside"><Info size={15}/><span>{t('This stage paid its first win before. Wins here still count toward the daily goal.')}</span></li>
        {/if}
      </ul>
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
    <section class="deck" aria-label={t('Your hand')}>
      <div class="hand-bar">
        {#if !thumb}<span class="title">{t('Your hand')}</span>{/if}
        <span class="supply">
          {#if thumb}{@render gauge()}{/if}
          <span class="piles"><Layers size={14}/>{format('Deck {0} · Discard {1}', board.deck, board.discard)}</span>
        </span>
        <span class="hint" role="status">
          {#if hint}<Info size={14}/>{hint}
          {:else if drawNote}{drawNote}
          {:else if queued.length}{format('{0} cards queued · {1} energy left', queued.length, left)}
          {:else if !playing}{t('Pick cards in the order they should play.')}{/if}
        </span>
        {#if thumb && playing}
          <button class="action fight skip" onclick={skip}><FastForward size={17}/>{t('Skip')}</button>
        {:else}
          <button class="action primary fight" disabled={playing || sending} onclick={fight}>
            <Swords size={thumb ? 18 : 16}/>{sending ? t('Fighting…') : queued.length ? t('Fight') : t('Pass')}
          </button>
        {/if}
      </div>
      <div class="hand" class:quiet={playing} bind:this={handBox} style:min-height={thumb && handHold ? handHold + 'px' : undefined}>
        {#each hand as held (held.uid)}
          {@const card = cardOf(held.card)}
          {#if card}
            {@const order = queued.findIndex(other => other.uid === held.uid) + 1}
            {@const reason = order || playing ? '' : reasonOf(held)}
            <div class="slot">
              <BattleCard {card} cost={costNow(held, queued, energyOf)} owner={fighterAt(board.sides, 0, held.slot)}
                order={order || undefined} muted={!!reason || playing} {reason} compact={thumb} onclick={() => toggle(held)}/>
            </div>
          {/if}
        {:else}
          <p class="empty-hand">{t('No cards in hand. Pass to draw more.')}</p>
        {/each}
      </div>
    </section>
  {/if}
</div>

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
  /* On a phone the tips, the toast and the Leave dialog are lifted out of the phone page's full-screen layer
     (z-index 10000), where the wallet's --rail isn't set either: above it, on the page's surface. */
  :global(body:has(.battle.touch) .battle-tip) { z-index: 10060 !important; background: var(--rail, var(--surface)) !important; }
  :global(body:has(.battle.touch) .toast-place) { z-index: 10060; }
  :global(body:has(.battle.touch) .toast-place.top) { top: calc(12px + var(--safe-top, 0px)); }

  /* ---- Top bar ---- */
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 22px; padding: 12px var(--gutter); border-bottom: 1px solid var(--stroke); }
  .where { display: grid; gap: 1px; min-width: 0; }
  .where small { font-size: 12px; color: var(--dim); }
  .where b { font-size: 16.5px; font-weight: 660; letter-spacing: -.02em; line-height: 1.2; }
  .gauges { flex: 1; display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 8px 20px; font-size: 13px; }
  .round { font-weight: 680; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .energy { position: relative; display: inline-flex; align-items: center; gap: 7px; color: #ffd36b; }
  .energy b { color: var(--ink); font-weight: 700; font-variant-numeric: tabular-nums; min-width: 2ch; }
  .pips { display: inline-flex; gap: 3px; }
  .pips i { width: 9px; height: 15px; border-radius: 3px; background: color-mix(in srgb, var(--ink) 11%, transparent); transition: background .2s ease; }
  .pips i.on { background: linear-gradient(180deg, #ffe7a3, #ffc94d); box-shadow: 0 0 6px #ffcf6a55; }
  .pips i.spent { background: transparent; box-shadow: inset 0 0 0 1.5px #ffcf6a99; }
  .energy .gain { position: absolute; left: 50%; top: -6px; transform: translate(-50%, -100%); white-space: nowrap; font-weight: 700; color: #ffd36b;
    animation: rise 1.4s ease-out forwards; }
  .dawn { display: inline-flex; align-items: center; gap: 6px; color: var(--dim); white-space: nowrap; }
  .dawn.active { color: #ffb35c; font-weight: 620; }
  .boost { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
  .boost b { font-weight: 680; }
  .exits { display: flex; gap: 8px; margin-inline-start: auto; }
  .exits .action { white-space: nowrap; }

  /* ---- The field: back, middle, front | front, middle, back ---- */
  .field { position: relative; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: center;
    gap: 0 clamp(8px, 1.6vw, 26px); padding: 14px var(--gutter) 10px; overflow: hidden; }
  .field::before { content: ''; position: absolute; inset: auto 0 0; height: 46%; pointer-events: none;
    background: radial-gradient(ellipse 60% 70% at 50% 100%, color-mix(in srgb, #ffcf6a 9%, transparent), transparent 70%); }
  .night .field::before { background: radial-gradient(ellipse 60% 70% at 50% 100%, color-mix(in srgb, #b9a6ff 12%, transparent), transparent 70%); }
  .side { position: relative; display: flex; align-items: flex-start; justify-content: space-evenly; gap: clamp(6px, 1.2vw, 18px); min-width: 0; }
  .mine { flex-direction: row-reverse; }
  .versus { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 50%; color: var(--dim);
    border: 1px solid var(--stroke); align-self: center; }
  .fighter { position: relative; flex: 1 1 0; max-width: 190px; min-width: 0; display: flex; flex-direction: column; align-items: center; gap: 6px;
    transition: opacity .4s ease, filter .4s ease; }
  /* Every fighter stands on the same ground line, whatever its height. */
  .art { position: relative; display: grid; place-items: end center; height: calc(var(--art) * 1.06); }
  .art::after { content: ''; position: absolute; left: 50%; bottom: -3px; width: 70%; height: 9px; transform: translateX(-50%); border-radius: 50%;
    background: color-mix(in srgb, var(--c) 22%, transparent); filter: blur(4px); z-index: -1; }
  .acting .art::after { background: color-mix(in srgb, var(--c) 55%, transparent); }
  .asleep { opacity: .55; filter: grayscale(.55); }
  .info { display: grid; justify-items: center; gap: 3px; text-align: center; width: 100%; min-width: 0; }
  .place { font-size: 11px; color: var(--dim); }
  .name { font-size: 14px; font-weight: 650; letter-spacing: -.01em; line-height: 1.2; overflow-wrap: anywhere; }
  .sub { display: flex; flex-wrap: wrap; justify-content: center; align-items: center; gap: 2px 8px; font-size: 12px; }
  .trait { color: var(--dim); border-bottom: 1px dotted color-mix(in srgb, var(--dim) 60%, transparent); cursor: help; }
  .boss-rule { color: color-mix(in srgb, var(--c) 75%, var(--ink)); }
  .lent { font-size: 11.5px; color: var(--dim); line-height: 1.25; }
  .life { display: flex; flex-wrap: wrap; align-items: center; justify-content: center; gap: 4px 7px; width: 100%; }
  .health { flex: 1 1 100%; height: 7px; border-radius: 9px; overflow: hidden; background: color-mix(in srgb, var(--ink) 11%, transparent); }
  .health i { display: block; height: 100%; border-radius: 9px; background: linear-gradient(90deg, #79d98a, #a6ead6); transition: width .45s ease; }
  .health.low i { background: linear-gradient(90deg, #ff8a5c, #ffb35c); }
  .hp { font-size: 12px; font-weight: 620; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .shield { display: inline-flex; align-items: center; gap: 3px; padding: 1px 7px 1px 5px; border-radius: 99px; font-size: 11.5px; font-weight: 700;
    color: #bfe9ff; background: color-mix(in srgb, #5fd0ff 18%, transparent); font-variant-numeric: tabular-nums; cursor: default; }
  .statuses { display: flex; flex-wrap: wrap; justify-content: center; gap: 4px; min-height: 22px; }
  .condition { position: relative; display: inline-flex; align-items: center; gap: 1px; padding: 3px 5px; border-radius: 7px; cursor: help;
    background: color-mix(in srgb, var(--ink) 8%, transparent); }
  .condition sup { font-size: 9.5px; font-weight: 700; line-height: 1; }
  .rest { font-size: 11.5px; color: var(--dim); font-style: italic; }

  .played { position: absolute; left: 50%; top: -6px; transform: translate(-50%, -60%); z-index: 3; display: inline-flex; align-items: center; gap: 6px;
    padding: 4px 10px 4px 5px; border-radius: 99px; white-space: nowrap; font-size: 12.5px; font-weight: 650;
    background: color-mix(in srgb, var(--k) 26%, var(--panel)); border: 1px solid color-mix(in srgb, var(--k) 70%, transparent);
    box-shadow: 0 6px 18px #0005; animation: pop .32s cubic-bezier(.3, .7, .3, 1.3); }
  .played .gem { width: 17px; height: 18px; display: grid; place-items: center; font-size: 11px; font-weight: 750; color: #14100a; background: var(--k);
    clip-path: polygon(50% 0, 100% 28%, 100% 72%, 50% 100%, 0 72%, 0 28%); }
  /* A floater rises from its lane; later lanes start lower, so a newer one never catches an older one. */
  .float { --x: -50%; position: absolute; left: 50%; top: calc(24% + var(--i) * 30px); z-index: 6; display: inline-flex; align-items: center; gap: 4px;
    white-space: nowrap; pointer-events: none; text-shadow: 0 2px 6px #000, 0 0 2px #000; animation: rise 1.5s cubic-bezier(.2, .7, .3, 1) forwards; }
  .float b { font-size: 21px; font-weight: 800; letter-spacing: -.02em; font-variant-numeric: tabular-nums; }
  .float small { font-size: 11.5px; font-weight: 650; opacity: .9; }
  .float.hit b, .float.hurt b { color: #ff9a8a; }
  .float.crit b { color: #ffd36b; font-size: 27px; }
  .float.crit small { color: #ffd36b; text-transform: uppercase; letter-spacing: .06em; }
  .float.shield { color: #9fdcff; }
  .float.shield b { font-size: 15px; }
  .float.heal { color: #8fdc7a; }
  .float.miss { color: var(--ink); }
  .float.miss b { font-size: 16px; }
  .float.tag b, .float.stand b, .float.sleep b { font-size: 14px; color: #ffe9a0; }
  .float.sleep { color: #c9bcff; }
  .float.sleep b { color: #c9bcff; }
  .edge { display: inline-grid; place-items: center; width: 18px; height: 18px; border-radius: 50%; }
  .edge.up { background: #8fdc7a; color: #10220c; }
  .edge.down { background: #ff8f8f; color: #2a0d0d; }
  @keyframes rise { 0% { opacity: 0; transform: translate(var(--x), 6px) scale(.8); } 8% { opacity: 1; transform: translate(var(--x), 0) scale(1.1); }
    20% { transform: translate(var(--x), -3px) scale(1); } 78% { opacity: 1; } 100% { opacity: 0; transform: translate(var(--x), -30px); } }
  @keyframes pop { from { opacity: 0; transform: translate(-50%, -20%) scale(.7); } }

  .banner { position: absolute; left: 50%; top: 42%; z-index: 5; transform: translate(-50%, -50%); padding: 10px 22px; border-radius: 14px;
    font-size: 22px; font-weight: 760; letter-spacing: -.02em; white-space: nowrap; pointer-events: none;
    background: color-mix(in srgb, var(--panel) 86%, transparent); border: 1px solid var(--stroke); box-shadow: 0 16px 40px #0006;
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

  /* ---- Hand ---- */
  .deck { border-top: 1px solid var(--stroke); min-width: 0; }
  .hand-bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; padding: 10px var(--gutter) 0; font-size: 12.5px; }
  .hand-bar .title { font-weight: 640; font-size: 13.5px; }
  .supply { display: contents; }
  .piles { display: inline-flex; align-items: center; gap: 5px; color: var(--dim); white-space: nowrap; }
  .hint { flex: 1; min-width: 180px; display: inline-flex; align-items: center; gap: 6px; color: var(--dim); }
  .hint :global(svg) { color: #ffb35c; }
  .fight { min-width: 132px; min-height: 40px; border-radius: 11px; font-size: 14px; font-weight: 640; background: var(--ink); color: var(--background); border-color: transparent; }
  .fight:enabled:hover { background: var(--accent); color: var(--background); }
  .fight:disabled { opacity: .45; }
  .hand { display: grid; grid-auto-flow: column; grid-auto-columns: 158px; gap: 12px; overflow-x: auto; overscroll-behavior-x: contain;
    padding: 20px var(--gutter) 16px; scroll-padding-inline: var(--gutter);
    -webkit-mask-image: linear-gradient(90deg, #000 calc(100% - var(--gutter)), transparent); mask-image: linear-gradient(90deg, #000 calc(100% - var(--gutter)), transparent); }
  .hand.quiet { pointer-events: none; }
  .slot { display: flex; min-height: 196px; }
  .empty-hand { color: var(--dim); font-size: 13px; padding: 30px 0; white-space: nowrap; }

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
  .next { display: flex; flex-direction: column; gap: 8px; }
  .next .action { min-height: 42px; border-radius: 11px; padding: 0 18px; font-size: 13.5px; white-space: nowrap; }
  .next .primary { background: var(--ink); color: var(--background); border-color: transparent; font-weight: 640; }
  .next .primary:enabled:hover { background: var(--accent); }
  .toast { padding: 10px 16px; border-radius: 12px; background: var(--rail, var(--surface)); color: var(--ink); border: 1px solid var(--stroke); box-shadow: 0 10px 30px #0005; font-size: 13px; }
  .danger { background: #c4372f !important; color: #fff !important; border-color: transparent !important; }
  .danger:enabled:hover { background: #d9453c !important; }
  .leave-text { color: var(--dim); line-height: 1.5; }

  /* ---- Narrow: each line stacks, front on top; the hand still scrolls sideways ---- */
  .narrow .field { grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: start; gap: 0 8px; padding-top: 12px; overflow-y: auto; }
  .narrow .side { flex-direction: column; align-items: stretch; justify-content: flex-start; gap: 10px; }
  .narrow .versus { align-self: center; width: 26px; height: 26px; }
  .narrow .fighter { max-width: none; flex: none; display: grid; grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 8px; }
  .narrow .art { width: calc(var(--art) * 1.1); }
  .narrow .theirs .fighter { grid-template-columns: minmax(0, 1fr) auto; }
  .narrow .theirs .fighter .art { order: 2; }
  .narrow .info { justify-items: start; text-align: start; }
  .narrow .theirs .info { justify-items: end; text-align: end; }
  .narrow .sub, .narrow .life, .narrow .statuses { justify-content: flex-start; }
  .narrow .theirs .sub, .narrow .theirs .life, .narrow .theirs .statuses { justify-content: flex-end; }
  .narrow .name { font-size: 13px; }
  .narrow .place, .narrow .lent { display: none; }
  .narrow .sub { font-size: 11.5px; gap: 2px 6px; }
  .narrow .hp { font-size: 11.5px; }
  .narrow .statuses { min-height: 0; }
  /* Narrow: chips and floaters lean toward the middle of the field, so the window's edge never cuts them.
     The card chip sits at the foot of the art and the numbers rise from its head; both get a dark
     backing, since in a row this tight they pass over names and health. */
  .narrow .played { font-size: 11.5px; top: auto; bottom: 0; transform: translateY(35%); animation: none; }
  .narrow .mine .played { left: 0; }
  .narrow .theirs .played { left: auto; right: 0; }
  .narrow .float { top: calc(var(--i) * 22px - 6px); padding: 1px 8px; border-radius: 999px;
    background: color-mix(in srgb, #0b0a12 80%, transparent); box-shadow: 0 2px 10px #0006; }
  .narrow .mine .float { --x: 0%; left: 0; }
  .narrow .theirs .float { --x: -100%; left: 100%; }
  .narrow .float b { font-size: 17px; }
  .narrow .float.crit b { font-size: 21px; }
  .narrow .banner { font-size: 17px; white-space: normal; text-align: center; max-width: 86%; }
  @container adventure (max-width: 900px) {
    .result { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
    .next { grid-column: 1 / -1; flex-direction: row; flex-wrap: wrap; }
    .next .action { flex: 1; }
  }
  @container adventure (max-width: 560px) {
    .top { gap: 8px 14px; padding-block: 10px; }
    .gauges { justify-content: flex-start; gap: 6px 14px; order: 3; flex-basis: 100%; }
    .pips i { width: 7px; height: 13px; }
    .hand { grid-auto-columns: 146px; gap: 10px; }
    .hint { flex-basis: 100%; order: 3; min-width: 0; }
    .fight { margin-inline-start: auto; }
    .result { grid-template-columns: minmax(0, 1fr); gap: 14px; }
  }

  /* ---- Touch screens: the phone app's page styles every <header> as its own top bar; this one is the battle's. ---- */
  .touch .top { position: static; height: auto; margin: 0; justify-content: normal; -webkit-app-region: no-drag; }
  /* …and its .hint and .primary too: no margin, no fixed size, no shadow. */
  .touch .hint { margin: 0; }
  .touch .action.primary { width: auto; height: auto; box-shadow: none; }

  /* ---- Phone: the Strays across the top, your Oriens facing them across the line, front to rear; the hand,
     the energy and Fight under the thumb. Hairlines run edge to edge, words keep the gutter. ---- */
  .thumb { --gutter: 16px; }
  .thumb .top { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 6px 12px;
    padding: calc(8px + var(--inset-top, 0px)) var(--gutter) 10px; }
  .thumb .where { grid-area: 1 / 1; }
  .thumb .where .whole { white-space: nowrap; }
  .thumb .exits .leave[aria-label] { min-width: 44px; padding: 0; }
  .thumb .where b { font-size: 17px; }
  .thumb .exits { grid-area: 1 / 2; margin: 0; }
  .thumb .exits .action { min-height: 44px; padding: 0 12px; border-radius: 10px; font-size: 13.5px; }
  .thumb .gauges { grid-area: 2 / 1 / 3 / 3; order: 0; flex-basis: auto; justify-content: flex-start; gap: 4px 16px; font-size: 13px; }

  /* Centred while there's room to spare; when there isn't (a short screen, the result open), it scrolls from the top. */
  .thumb .field { grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr) auto auto auto minmax(0, 1fr); align-items: stretch;
    gap: 0; padding: 6px var(--gutter) 8px; overflow-x: hidden; overflow-y: auto; }
  .thumb .side { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0; }
  .thumb .theirs { grid-row: 2; align-items: end; }
  .thumb .versus { grid-row: 3; }
  .thumb .mine { grid-row: 4; align-items: start; }
  .thumb .fighter { flex: none; max-width: none; display: flex; flex-direction: column; align-items: center; gap: 4px; padding-inline: 4px; }
  .thumb .theirs .fighter { flex-direction: column-reverse; }
  .thumb .fighter.s0 { grid-column: 1; }
  .thumb .fighter.s1 { grid-column: 2; }
  .thumb .fighter.s2 { grid-column: 3; }
  .thumb .art { width: 100%; }
  .thumb .info { justify-items: center; text-align: center; gap: 3px; }
  /* The line between the teams names the places; who lent an Orien is on the map's team. */
  .thumb .place, .thumb .lent { display: none; }
  .thumb .sub, .thumb .life, .thumb .statuses { justify-content: center; }
  .thumb .name { font-size: 14.5px; overflow-wrap: break-word; }
  .thumb .name .sign { display: inline-flex; vertical-align: -1px; margin-inline-end: 5px; }
  .thumb .sub { font-size: 12.5px; gap: 1px 6px; }
  .thumb .health { height: 6px; }
  .thumb .hp { font-size: 12.5px; }
  /* A shield stands on the other side of the art, the same way. */
  .thumb .shield { position: absolute; z-index: 2; inset-inline-start: 0; padding: 2px 7px 2px 5px; font-size: 12.5px;
    background: color-mix(in srgb, #5fd0ff 22%, var(--panel)); box-shadow: 0 1px 6px #0004; }
  .thumb .mine .shield { top: 2px; }
  .thumb .theirs .shield { bottom: 2px; }
  /* Statuses stand beside the art, on the side nearest the line, so a nameplate never grows mid-round; asleep
     or calmed is said over the art. */
  .thumb .statuses { position: absolute; z-index: 2; inset-inline-end: 0; display: flex; flex-direction: column; align-items: flex-end; gap: 3px;
    min-height: 0; pointer-events: none; }
  .thumb .mine .statuses { top: 2px; }
  .thumb .theirs .statuses { bottom: 2px; flex-direction: column-reverse; }
  .thumb .statuses.resting { inset-inline: 0; align-items: center; }
  .thumb .mine .statuses.resting { top: calc(var(--art) * 1.06 - 26px); }
  .thumb .theirs .statuses.resting { bottom: 6px; }
  .thumb .statuses > * { pointer-events: auto; }
  .thumb .condition { padding: 3px 5px; border-radius: 8px; background: color-mix(in srgb, var(--panel) 82%, transparent); box-shadow: 0 1px 6px #0004; }
  .thumb .rest { padding: 1px 9px; border-radius: 99px; background: color-mix(in srgb, var(--panel) 80%, transparent); font-style: normal; }
  /* Small to see, a thumb to tap: the tip opens from a little around it. */
  .thumb .condition::before { content: ''; position: absolute; inset: -6px -2px; }
  .thumb .condition sup { font-size: 10.5px; }
  .thumb .rest { font-size: 12.5px; }

  /* The line between the teams: front, middle and rear over their columns, and what happens while a round plays. */
  .thumb .versus { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); place-items: stretch; width: auto; height: auto; min-height: 26px;
    margin: 7px calc(-1 * var(--gutter)) 4px; padding: 0 var(--gutter); border: 0; border-radius: 0; color: var(--dim); font-size: 11.5px; letter-spacing: .02em; }
  .thumb .versus > span { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .thumb .versus > span::before, .thumb .versus > span::after { content: ''; flex: 1 1 0; min-width: 10px; height: 1px; background: var(--stroke); }
  .thumb .versus > span:first-child::before { margin-inline-start: calc(-1 * var(--gutter)); }
  .thumb .versus > span:last-child::after { margin-inline-end: calc(-1 * var(--gutter)); }
  .thumb .versus b { flex: none; font-weight: 560; }
  .thumb .versus .call { grid-column: 1 / -1; }
  .thumb .versus .call b { flex: 0 1 auto; color: var(--ink); font-size: 13px; font-weight: 620; letter-spacing: -.01em; text-align: center; line-height: 1.3; }
  .thumb .versus .call b:empty { display: none; }

  /* The card being played shows at the fighter's edge nearest the line; numbers rise from its middle, so they
     pass over the art more than the nameplate. Both stay inside the window: the left column's lean right, the
     right column's lean left. */
  .thumb .played { --y: 30%; top: auto; bottom: 0; transform: translate(-50%, var(--y)); font-size: 12.5px; animation: none; }
  .thumb .mine .played { --y: -20%; top: 0; bottom: auto; }
  .thumb .s0 .played { left: 0; transform: translate(0, var(--y)); }
  .thumb .s2 .played { left: auto; right: 0; transform: translate(0, var(--y)); }
  .thumb .float { top: calc(34% + var(--i) * 25px); padding: 1px 9px; border-radius: 999px;
    background: color-mix(in srgb, #0b0a12 80%, transparent); box-shadow: 0 2px 10px #0006; }
  .thumb .mine .float { top: calc(52% + var(--i) * 25px); }
  .thumb .s0 .float { --x: 0%; left: 0; }
  .thumb .s2 .float { --x: -100%; left: 100%; }
  .thumb .float b { font-size: 19px; }
  .thumb .float.crit b { font-size: 23px; }
  .thumb .float.shield b, .thumb .float.miss b { font-size: 15px; }
  .thumb .float.tag b, .thumb .float.stand b, .thumb .float.sleep b { font-size: 14px; }
  .thumb .banner { top: 50%; font-size: 19px; white-space: normal; text-align: center; max-width: calc(100% - 2 * var(--gutter)); padding: 10px 18px; }
  .thumb .banner.won, .thumb .banner.lost { font-size: 26px; }

  /* The hand: what to do (or what just happened) over the cards; the energy, the piles and Fight under them. */
  .thumb .deck { display: grid; grid-template-columns: minmax(0, 1fr) auto var(--gutter); grid-template-areas: 'hint hint hint' 'hand hand hand' 'supply fight .';
    align-items: center; padding-bottom: calc(10px + var(--inset-bottom, 0px)); }
  .thumb .hand-bar { display: contents; }
  .thumb .hint { grid-area: hint; order: 0; flex-basis: auto; min-width: 0; min-height: calc(8px + 1.4em); padding: 8px var(--gutter) 0; font-size: 13px; line-height: 1.4;
    display: block; }
  .thumb .hint :global(svg) { display: inline-block; vertical-align: -2px; margin-inline-end: 5px; }
  /* Two cards and the edge of a third across the screen: more of the hand is a swipe away. */
  .thumb .hand { grid-area: hand; grid-auto-columns: clamp(158px, 42.5vw, 186px); gap: 10px; padding: 18px var(--gutter) 10px;
    scroll-snap-type: x proximity; }
  .thumb .slot { min-height: 0; scroll-snap-align: start; }
  .thumb .empty-hand { white-space: normal; padding: 16px 0; }
  .thumb .supply { grid-area: supply; display: grid; gap: 3px; justify-items: start; min-width: 0; padding-inline-start: var(--gutter); }
  .thumb .energy { gap: 6px; font-size: 15px; }
  .thumb .energy b { font-size: 16px; }
  .thumb .pips { gap: 3px; }
  .thumb .pips i { width: 8px; height: 16px; }
  .thumb .piles { font-size: 12.5px; white-space: normal; }
  .thumb .fight { grid-area: fight; margin: 0; min-width: 132px; min-height: 50px; padding: 0 22px; border-radius: 12px; font-size: 16px; gap: 8px; }
  .thumb .fight.skip { background: none; color: var(--ink); border: 1px solid var(--stroke); font-weight: 600; }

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
  /* A tap leaves :hover behind on a phone: the buttons keep their own colours. */
  .touch .fight:enabled:hover, .touch .next .primary:enabled:hover { background: var(--ink); color: var(--background); }

  /* Short: health and its numbers on one line, a slimmer line between the teams. */
  .tight .field { padding-block: 4px 6px; }
  .tight .life { flex-wrap: nowrap; gap: 6px; }
  .tight .health { flex: 1 1 auto; min-width: 24px; }
  .tight .hp { font-size: 12px; }
  .tight .versus { min-height: 20px; margin-block: 2px; }
  .tight .top { padding-block: calc(6px + var(--inset-top, 0px)) 8px; row-gap: 4px; }
  .tight .hand { padding-block: 16px 8px; }
  .tight .fight { min-height: 46px; }
  .tight .deck { padding-bottom: calc(6px + var(--inset-bottom, 0px)); }
  .tight .verdict { padding-block: 10px; }
  .tight .earned li { padding-block: 8px; }
  .tight .next { padding-top: 10px; }
  .tight .next .action { min-height: 46px; }
  .tight .result { padding-bottom: calc(8px + var(--inset-bottom, 0px)); }

  /* Where to go: side by side, the way on at the thumb's side; each on its own line when the words need it. */
  .thumb .next { grid-column: auto; flex-direction: row-reverse; flex-wrap: wrap; gap: 8px; padding: 12px var(--gutter) 0; border-top: 1px solid var(--stroke); }
  .thumb .next .action { flex: 1 1 140px; width: auto; min-height: 48px; padding: 6px 14px; font-size: 15px; white-space: normal; }

  @media (prefers-reduced-motion: reduce) {
    .float { animation: fade 1.1s ease forwards; }
    .played, .banner { animation: none; }
    .dawn-light { animation: fade 1s ease forwards; }
    .health i, .pips i, .fighter { transition: none; }
    @keyframes fade { 0%, 80% { opacity: 1; transform: translate(var(--x, 0), 0); } 100% { opacity: 0; transform: translate(var(--x, 0), 0); } }
  }
</style>

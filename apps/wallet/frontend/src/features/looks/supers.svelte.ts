// Super reactions: 5 Rays each, used up, and a prismatic burst on the
// reaction that everyone sees. This keeps what the app needs between
// screens: what the Super switch shows (the price, or Free for the free
// accounts), and which super reactions this app has already played, so a
// burst goes off once, when one is new, and opening an old chat stays calm.
import type { Display } from '../../preferences.svelte.ts';
import type { Label, Template } from '../../labels.ts';
import { SUPER_PRICE, superBurst } from '../../components/superBurst.ts';

/** Where a reaction is. Message ids are only unique within one place. */
export type Place = 'room' | 'dm' | 'group' | 'post';
/** A reaction chip as the Market sends it (messages and posts alike). */
export type Chip = {
  emoji: string; count: number; me?: boolean; mine?: boolean; names?: string[];
  super?: number; super_at?: number; super_me?: boolean;
};
type Status = { free?: boolean; balance?: number; super_price?: number };

/** What the Super switch shows. Unknown until the Rays status is read. */
export const superRays = $state<{ free?: boolean; balance?: number; price: number }>({ price: SUPER_PRICE });

let account: number | null | undefined;
let read: (() => Promise<Status>) | undefined;
let reading = false;

/** Where to read the Rays status from, for the signed-in `viewer`, when the
 *  Super switch first needs it. Another account starts afresh. */
export function superSource(viewer: number | null | undefined, load?: () => Promise<Status>) {
  if (viewer !== account) {
    account = viewer;
    superRays.free = superRays.balance = undefined;
  }
  read = viewer ? load : undefined;
}

/** Takes in a Rays status (Community reads it often) or a super reaction's answer. */
export function learnRays(status: Status) {
  if (typeof status.free === 'boolean') superRays.free = status.free;
  if (typeof status.balance === 'number') superRays.balance = status.balance;
  if (typeof status.super_price === 'number' && status.super_price >= 0) superRays.price = status.super_price;
}

/** Reads the Rays status once, if nothing has told this app yet. */
export function needRays() {
  if (superRays.free !== undefined || reading || !read) return;
  reading = true;
  void read().then(learnRays, () => {}).finally(() => reading = false);
}

/** Has the current account read its Rays status? (Free accounts show Free.) */
export const superPrice = (t: Display['t'], format: Display['format']) =>
  superRays.free ? t('Free') : format('{0} Rays', superRays.price);

// ── Bursts ────────────────────────────────────────────────────────────────

/** Super reactions on screen when a chat or feed opens play only this new. */
const FRESH = 60;
/** Chips remembered, newest last; older ones are forgotten first. */
const KEEP = 600;
const seen = new Map<string, { count: number; at: number }>();
const key = (place: Place, id: number, emoji: string) => place + ':' + id + ':' + emoji;

function note(name: string, value: { count: number; at: number } | undefined) {
  seen.delete(name);
  if (!value) return;
  seen.set(name, value);
  if (seen.size > KEEP) seen.delete(seen.keys().next().value!);
}

/**
 * Before showing your own super reaction (optimistically): gives back what
 * undoes this app's memory of it, for when the Market refuses it, so
 * someone else's later one still bursts.
 */
export function superSending(place: Place, id: number, emoji: string) {
  const name = key(place, id, emoji);
  const before = seen.get(name);
  return () => note(name, before);
}

/** The chip as it shows right after you super react with it, before the Market answers. */
export function boosted(chips: Chip[], emoji: string, you?: string): Chip[] {
  const at = Math.floor(Date.now() / 1000);
  const old = chips.find(chip => chip.emoji === emoji);
  if (!old) return [...chips, { emoji, count: 1, me: true, names: you ? [you] : [], super: 1, super_at: at, super_me: true }];
  return chips.map(chip => chip !== old ? chip : {
    ...chip, me: true, mine: chip.mine === undefined ? undefined : true,
    count: chip.me || chip.mine ? chip.count : chip.count + 1,
    names: chip.me || chip.mine || !you ? chip.names : [...chip.names ?? [], you],
    super: (chip.super ?? 0) + (chip.super_me ? 0 : 1), super_at: at, super_me: true,
  });
}

export type ChipTarget = { place: Place; id: number; emoji: string; super?: number; super_at?: number };

/**
 * On a reaction chip (`use:superChip`): plays the burst there when a super
 * reaction on it is new to this app — one more than last time, or, the
 * first time this chip is seen, one made in the last minute — and the chip
 * is on screen. Everything else is only remembered.
 */
export function superChip(node: HTMLElement, target: ChipTarget) {
  let watch: IntersectionObserver | undefined;
  let wait: ReturnType<typeof setTimeout> | undefined;
  function stop() {
    watch?.disconnect();
    watch = undefined;
    clearTimeout(wait);
  }
  function play() {
    stop();
    if (typeof IntersectionObserver !== 'function') { superBurst(node); return; }
    // After layout, and only where it can be seen, not under a scrolled-away
    // edge. A chat that opens scrolls to its newest messages a moment later,
    // so a new one still bursts if it comes into view within that moment.
    watch = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting && entry.intersectionRatio > 0.5)) return;
      stop();
      superBurst(node);
    }, { threshold: [0, 0.5, 1] });
    watch.observe(node);
    wait = setTimeout(stop, 1200);
  }
  function check({ place, id, emoji, super: count, super_at: at }: ChipTarget) {
    if (!count || !at) return;
    const name = key(place, id, emoji);
    const before = seen.get(name);
    note(name, { count, at: Math.max(at, before?.at ?? 0) });
    if (before ? count > before.count : Date.now() / 1000 - at <= FRESH) play();
  }
  check(target);
  return { update: check, destroy: stop };
}

/** How many people super reacted with a chip, for its tooltip. */
export function superTitle(chip: Chip, format: Display['format'], t: Display['t']) {
  return chip.super ? chip.super === 1 ? t('1 super reaction') : format('{0} super reactions', chip.super) : undefined;
}

/**
 * What to say when the Market refuses a super reaction, in the person's
 * language (`say` is display().format), or undefined for anything else.
 */
export function superProblem(error: unknown, say: Display['format']) {
  const t = (label: Label) => say(label as Template);
  switch (error) {
    case 'super-verify': return say("You can't super react right now: {0}.", t('verify a wallet to earn Rays'));
    case 'super-cant': return say("You can't super react right now: {0}.", t("this account can't earn Rays right now"));
    case 'super-again': return t('You already super reacted with this.');
    case 'super-stays': return t('Super reactions stay.');
    case 'short': {
      const need = superRays.balance === undefined ? 0 : Math.ceil(superRays.price - superRays.balance);
      return need > 0 ? say('You need {0} more ready Rays.', need) : t('You need more Rays for this.');
    }
  }
}

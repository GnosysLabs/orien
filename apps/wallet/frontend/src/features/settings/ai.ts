import type { Label, Template } from '../../labels.ts';
import type { Display } from '../../preferences.svelte.ts';
import type { Act, AiApp, AiState, Done, Progress } from '../../services/ai.ts';
import { priceIn, rateOf, type Money, type Rates } from '../../services/market.ts';
import { grouped, toUnits } from '../../services/staking.ts';
import { engineText } from '../exchange/engine.ts';

type Say = Pick<Display, 'format' | 't' | 'join' | 'pack'>;
const UNIT = 1_000_000_000n;

/** What an order comes to in SOL: as told, or its ORN at its price. */
export function total(act: Act): string | undefined {
  if (act.sol) return act.sol;
  const orn = toUnits(act.orn ?? ''), price = toUnits(act.price ?? '');
  return orn === null || price === null ? undefined : grouped(orn * price / UNIT);
}

/** "Claude wants to place a buy order": the question, before its details. */
export function askTitle(app: string, acts: readonly Act[], { format }: Pick<Say, 'format'>): string {
  const [act] = acts;
  if (acts.length > 1 || !act) return format('{0} wants to make {1} changes', app, acts.length);
  const selling = act.side === 'sell';
  switch (act.kind) {
    case 'buy_order': return format('{0} wants to place a buy order', app);
    case 'sell_order': return format('{0} wants to place a sell order', app);
    case 'buy_now': return format('{0} wants to buy ORN now', app);
    case 'sell_now': return format('{0} wants to sell ORN now', app);
    case 'cancel': return format(selling ? '{0} wants to cancel a sell order' : '{0} wants to cancel a buy order', app);
    case 'reprice': return format(selling ? '{0} wants to change the price of a sell order' : '{0} wants to change the price of a buy order', app);
    case 'post': return format('{0} wants to post to Community', app);
    case 'reply': return format('{0} wants to reply to {1}', app, act.name);
    case 'quote': return format('{0} wants to quote {1}', app, act.name);
    case 'react': return format('{0} wants to react to {1}’s post', app, act.name);
    case 'repost': return format('{0} wants to repost {1}’s post', app, act.name);
    case 'delete_post': return format('{0} wants to delete your post', app);
    case 'upload_video': return format('{0} wants to upload a video', app);
    case 'edit_video': return format('{0} wants to change a video', app);
  }
}

/** `beside`: the same amount in SOL, which is what an order is fixed in, after the person's own money. */
type Line = { label: Label; value: string; beside?: string; strong?: boolean };
type Amount = Pick<Line, 'value' | 'beside'>;

/** SOL, in the money the person has the Exchange in when what a SOL is worth in it is known. */
export type Worth = (sol: string) => Amount;
export const inSol: Worth = sol => ({ value: sol + ' SOL' });
export function worthIn(chosen: Money, rates: Rates, locale?: string): Worth {
  return sol => {
    const units = toUnits(sol);
    return units && rateOf(rates, chosen) ? { value: priceIn(Number(units) / 1e9, chosen, rates, locale), beside: sol + ' SOL' } : inSol(sol);
  };
}

/** The most a post can hold, counted as the Community page counts it. */
export const LONGEST = 500;
export const lettersIn = (text: string) => Array.from(text).length;

/** Words the person may put differently before they go out. */
export const rewordable = (act: Act) => !!act.text && (act.kind === 'post' || act.kind === 'reply' || act.kind === 'quote');

/** Whether words can go out as they are now: only photos stand without any, and never in a quote. */
export const sendable = (act: Act, text: string) =>
  text.trim() ? lettersIn(text.trim()) <= LONGEST : !!act.pictures && act.kind !== 'quote';

/** The figures of an order, one to a line. One that trades at once only knows the worst it can come to. A post has none but its photos, unless their files are shown. */
export function askLines(act: Act, worth: Worth = inSol): Line[] {
  const lines: Line[] = [];
  if (act.pictures) return act.files?.length ? [] : [{ label: 'Photos', value: String(act.pictures) }];
  const [price, sum]: Label[] = act.kind === 'buy_now' ? ['Highest price per ORN', 'You pay at most']
    : act.kind === 'sell_now' ? ['Lowest price per ORN', 'You get at least']
    : [act.was ? 'New price' : 'Price per ORN', 'Total'];
  if (act.orn) lines.push({ label: 'Amount', value: act.orn + ' ORN' });
  if (act.was) lines.push({ label: 'Price now', ...worth(act.was) });
  if (act.price) lines.push({ label: price!, ...worth(act.price), strong: !!act.was });
  const sol = total(act);
  if (sol) lines.push({ label: sum!, ...worth(sol), strong: !act.was });
  return lines;
}

/** What is said on an order's own line when its price is far from what ORN traded at lately. */
export function farLine(act: Act, { format }: Pick<Say, 'format'>, worth: Worth = inSol): string | undefined {
  if (!act.far || !act.recent) return;
  const { value, beside } = worth(act.recent);
  // Kept whole: a price never breaks over two lines.
  const recent = (beside ? `${value} · ${beside}` : value).replaceAll(' ', '\u00a0');
  return format(act.far === 'above' ? 'Far above recent trades, which were about {0}.' : 'Far below recent trades, which were about {0}.', recent);
}

/** One change of a list the person allows as a whole: what it is, and its figures. */
export function listLine(act: Act, d: Pick<Say, 't' | 'format'>, worth: Worth = inSol): { text: string; lines: Line[] } {
  const selling = act.side === 'sell', lines = askLines(act, worth);
  switch (act.kind) {
    case 'buy_order': case 'buy_now': return { text: d.t('Buy ORN'), lines };
    case 'sell_order': case 'sell_now': return { text: d.t('Sell ORN'), lines };
    case 'cancel': return { text: d.t(selling ? 'Cancel sell order' : 'Cancel buy order'), lines };
    case 'reprice': return { text: d.t(selling ? 'Change the price of a sell order' : 'Change the price of a buy order'), lines };
    default: return { text: triedLine({ ...act, text: undefined, emoji: undefined }, d), lines };
  }
}

/** The most a list's new orders can cost and sell: "0.14" SOL and "250" ORN. Left out where there is none. */
export function listTotals(acts: readonly Act[]): { sol?: string; orn?: string } {
  const sum = (kinds: Act['kind'][], amount: (act: Act) => string | undefined) =>
    acts.reduce((all, act) => all + (kinds.includes(act.kind) ? toUnits(amount(act) ?? '') ?? 0n : 0n), 0n);
  const sol = sum(['buy_order', 'buy_now'], total), orn = sum(['sell_order', 'sell_now'], act => act.orn);
  return { sol: sol ? grouped(sol) : undefined, orn: orn ? grouped(orn) : undefined };
}

/** "Placed a buy order: 500 ORN at 0.0039 SOL each": something that was done. */
export function didLine(act: Act, { t, format }: Pick<Say, 't' | 'format'>): string {
  const selling = act.side === 'sell';
  const order = (key: Template) => format(key, act.orn, act.price);
  switch (act.kind) {
    case 'buy_order': return order('Placed a buy order: {0} ORN at {1} SOL each');
    case 'sell_order': return order('Placed a sell order: {0} ORN at {1} SOL each');
    case 'buy_now': return format('Bought {0} ORN for {1} SOL', act.orn, total(act));
    case 'sell_now': return format('Sold {0} ORN for {1} SOL', act.orn, total(act));
    case 'cancel': return order(selling ? 'Cancelled a sell order: {0} ORN at {1} SOL each' : 'Cancelled a buy order: {0} ORN at {1} SOL each');
    case 'reprice': return format(selling ? 'Changed the price of a sell order from {0} to {1} SOL' : 'Changed the price of a buy order from {0} to {1} SOL', act.was, act.price);
    case 'post': return act.text ? format('Posted: “{0}”', act.text) : t('Posted to Community');
    case 'reply': return act.text ? format('Replied to {0}: “{1}”', act.name, act.text) : format('Replied to {0}', act.name);
    case 'quote': return format('Quoted {0}: “{1}”', act.name, act.text);
    case 'react': return format('Reacted {0} to {1}’s post', act.emoji, act.name);
    case 'repost': return format('Reposted {0}’s post', act.name);
    case 'delete_post': return act.text ? format('Deleted your post: “{0}”', act.text) : t('Deleted your post');
    case 'upload_video': return format('Uploaded the video “{0}”', act.text);
    case 'edit_video': return format('Changed the video “{0}”', act.text);
  }
}

/** The same thing when it wasn't done: named, never told as if it had happened. */
export function triedLine(act: Act, { t, format }: Pick<Say, 't' | 'format'>): string {
  const selling = act.side === 'sell';
  const about = (label: Label, ...rest: (string | undefined)[]) => [t(label), ...rest].filter(Boolean).join(' · ');
  switch (act.kind) {
    case 'buy_order': case 'buy_now': return format('Buy {0} ORN for {1} SOL', act.orn, total(act));
    case 'sell_order': case 'sell_now': return format('Sell {0} ORN for {1} SOL', act.orn, total(act));
    case 'cancel': return about(selling ? 'Cancel sell order' : 'Cancel buy order', act.orn && act.orn + ' ORN');
    case 'reprice': return about('Change price', act.orn && act.orn + ' ORN', act.price && act.price + ' SOL');
    case 'post': return about('Post', act.text);
    case 'reply': return about('Reply', act.name, act.text);
    case 'quote': return about('Quote', act.name, act.text);
    case 'react': return about('React', act.emoji, act.name);
    case 'repost': return about('Repost', act.name);
    case 'delete_post': return about('Delete post', act.text);
    case 'upload_video': return about('Upload video', act.text);
    case 'edit_video': return about('Edit video', act.text);
  }
}

/** A line of the log, and why when it wasn't done. */
export function logLine(done: Pick<Done, 'act' | 'ok' | 'why'>, d: Say): { text: string; why?: string } {
  return done.ok ? { text: didLine(done.act, d) }
    : { text: triedLine(done.act, d), why: d.join(d.t('Not done.'), engineText(done.why, d)) };
}

/** Apps this computer has (or that are still connected) and the rest, each in the order they came; and the one set up by hand. */
export function split(apps: readonly AiApp[]): { here: AiApp[]; missing: AiApp[]; other?: AiApp } {
  const named = apps.filter(app => app.id !== 'other');
  return {
    here: named.filter(app => app.found || app.connected), missing: named.filter(app => !app.found && !app.connected),
    other: apps.find(app => app.id === 'other' && app.connected),
  };
}

/** What another app is given to start this wallet's side: one line, and as its settings file has it. */
export const commandLine = ({ command, args }: AiState['line']) =>
  [command, ...args].map(part => /[\s"']/.test(part) ? `"${part.replaceAll('"', '\\"')}"` : part).join(' ');
export const configText = ({ command, args }: AiState['line']) => `{
  "mcpServers": {
    "orien": {
      "command": ${JSON.stringify(command)},
      "args": [${args.map(arg => JSON.stringify(arg)).join(', ')}]
    }
  }
}`;

export type PartState = Progress['parts'][number]['state'];
const stateLabels: Record<PartState, Label> = {
  waiting: 'Waiting', doing: 'In progress', listing: 'Going on the order book', done: 'Done', not: 'Not done.',
};
export const stateLabel = (state: PartState): Label => stateLabels[state];

/**
 * What the changes of one yes come to so far: how many are through, how many weren't made, and the
 * one to name meanwhile: what is being made, or else what is on its way to the order book.
 */
export function progressOf({ parts }: Pick<Progress, 'parts'>) {
  const count = (state: PartState) => parts.filter(part => part.state === state).length;
  const done = count('done'), not = count('not');
  return {
    done, not, all: parts.length, over: done + not === parts.length,
    /** Nothing is left but to wait for the order book. */
    placed: !count('waiting') && !count('doing'),
    now: parts.find(part => part.state === 'doing') ?? parts.find(part => part.state === 'listing') ?? parts.find(part => part.state === 'waiting'),
  };
}

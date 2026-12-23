import type { Label, Template } from '../../labels.ts';
import type { Display } from '../../preferences.svelte.ts';
import type { Act, AiApp, AiState, Allowance, Done } from '../../services/ai.ts';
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
export function askTitle(app: string, act: Act, { format }: Pick<Say, 'format'>): string {
  const selling = act.side === 'sell';
  switch (act.kind) {
    case 'buy_order': return format('{0} wants to place a buy order', app);
    case 'sell_order': return format('{0} wants to place a sell order', app);
    case 'buy_now': return format('{0} wants to buy ORN now', app);
    case 'sell_now': return format('{0} wants to sell ORN now', app);
    case 'cancel': return format(selling ? '{0} wants to cancel a sell order' : '{0} wants to cancel a buy order', app);
    case 'reprice': return format(selling ? '{0} wants to change the price of a sell order' : '{0} wants to change the price of a buy order', app);
  }
}

/** The figures of an order, one to a line. One that trades at once only knows the worst it can come to. */
export function askLines(act: Act): { label: Label; value: string; strong?: boolean }[] {
  const lines: { label: Label; value: string; strong?: boolean }[] = [];
  const [price, sum]: Label[] = act.kind === 'buy_now' ? ['Highest price per ORN', 'You pay at most']
    : act.kind === 'sell_now' ? ['Lowest price per ORN', 'You get at least']
    : [act.was ? 'New price' : 'Price per ORN', 'Total'];
  if (act.orn) lines.push({ label: 'Amount', value: act.orn + ' ORN' });
  if (act.was) lines.push({ label: 'Price now', value: act.was + ' SOL' });
  if (act.price) lines.push({ label: price!, value: act.price + ' SOL', strong: !!act.was });
  const sol = total(act);
  if (sol) lines.push({ label: sum!, value: sol + ' SOL', strong: !act.was });
  return lines;
}

/** "Placed a buy order: 500 ORN at 0.0039 SOL each": something that was done. */
export function didLine(act: Act, { format }: Pick<Say, 'format'>): string {
  const selling = act.side === 'sell';
  const order = (key: Template) => format(key, act.orn, act.price);
  switch (act.kind) {
    case 'buy_order': return order('Placed a buy order: {0} ORN at {1} SOL each');
    case 'sell_order': return order('Placed a sell order: {0} ORN at {1} SOL each');
    case 'buy_now': return format('Bought {0} ORN for {1} SOL', act.orn, total(act));
    case 'sell_now': return format('Sold {0} ORN for {1} SOL', act.orn, total(act));
    case 'cancel': return order(selling ? 'Cancelled a sell order: {0} ORN at {1} SOL each' : 'Cancelled a buy order: {0} ORN at {1} SOL each');
    case 'reprice': return format(selling ? 'Changed the price of a sell order from {0} to {1} SOL' : 'Changed the price of a buy order from {0} to {1} SOL', act.was, act.price);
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

/**
 * A limit as typed, in billionths. "1,000" is a thousand, as the app writes it, but "0,2" is two
 * tenths, as much of the world writes it: read as 2 it would allow ten times what was meant.
 */
export function readLimit(text: string): bigint | null {
  const typed = text.trim();
  if (!typed.includes(',') || /^[1-9]\d{0,2}(,\d{3})+(\.\d*)?$/.test(typed)) return toUnits(typed);
  return /^\d*,\d*$/.test(typed) ? toUnits(typed.replace(',', '.')) : null;
}

/** How much of a limit is used, from 0 to 1. */
export function share(used: string, limit: string): number {
  const a = toUnits(used) ?? 0n, b = toUnits(limit) ?? 0n;
  return a <= 0n ? 0 : b <= 0n || a >= b ? 1 : Number(a * 1000n / b) / 1000;
}

/** Whether the computer will ask for Touch ID or the password: only for allowing more than now. */
export function needsPerson(now: AiState, next: Allowance): boolean {
  if (next.trade === 'off') return false;
  const more = (a: string, b: string) => (toUnits(a) ?? 0n) > (toUnits(b) ?? 0n);
  return now.needsApproval || now.trade === 'off' || (now.trade === 'ask' && next.trade === 'on')
    || more(next.solDay, now.solDay) || more(next.ornDay, now.ornDay);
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

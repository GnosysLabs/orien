import { chatKey, type Chat, type Draft, type EnvelopeConfig, type Message, type Messenger, type Person, type Receipt, type ThreadRow } from '../../services/messages.ts';
import type { StickerMood } from '../pets/stickers.ts';

export type Panel =
  | { kind: 'create' | 'members' | 'details' | 'here' | 'bans' | 'gifs' | 'stickers' | 'gift' | 'wheel' }
  | { kind: 'report'; id: number }
  | { kind: 'profile'; person: Person }
  | { kind: 'link'; url: string }
  | { kind: 'post' | 'envelope'; id: number }
  | { kind: 'photo'; files: string[]; index: number };

/** Send effects for the composer's picker: the ones the Rays shop sells and
 *  whether each is yours, and the shop itself, on its Send effects tab. */
export type Effects = {
  owned(): Promise<{ id: string; price: number; owned: boolean }[]>;
  shop?: () => void;
};

export function personRow(items: ThreadRow[], person: Person): ThreadRow {
  return items.find(row => row.chat.kind === 'direct' && !row.listing && row.peer === person.id) ??
    { name: person.name, picture: person.picture, peer: person.id, chat: { kind: 'person', id: person.id, name: person.name } };
}

export function problem(error: unknown) {
  switch (error) {
    case 'recovery': return 'This looks like a recovery phrase. Keep those words private.';
    case 'blocked': return 'This conversation is blocked.';
    case 'declined': return 'This person isn’t accepting messages from you.';
    case 'slow-down': return 'You’ve reached a limit. Try again later.';
    case 'unconfirmed': return 'The result is uncertain. Refresh this chat before trying again.';
    case 'not-found': return 'This is no longer available.';
    case 'invalid': return 'Check the details and try again.';
    case 'envelope-too-new': return 'Only wallets verified at least 3 days before this red envelope was sent can open it.';
    case 'envelope-link': return 'Link one of your wallets to open red envelopes.';
    case 'envelope-cant': return 'This red envelope can’t be opened.';
    case 'envelope-settling': return 'This red envelope is still arriving. Try again in a moment.';
    case 'envelope-failed': return 'This red envelope didn’t arrive.';
    case 'envelope-own': return 'You can’t open your own red envelope.';
    case 'envelope-other': return 'This red envelope is for someone else.';
    case 'moderated': return 'This message can’t be sent because it looks like it breaks the Orien Network rules. Change the wording and try again.';
    case 'checks-down': return 'Messages can’t be checked right now, so nothing was sent. Try again in a few minutes.';
    case 'name-taken': return 'That name is taken. Try another.';
    case 'name-kept': return 'That name is kept for Orien itself. Pick another.';
    case 'name-shape': return 'A name is 3 to 20 letters, numbers or underscores, with no spaces.';
    case 'pet-hungry': return 'Your Orien hasn’t eaten today. Feed it to chat.';
    case 'pet-ate': return 'Your Orien has already eaten today.';
    case 'pet-soon': return 'It only just ate. Try again a bit later.';
    case 'pet-empty': return 'The pantry is empty. Buy food first.';
    case 'pet-full': return 'The pantry is full.';
    case 'pet-dozing': return 'Every Orien is napping until 00:00 UTC after a very busy day.';
    case 'pet-break': return 'Your Orien needs a break. Talk again tomorrow.';
    case 'pet-have': return 'You already have an Orien.';
    case 'pet-closed': return 'Adopting isn’t open yet. Try again soon.';
    case 'pet-unnamed': return 'Name your Orien first.';
    case 'pet-none': return 'Adopt an Orien first.';
    case 'sticker-pack': return 'Get the Orien sticker pack in the Rays shop.';
    case 'pet-cant': return 'This account can’t have an Orien.';
    case 'rays-cant': return 'Your account can’t use Rays right now.';
    case 'short': return 'You need more Rays for this.';
    // A shout in the group chat, in the Market's own words (they are labels too).
    case 'shout-busy': return 'Someone is shouting right now. Try again when it ends.';
    case 'shout-short': return 'You need more settled Rays to shout.';
    case 'shout-own': return 'You can only shout your own messages.';
    case 'shout-gone': return 'That message is gone.';
    case 'shout-closed': return "Shout isn't open on Orien Network yet.";
    case 'pay-wallet': return 'Pay from one of your verified wallets. Switch wallets, or verify this one in Settings.';
    case 'order-used': return 'That payment number was used for another order. Review the payment again.';
    case 'effect-unowned': return "You don't have that effect yet.";
    case 'effect-unknown': return "That effect isn't in the shop.";
    case 'refused': return 'Orien Network didn’t accept that. Check the details and try again.';
    case 'signed-out': case 'account-changed': case 'locked': return 'Your Orien Network sign-in changed. Reload Messages.';
    default: return 'Couldn’t reach Orien Network. Try again.';
  }
}

export function resetEdit(draft: Draft) {
  if (draft.edit) draft.body = draft.edit.original;
  draft.edit = undefined;
}

export function validDraft(draft: Draft, room: boolean) {
  const text = draft.body.trim();
  return !draft.sending && (text.length > 0 || (!draft.edit && !!(draft.gif || draft.photos?.length))) &&
    Array.from(text).length <= (room ? 500 : 2000) && !/[\u0000-\u0009\u000b-\u001f\u007f-\u009f]/.test(text);
}

// Room media includes its caption. Private chats send words first, then media.
// Advance the draft only for acknowledged parts, even when the next part fails.
// In shout mode the group chat's one message goes as a shout; an edit never does.
// A send effect goes with the first part only, and `onSent` names it there.
export async function deliver(client: Messenger, viewer: number, target: Chat, draft: Draft,
  current: () => boolean, onSent: (chat: Chat, bot: string | boolean | undefined, id: number, receipt: Receipt, effect?: string) => void) {
  let chat = target;
  const room = chat.kind === 'room';
  const body = draft.body.trim();
  if (draft.edit) {
    await client.action(viewer, { kind: 'edit', chat, id: draft.edit.id, body });
    resetEdit(draft);
    return;
  }
  async function post(text: string, pictures?: string[]) {
    if (!current()) throw 'account-changed';
    const gif = !pictures && (room || !text) ? draft.gif : undefined;
    const shout = room && !!draft.shout;
    const effect = draft.effect;
    const receipt = await client.send({ chat, viewer, body: text, replyTo: draft.reply?.id, gif, pictures, ...(shout ? { shout } : {}), ...(effect ? { effect } : {}) });
    if (!receipt.id || (chat.kind === 'person' && !receipt.conversation)) throw 'unconfirmed';
    if (chat.kind === 'person') chat = { kind: 'direct', id: receipt.conversation! };
    if (text) draft.body = '';
    if (pictures) draft.photos = [];
    if (gif) draft.gif = undefined;
    draft.reply = undefined;
    if (shout) draft.shout = undefined;
    draft.effect = undefined;
    onSent(chat, receipt.bot, receipt.id, receipt, effect);
  }
  if (!room && body) await post(body);
  if (draft.photos?.length) {
    const names: string[] = [];
    for (const photo of draft.photos) {
      if (!current()) throw 'account-changed';
      photo.uploaded ??= (await client.action(viewer, { kind: 'upload', data: photo.data })).name;
      if (!photo.uploaded) throw 'unconfirmed';
      names.push(photo.uploaded);
    }
    await post(room ? body : '', names);
  } else if (room || draft.gif) await post(room ? body : '');
}

/** Sends one Orien sticker on its own, as a reply when one is set. Whatever
 *  else the draft holds (words, photos, a GIF) stays there to send after. */
export async function deliverSticker(client: Messenger, viewer: number, target: Chat, draft: Draft, mood: StickerMood,
  current: () => boolean, onSent: (chat: Chat, bot: string | boolean | undefined, id: number, receipt: Receipt) => void) {
  if (!current()) throw 'account-changed';
  const receipt = await client.send({ chat: target, viewer, body: '', replyTo: draft.reply?.id, sticker: mood });
  if (!receipt.id || (target.kind === 'person' && !receipt.conversation)) throw 'unconfirmed';
  draft.reply = undefined;
  onSent(target.kind === 'person' ? { kind: 'direct', id: receipt.conversation! } : target, receipt.bot, receipt.id, receipt);
}

/** Whom a message names. A group message from before the Market sent `mentions`
 *  has none: it names the `members` it writes as @Name, read as the Market reads
 *  them (an @ at the start or after anything but a letter, number, underscore or
 *  @, then 3 to 20 of those). Without `members`, only what the message says. */
export function mentionsOf(message: Pick<Message, 'body' | 'mentions'>, members?: Person[]) {
  if (message.mentions || !members) return message.mentions;
  const names = new Set<string>();
  for (const [, name] of (message.body ?? '').matchAll(/(?:^|[^A-Za-z0-9_@])@([A-Za-z0-9_]+)/g))
    if (name!.length >= 3 && name!.length <= 20) names.add(name!.toLowerCase());
  return members.filter(person => names.has(person.name.toLowerCase()));
}

/** The members to offer after @term in a group: names that start with it, then
 *  names that hold it, everyone else in the group when nothing is typed yet. */
export function mentionChoices(members: Person[], term: string, viewer: number) {
  const find = term.toLowerCase();
  const others = members.filter(person => person.id !== viewer);
  const first = others.filter(person => person.name.toLowerCase().startsWith(find));
  return [...first, ...others.filter(person => !first.includes(person) && person.name.toLowerCase().includes(find))];
}

export function toUnits(value: string) {
  const parts = /^(\d{1,10})(?:\.(\d{1,9}))?$/.exec(value.trim());
  if (!parts) return;
  const n = BigInt(parts[1]! + (parts[2] ?? '').padEnd(9, '0'));
  if (n > 0n && n <= 9223372036854775807n) return n.toString();
}

export function validConfig(config: EnvelopeConfig) {
  return !!config && /^[1-9]\d{0,18}$/.test(config.min_orn) && /^[1-9]\d{0,18}$/.test(config.min_share)
    && Number.isSafeInteger(config.max_shares) && config.max_shares > 0 && config.max_shares <= 100
    && Number.isSafeInteger(config.hours) && config.hours > 0
    && Number.isSafeInteger(config.allowance_per_mille) && config.allowance_per_mille >= 0 && config.allowance_per_mille <= 1000;
}

export function giftTotal(amount: string, shares: number, config: EnvelopeConfig) {
  if (!validConfig(config)) return;
  const units = toUnits(amount);
  if (!units || !Number.isInteger(shares) || shares < 1 || shares > config.max_shares) return;
  const total = BigInt(units);
  if (total < BigInt(config.min_orn) || total < BigInt(shares) * BigInt(config.min_share)) return;
  const payment = total + (total * BigInt(config.allowance_per_mille) + 999n) / 1000n;
  if (payment <= 9223372036854775807n) return payment.toString();
}

export type TranslationSource = Message | NonNullable<Message['reply_to']>;

// Prioritize recent messages and their quotes. Replacing a quote with the
// loaded message keeps its position but uses the current edit and kind.
export function translationSources(messages: Message[]) {
  const sources = new Map<number, TranslationSource>();
  for (let i = messages.length - 1; i >= 0; i--) {
    const message = messages[i]!;
    sources.set(message.id, message);
    const quote = message.reply_to;
    if (quote && !sources.has(quote.id)) sources.set(quote.id, quote);
  }
  return sources;
}

export function canTranslate(source: TranslationSource) {
  return !!source.body && (!source.kind || source.kind === 'text') &&
    (!('created' in source) || (!source.envelope && !source.wheel && !source.wheel_rays && !source.rays && !source.sticker));
}

export function translationKey(chat: Chat, source: TranslationSource, language: string) {
  // Quotes outside loaded history have no edit timestamp. Their excerpt
  // changes when the original is edited, so don't reuse a stale translation.
  // An announcement only says whether it was edited, so key it on its words.
  const version = chat.kind === 'announcements' ? 'text:' + source.body
    : 'created' in source ? source.edited : 'quote:' + source.body;
  return [chatKey(chat), source.id, version, language].join('/');
}

const graphemes = (Intl as unknown as { Segmenter?: new () => { segment(text: string): Iterable<{ segment: string }> } }).Segmenter
  ? new (Intl as unknown as { Segmenter: new () => { segment(text: string): Iterable<{ segment: string }> } }).Segmenter() : undefined;
const emoji = /^(?:\p{Extended_Pictographic}|\p{Regional_Indicator}{2}|[#*0-9]️?⃣)/u;
/** 1 to 3 when the text is only that many emoji, otherwise 0. */
export function emojiCount(text?: string | null): number {
  const clean = String(text ?? '').replace(/\s+/g, '');
  if (!clean || clean.length > 60 || !graphemes) return 0;
  const parts = [...graphemes.segment(clean)].map(part => part.segment);
  return parts.length <= 3 && parts.every(part => emoji.test(part)) ? parts.length : 0;
}

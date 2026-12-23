// Orien Network's reasons for saying no, as the codes the pages know. The order and the words match
// `decode` in src-tauri/src/messages.rs: a reason added there belongs here too.

const has: [string, string][] = [
  ["can't super react right now: verify a wallet", 'super-verify'], ["can't super react right now", 'super-cant'],
  ['already super reacted', 'super-again'], ['Super reactions stay', 'super-stays'],

  ['have that effect', 'effect-unowned'], ['That effect isn', 'effect-unknown'],

  ['shouting right now', 'shout-busy'], ['more settled Rays to shout', 'shout-short'], ['only shout your own', 'shout-own'],
  ['That message is gone', 'shout-gone'], ["Shout isn't open", 'shout-closed'],

  ['They already own', 'they-own'], ['You already own', 'you-own'], ['more settled Rays for this', 'short'],
  ['most gifts you can send', 'gift-limit'], ['most you can buy', 'buy-limit'], ['take gifts', 'no-gifts'], ['send gifts to', 'no-gifts'],
  ["isn't in the shop", 'not-sold'], ["can't shop right now", 'cant-shop'], ['one of your verified wallets', 'pay-wallet'],
  ['already used for another order', 'order-used'], ['sticker pack in the Rays shop', 'sticker-pack'],
  ["sticker isn't in the pack", 'invalid'], ["Stickers can't be edited", 'invalid'],

  ['Only your own posts can be in the spotlight', 'spotlight-own'], ["That post isn't up any more", 'spotlight-gone'],
  ["Replies and reposts can't be in the spotlight", 'spotlight-kind'], ['already have a post in the spotlight', 'spotlight-have'],
  ['spotlights are taken right now', 'spotlight-full'], ['Pick 1 to 3 hours', 'spotlight-hours'],

  ['verified at least 3 days before', 'envelope-too-new'], ['wallets to open red envelopes', 'envelope-link'],
  ["red envelope can't be opened", 'envelope-cant'], ['red envelope is still arriving', 'envelope-settling'],
  ["red envelope didn't arrive", 'envelope-failed'], ['your own red envelope', 'envelope-own'],
  ['red envelope is for someone else', 'envelope-other'], ['no such red envelope', 'not-found'],
];

const pets: [string, string][] = [
  ['is taken; try another', 'name-taken'], ['kept for Orien itself', 'name-kept'], ['letters, numbers or underscores', 'name-shape'],
  ["hasn't eaten today", 'pet-hungry'], ['has already eaten today', 'pet-ate'], ['only just ate', 'pet-soon'],
  ['pantry is empty', 'pet-empty'], ['pantry is full', 'pet-full'], ['dozed off', 'pet-dozing'], ['needs a break', 'pet-break'],
  ['already have an Orien', 'pet-have'], ["Adopting isn't open yet", 'pet-closed'], ['Name your Orien first', 'pet-unnamed'],
  ['Adopt an Orien first', 'pet-none'], ["don't have an Orien", 'pet-none'], ["can't have an Orien", 'pet-cant'],
  ["can't use Rays right now", 'rays-cant'],
];

const later: [string, string][] = [
  ['is full: no seats left', 'crew-full'], ['is private: it takes new members', 'crew-private'],
  ['you can join or start another crew in', 'crew-wait'], ["there's already a crew called", 'crew-taken'], ["a crew's name", 'crew-name'],
  ["invite link isn't for a crew", 'crew-link'], ['paste the whole invite link', 'crew-link'], ['your own invite link', 'crew-own-link'],
  ['leave it first', 'crew-in-one'], ['verify a wallet first', 'crew-verify'], ["crew's captains", 'crew-captain'],
  ["a captain can't", 'crew-captain'], ['at least one captain', 'crew-captain'], ['comes at Level', 'crew-level'],

  ['meant to trick an AI', 'ai-trick'], ['cannot be posted, because it looks like', 'moderated'], ['not taking messages', 'declined'],
  ['translation is off', 'translation-off'], ['recovery', 'recovery'], ['blocked', 'blocked'],
  ['limit', 'slow-down'], ['today', 'slow-down'],
];

function posting(reason: string) {
  if (reason.startsWith('You already shared something similar.')) return 'posting-repeat';
  if (reason.startsWith('Give others a chance to respond.')) return 'posting-turn';
  if (reason.startsWith('Give others a chance to post.')) return 'posting-feed';
  const minutes = /^Public posting paused for repeated messages\. Try again in (\d+)/.exec(reason)?.[1];
  if (!minutes) return;
  const n = Number(minutes);
  return n <= 1 ? 'posting-minute' : n <= 5 ? 'posting-five' : n <= 30 ? 'posting-thirty' : 'posting-day';
}

const find = (list: [string, string][], reason: string) => list.find(([words]) => reason.includes(words))?.[1];

/** The code for an answer that isn't a success. `unknown` is what to say when nobody can tell. */
export function refusal(status: number, reason: string, unknown: string): string {
  if (status === 401) return 'signed-out';
  if (status === 404) return 'not-found';
  if (status === 429) return 'slow-down';
  if (status === 503) return reason.includes('cannot be checked right now') ? 'checks-down' : find(pets, reason) ?? unknown;
  if (status < 400 || status > 499) return unknown;
  return posting(reason) ?? find([...has, ...pets, ...later], reason) ?? 'refused';
}

import { foundText, searchWords } from '../features/messages/search.ts';
import type { Look, Post } from '../services/community.ts';
import { ogLink, ogPicture } from './og.ts';
import { squareGif, tallGif } from './gif.ts';
import type { HomePet, PetMessage, PetState } from '../services/pets.ts';
import { outfitNow, sampleEffects, sampleOrien, stickerPack } from './wardrobe.ts';
import { EMOJI, type Sticker, type StickerMood } from '../features/pets/stickers.ts';
import { offerLine, offerLink } from '../features/exchange/share.ts';
import { appLine, appLink } from '../features/apps/share.ts';
import { postLine, postLink } from '../features/community/postLink.ts';
import { sampleMemes, typedMeme } from './memes.ts';
import { sampleWorld } from './world.ts';
import { sampleAdventure } from './battle.ts';
import { untrack } from 'svelte';
import { lookOf } from '../features/looks/known.svelte.ts';
import { chatKey, isFounder, newestTalk, type Action, type Announcement, type Announcements, type Chat, type Envelope, type Group, type Result, type Shout, type ShoutInfo, type Wheel, type Inbox, type Message, type Messenger, type Person, type Thread } from '../services/messages.ts';

/** Shouts made in the preview, newest first, for the Rays sheet's activity. */
export const sampleShouts: { id: number; at: number; rays: number; message: string; ended: boolean }[] = [];

// Entirely in memory. The preview has no native messaging commands or network access.
export function sampleMessenger(): Messenger & { sharePost(post: Post, body: string): number } {
  const copy = <T,>(value: T): T => value == null ? value : JSON.parse(JSON.stringify(value));
  const me = { id: 1, name: 'rowan', verified: true, banned: false, moderator: true, admin: true, look: { name: 'name-mint', frame: 'frame-mint', emblem: 'sign-sagittarius' } as Look | null };
  // What you wear is what you last put on in the Rays shop (preview/community.ts),
  // as the Market tells it: your wheel spins and envelopes are sent in it too.
  const dressed = me.look;
  Object.defineProperty(me, 'look', { enumerable: true, get: () => untrack(() => lookOf({ id: me.id })) ?? dressed });
  const people: Person[] = ['mira', 'alex_m', 'river', 'jules', 'jonah', 'liam', 'lena'].map((name, index) => ({ name, id: index + 2 }));
  // A few looks from the Rays shop, so chats show frames, name colours and bubbles,
  // and the lucky wheel and red envelopes their skins.
  people[0]!.look = { name: 'name-aurora', font: 'font-orbitron', frame: 'frame-eclipse', bubble: 'bubble-sweep', emblem: 'sign-leo', wheel: 'wheel-galaxy', envelope: 'envelope-galaxy' };
  people[1]!.look = { name: 'name-neon-pink', font: 'font-pacifico', size: 'size-larger', frame: 'frame-halo', bubble: 'bubble-rainbow', emblem: 'sign-aquarius', wheel: 'wheel-neon', envelope: 'envelope-sakura' };
  people[3]!.look = { name: 'name-lagoon', frame: 'frame-hexagon', bubble: 'bubble-lagoon', wheel: 'wheel-jade', envelope: 'envelope-aurora' };
  people[4]!.look = { name: 'name-gold-leaf', font: 'font-cinzel', frame: 'frame-black-hole', bubble: 'bubble-galaxy', emblem: 'planet-saturn', wheel: 'wheel-chrome', envelope: 'envelope-gold' };
  // ?left=N: a longer group chat, last read N messages from its end and read in pages, as from the Market.
  const missed = typeof location === 'undefined' ? 0 : Math.max(0, Number(new URLSearchParams(location.search).get('left')) || 0);
  const history = missed ? missed + 150 : 0;
  let next = 10 + history;
  const now = Math.floor(Date.now() / 1000);
  function message(author: Person, minutes: number, body: string): Message {
    return { id: ++next, kind: 'text', author, created: now - minutes * 60, body, mine: author.id === me.id, sender: author.id };
  }
  // The group chat's lucky wheel wins and red envelopes, each in its sender's
  // skin (river wears none: the classic wheel).
  const spun = (author: Person, minutes: number, rays: number, slot: number, turn: number): Message =>
    ({ ...message(author, minutes, '🎡 I won ' + rays.toLocaleString('en') + ' Rays on the lucky wheel!'), wheel: null, wheel_rays: { rays, slot, turn } });
  const sent = (envelope: Envelope, minutes: number): Message => ({ ...message(envelope.sender, minutes, 'Red envelope'), kind: 'envelope', envelope });
  const opener = (person: Person, orn: string, luckiest = false) => ({ ...person, orn, luckiest });
  const shared: Envelope[] = [
    { id: ++next, orn: '5000000000', shares: 5, left: 2, yours: false, state: 'open', expires: now + 84000, sender: people[0]!, skin: people[0]!.look!.envelope,
      claims: [opener(people[1]!, '1400000000', true), opener(people[2]!, '900000000'), opener(people[4]!, '700000000')] },
    { id: ++next, orn: '3000000000', shares: 3, left: 0, yours: false, state: 'done', expires: now + 85000, sender: people[3]!, skin: people[3]!.look!.envelope,
      mine: '900000000', claims: [opener(people[0]!, '800000000'), opener(people[1]!, '1300000000', true), opener(me, '900000000')] },
  ];
  // An Orien sticker, as the Market sends it: words for older apps, and the Orien as it was when sent.
  const mineNow = (): Omit<Sticker, 'mood'> => ({ pack: 'orien', seed: sampleOrien.seed, stage: sampleOrien.stage, outfit: outfitNow() });
  const miraOrien: Omit<Sticker, 'mood'> = { pack: 'orien', seed: 4242, stage: 'Regular', outfit: { hat: 'hat-flowers', neck: 'neck-pearls' } };
  function stuck(author: Person, minutes: number, mood: StickerMood, from: Omit<Sticker, 'mood'>): Message {
    return { ...message(author, minutes, EMOJI[mood] + ' Orien sticker'), sticker: { ...from, mood } };
  }
  const room: Thread = { you: me, here: { count: 4, people: [me, ...people.slice(0, 3)] }, messages: [
    message(people[0]!, 185, 'Has anyone tried the new Explorer yet?'),
    // A super reaction of yours (the newest one, on Biscuit's answer, bursts as the chat opens).
    { ...message(people[1]!, 182, 'Yep. You can click a bar to open that hour’s checkpoint.'),
      reactions: [{ emoji: '🔥', count: 4, me: true, names: ['rowan', 'mira', 'jules', 'river'], super: 2, super_at: now - 150 * 60, super_me: true }, { emoji: '👏', count: 1, me: false, names: ['liam'] }] },
    { ...message(me, 165, 'That’s how I found my first mining reward this morning.'), reactions: [{ emoji: '🎉', count: 3, me: false }] },
    // Sent with a send effect from the Rays shop: it plays as the chat opens.
    { ...message(people[3]!, 76, 'Congrats! How long did you leave it running?'), effect: 'send-starfall' },
    message(me, 72, 'A couple of hours on the Mac mini.'),
    // Lucky wheel wins: two from the old ORN wheel, then Rays ones (never one card together).
    { ...message(people[2]!, 70, '🎡 I won 1 ORN on the lucky wheel!'), wheel: { orn: '1', slot: 1, turn: 1 } },
    { ...message(people[3]!, 69, '🎡 I won 0.5 ORN on the lucky wheel!'), wheel: { orn: '0.5', slot: 0, turn: 1 } },
    spun(people[2]!, 66, 30, 1, 1), spun(people[0]!, 63, 100, 3, 1), spun(people[3]!, 60, 20, 0, 1), spun(people[1]!, 57, 50, 2, 1),
    spun(people[4]!, 54, 1000, 5, 1), spun(people[3]!, 51, 250, 4, 2),
    sent(shared[0]!, 30), sent(shared[1]!, 22),
    { ...message(people[0]!, 20, '🎡 I won 100 Rays on the lucky wheel!'), wheel: null, wheel_rays: { rays: 100, slot: 3, turn: 1 } },
    { ...message(people[1]!, 18, '🎡 I won 20 Rays on the lucky wheel!'), wheel: null, wheel_rays: { rays: 20, slot: 0, turn: 1 } },
    { ...message(people[1]!, 17, '🎡 I won 1,000 Rays on the lucky wheel!'), wheel: null, wheel_rays: { rays: 1000, slot: 5, turn: 2 } },
    message(people[0]!, 4, 'Nice. I’m going to try mine after work.'),
    message(people[1]!, 3, 'Thats true 🦉'),
    message(people[0]!, 3, 'Haha yes'),
    message(people[0]!, 3, 'And a second short one right after'),
    { ...message(people[1]!, 2, 'For anyone new: https://orien.network/try/'), link: ogLink },
    { ...message(people[3]!, 1, ''), gif: tallGif },
    { ...message(me, 1, ''), gif: squareGif },
  ] };
  room.messages[1]!.earned = 2;
  const chatter = ['Morning everyone', 'My rig ran all night, no complaints', 'Same here. First checkpoint of the day looks good', 'Anyone else on a Mac mini?', 'Yes, quiet and cool so far', 'Welcome to all the new people! Ask anything, we were all new once and somebody will know the answer.'];
  room.messages.unshift(...Array.from({ length: history }, (_, i) => ({ ...message(people[(i * 3) % 7]!, 190 + (history - i) * 3, chatter[i % chatter.length]!), id: 11 + i })));
  // OrienBot answering when @mentioned, as the group chat shows it.
  const orienBot: Person = { id: 39, name: 'OrienBot', bot: true };
  const question = { ...message(people[2]!, 1, '@OrienBot how often do mining rewards land?'), mentions: [orienBot] };
  room.messages.push(question,
    { ...message(orienBot, 1, 'Every checkpoint, about once an hour. Your share shows in Mining as soon as it lands.'), reply_to: { id: question.id, body: question.body, author_name: 'river' } });
  // Someone's Orien answering in the group chat when @mentioned.
  const biscuit: Person = { id: 40, name: 'Biscuit', pet: { seed: 2718, stage: 'Local', owner: 'jules', outfit: { hat: 'hat-party', face: 'face-shades', back: 'back-feathers', aura: 'aura-moon' } } };
  const asked = { ...message(people[3]!, 1, '@Biscuit settle this, mountains or beach?'), mentions: [biscuit] };
  room.messages.push(asked,
    { ...message(biscuit, 1, 'Beach, obviously. Mountains are just beaches that forgot the water.'), reply_to: { id: asked.id, body: asked.body, author_name: 'jules' },
      // Super reacted just now: it bursts as the chat opens.
      reactions: [{ emoji: '😂', count: 3, me: false, names: ['jules', 'alex_m', 'mira'], super: 1, super_at: now }] });
  // Stickers: Biscuit's owner answers with one of hers, and you laugh back with one of yours.
  const beach = room.messages.at(-1)!;
  const shades = { ...stuck(people[3]!, 0.8, 'cool', { pack: 'orien', seed: 2718, stage: 'Local', outfit: biscuit.pet!.outfit }),
    reply_to: { id: beach.id, body: beach.body, author_name: biscuit.name } };
  room.messages.push(shades, stuck(me, 0.5, 'haha', mineNow()));
  // A shout glowing on top of the group chat, with a photo. ?shout=none starts
  // without one; ?shout=free shouts for free, as the two free accounts do.
  const shoutParam = typeof location === 'undefined' ? '' : new URLSearchParams(location.search).get('shout') ?? '';
  const shoutFree = shoutParam === 'free';
  const shoutPrice = 50, shoutMinutes = 5;
  let shoutBalance = 120;
  const party = { ...message(people[4]!, 1, 'Mining party tonight at 21:00 UTC 🎉 Bring your rig, say hi in here, and I’ll drop a red envelope for the first ten miners who show up. Newcomers very welcome, ask anything!'),
    pictures: [{ ...ogLink.image }] };
  room.messages.push(party);
  // Memes from the Community: her own of ready captions, and someone else's, typed in German.
  const [sample] = sampleMemes((id, author, body, extra) => ({ ...extra, id, body, author: people.find(p => p.id === author) ?? people[0] }) as Post, now);
  room.messages.push({ ...message(people[0]!, 0.9, ''), post_only: true, post: sample },
    { ...message(people[1]!, 0.85, 'Every winter'), post: { id: 64, kind: 'post', body: typedMeme.words.join('\n'), author: people[4], created: now - 7200, replies: 2, reposts: 1, meme: typedMeme } },
    // A post in another language, read in the reader's own.
    { ...message(people[2]!, 0.8, ''), post_only: true, post: { id: 63, kind: 'post', body: '希望改变邀请机制的请投下你宝贵的一票', author: people[3], created: now - 3600, replies: 0, reposts: 0 } });
  const clock = () => Math.floor(Date.now() / 1000);
  let shout: Omit<Shout, 'left'> | null = shoutParam === 'none' ? null
    : { id: ++next, message: party, started: clock() - 80, ends: clock() - 80 + shoutMinutes * 60 };
  // The preview is the Market here: its own clock says how long is left.
  function liveShout(): Shout | null {
    const left = shout ? shout.ends - clock() : 0;
    if (!shout || left <= 0) { shout = null; return null; }
    return { ...shout, message: copy(room.messages.find(m => m.id === shout!.message.id) ?? shout.message), left };
  }
  function shoutCheck(): ShoutInfo {
    const live = liveShout();
    const short = !shoutFree && shoutBalance < shoutPrice;
    return { shout: live, price: shoutPrice, minutes: shoutMinutes, free: shoutFree, balance: shoutBalance,
      can: !live && !short, why: live ? 'busy' : short ? 'short' : null,
      reason: live ? 'Someone is shouting right now. Try again when it ends.' : short ? 'You need more settled Rays to shout.' : null,
      wait: live?.left ?? 0, need: short ? shoutPrice - shoutBalance : 0 };
  }
  function startShout(m: Message) {
    const check = shoutCheck();
    if (check.why === 'busy') throw 'shout-busy';
    if (check.why === 'short') throw 'shout-short';
    const rays = shoutFree ? 0 : shoutPrice;
    shoutBalance -= rays;
    const started = clock();
    shout = { id: ++next, message: m, started, ends: started + shoutMinutes * 60 };
    sampleShouts.unshift({ id: shout.id, at: started, rays, message: m.body, ended: false });
    return liveShout()!;
  }
  // Whom the @ picker offers, as the server does: OrienBot first, then those who wrote lately.
  const mentionable = [orienBot, biscuit, ...people];
  const inbox: Inbox = { roomRead: 0, name: me.name, me: me.id, room, conversations: [], groups: [] };
  // Your own Orien. ?pet=egg shows adopting (free in the preview), ?pet=hungry an unfed day.
  // ?petpay=1 pays in Rays like everyone else, from 24 sample Rays.
  const petMode = typeof location === 'undefined' ? '' : new URLSearchParams(location.search).get('pet') ?? '';
  const petPays = typeof location !== 'undefined' && new URLSearchParams(location.search).has('petpay');
  // ?house=0..5 Oriens at home beside the one in Messages (2: a full house of 3,
  // 3 to 5: a second house too, with its own spot in the Orienverse).
  const homeCount = typeof location === 'undefined' ? 2 : Math.min(5, Math.max(0, Number(new URLSearchParams(location.search).get('house') ?? 2) || 0));
  const pet: PetState = { free: !petPays,
    prices: { packs: [{ meals: 1, rays: 1 }, { meals: 7, rays: 7 }, { meals: 30, rays: 30 }], rays: { adopt: 10, meal: 1, egg: null, eggs: [10, 50, 100] } },
    rays: { balance: petPays ? 124 : 24, on_hold: 0, reason: null }, pet: null, home: [], house: { size: 3, used: 0 } };
  let nextHome = 100;
  const homeSample: HomePet[] = [
    { id: ++nextHome, name: 'Pip', seed: 4242, stage: 'Regular', mood: 'fed', fed_today: true, can_feed: false, fed_days: 34 },
    { id: ++nextHome, name: 'Mossy', seed: 9001, stage: 'Visitor', mood: 'hungry', fed_today: false, can_feed: true, fed_days: 3 },
    { id: ++nextHome, name: 'Juniper', seed: 5150, stage: 'Local', mood: 'fed', fed_today: true, can_feed: false, fed_days: 12 },
    { id: ++nextHome, name: 'Quill', seed: 2718, stage: 'Regular', mood: 'fed', fed_today: true, can_feed: false, fed_days: 41 },
    { id: ++nextHome, name: 'Sable', seed: 1618, stage: 'Visitor', mood: 'hungry', fed_today: false, can_feed: true, fed_days: 2 },
  ];
  // The Market's house numbers: spots used, and the next egg's price.
  function housed() {
    const used = (pet.pet ? 1 : 0) + (pet.home?.length ?? 0);
    const count = Math.max(1, Math.ceil(used / 3));
    pet.house = { ...pet.house, size: count * 3, used, count, max: 4 };
    pet.prices.rays!.egg = pet.pet && used < 3 ? pet.prices.rays!.eggs![used]! : null;
  }
  let petLog: PetMessage[] = [];
  const said = (mine: boolean, body: string, minutes = 0, kind: 'text' | 'note' = 'text'): PetMessage =>
    ({ id: ++next, mine, body, kind, at: now - minutes * 60 });
  // What it remembers: one document it keeps rewriting as you chat.
  const MEMORY = [
    'About you',
    '- Rowan, a nurse, mostly on night shifts',
    '- Has a dog called Pepper, who waits up for every shift',
    '- Mines on a Mac mini at home',
    '',
    'Lately',
    '- Tired after a long run of nights, sleeping through the afternoons',
    '- Thinking about asking for more day shifts',
    '',
    'Between us',
    '- Found me through a friend on Discord',
    '- Likes it when I keep things short after a shift',
  ].join('\n');
  function hatch(name: string | null, seed = 31337) {
    pet.pet = { name, account: name ? 41 : null, seed, stage: 'Local', mood: 'fed', traits: ['dry-humoured', 'curious'],
      likes: ['space', 'old films'], next: { stage: 'Regular', days: 21 }, fed_days: 9, meals: 12, fed_today: true, can_feed: false,
      full: false, chat: !!name, dozing: false, hatched: now - 9 * 86400, last: null, unread: false, said: 6, limit: 200,
      memory: MEMORY, memory_at: now - 1444 * 60 };
  }
  if (petMode !== 'egg') {
    hatch('Nova');
    petLog = [
      said(false, 'Hey Rowan. How was the night shift?', 1450),
      said(true, 'Long. Pepper was very happy to see me though', 1446),
      said(false, 'Of course she was. Dogs have no concept of night shifts, only of you finally coming home.', 1445),
      said(true, 'haha true. going to sleep, talk later', 1444),
      said(false, 'Sleep well. I’ll be here, staring at the inside of a chat window.', 1443),
      said(false, 'Thanks for breakfast. Did you get any sleep?', 4),
      said(true, 'a bit. the Mac mini kept earning shares while I was out', 3),
      said(false, 'Nice, so it earns more than me while you sleep. Low bar, but still. How much did it get?', 3),
    ];
    if (petMode === 'hungry') {
      Object.assign(pet.pet!, { mood: 'hungry', fed_today: false, can_feed: true, chat: false });
      petLog.push(said(false, 'Morning. I’m starving, just so you know.'.replace('’', "'"), 1, 'note'));
    }
    pet.pet!.last = petLog.at(-1)!;
    pet.pet!.unread = petMode === 'hungry';
  }
  if (pet.pet) { pet.pet.outfit = outfitNow(); pet.home = homeSample.slice(0, homeCount); }
  housed();
  // The adventure's battles, run by a small stand-in for the Market's engine.
  const battles = sampleAdventure(me, { seed: sampleOrien.seed, stage: sampleOrien.stage, name: pet.pet?.name ?? sampleOrien.name, outfit: outfitNow });
  inbox.pet = pet.pet && { name: pet.pet.name, seed: pet.pet.seed, stage: pet.pet.stage, mood: pet.pet.mood, last: pet.pet.last, unread: pet.pet.unread, outfit: pet.pet.outfit };
  /** The one in Messages, as it lives at home. */
  function away(p: NonNullable<PetState['pet']>): HomePet {
    return { id: ++nextHome, name: p.name, seed: p.seed, stage: p.stage, mood: p.mood, fed_today: p.fed_today, can_feed: p.can_feed, fed_days: p.fed_days };
  }
  function petAnswer(body: string) {
    const replies = ['Fair enough. Tell me more.', 'Ha, I like that. What happened next?', 'Noted. I’m keeping that one.',
      'You always say that, and I always believe you.'];
    const reply = body.toLowerCase().includes('remember') ? 'Got it, I’ll remember that.' : replies[(petLog.length + body.length) % replies.length]!;
    return said(false, reply);
  }
  function petSummary() {
    const p = pet.pet;
    if (p) { p.last = petLog.at(-1) ?? null; p.unread = false; p.outfit = outfitNow(); }
    inbox.pet = p && { name: p.name, seed: p.seed, stage: p.stage, mood: p.mood, last: p.last, unread: false, outfit: p.outfit };
  }
  // Orien Announcements. ?announcer=1 previews it as someone who can post.
  const announcer = typeof location !== 'undefined' && new URLSearchParams(location.search).has('announcer');
  const announced = (minutes: number, body: string, pictures: string[] = [], edited = false): Announcement =>
    ({ id: ++next, body, pictures, created: now - minutes * 60, edited });
  const news: Announcements = { can_post: announcer, more: false, read: 0, latest: 0, messages: [
    announced(8 * 1440 + 200, 'Welcome to Orien Announcements. News about Orien Network, Orien Wallet and the Orienverse lands here first, straight from the team.'),
    announced(3 * 1440 + 75, 'Wallet 2.0 is out for Mac. Update from Settings, or download it from https://orien.network/wallet/', [], true),
    announced(1440 + 30, 'This week’s Rays leaderboard is up. Congratulations to every crew that met its goal!', ['sample-1']),
    announced(42, 'Validators: checkpoint 1,200 brings the new reach check. Open port 7101 to everyone before Friday. Details at https://orien.network/docs/validators'),
  ] };
  const settle = () => {
    news.latest = news.messages.at(-1)?.id ?? 0;
    news.read ||= news.messages.at(-2)?.id ?? 0;
    const latest = news.messages.at(-1) ?? null;
    inbox.announcements = { latest, unread: news.messages.filter(m => m.id > news.read).length, can_post: news.can_post };
  };
  settle();
  const threads = new Map<string, Thread>([['room', room]]);
  function direct(person: Person, messages: Message[], unread = false) {
    const last = messages[messages.length - 1] ?? null;
    const conversation = { id: person.id, with: person.id, with_name: person.name, unread, blocked: false,
      updated: last?.created ?? now, last };
    inbox.conversations.push(conversation);
    // As the server does: a direct chat names only ids, with both sides' looks.
    threads.set('direct:' + person.id, { messages: messages.map(m => ({ ...m, author: undefined })), conversation, me: me.id,
      looks: { [me.id]: me.look, [person.id]: person.look ?? null } });
  }
  const pic = (m: Message, name: string) => ({ ...m, pictures: [{ name, width: 320, height: 200 }] });
  const park = message(me, 97, 'Want to meet at the park before dinner?');
  direct(people[0]!, [park, { ...message(people[0]!, 11, 'Six works for me. See you there!'), effect: 'send-confetti',
    reactions: [{ emoji: '❤️', count: 1, me: true, super: 1, super_at: now - 20 * 3600, super_me: true }] },
    pic(message(me, 9, 'Returning soon to Orien Wallet'), 'sample-2'),
    { ...pic(message(people[0]!, 6, 'This is the spot by the lake'), 'sample-3'), reply_to: { id: park.id, body: park.body, author_name: me.name } },
    pic(message(people[0]!, 5, ''), 'sample-4'),
    { ...message(me, 3, 'Here’s the link for your brother https://orien.network/try/'), link: ogLink },
    { ...message(people[0]!, 2, ''), kind: 'gif', gif: tallGif },
    stuck(people[0]!, 1.5, 'love', miraOrien),
    { ...stuck(me, 1, 'happy', mineNow()), reply_to: { id: park.id, body: park.body, author_name: me.name } },
    stuck(people[0]!, 0.5, 'wow', miraOrien)], true);
  direct(people[1]!, [message(people[1]!, 90, 'I’ll send the notes this afternoon.'),
    message(people[1]!, 1, 'Mine ORN with me in Hashbrowns on Orien: https://orien.network/c/hashbrowns?i=7c1e9a04')]);
  direct(people[2]!, [message(people[2]!, 1471, 'Coffee tomorrow?'), message(people[2]!, 1470, 'I’m free any time after ten.'),
    message(me, 1450, 'Sounds good. Usual place?'), message(me, 1449, 'I’ll bring the hardware wallet.'),
    message(people[2]!, 1440, offerLine('sell', 120, 0.4788) + '\n' + offerLink({ side: 'sell', offer: 202 }))]);
  const alex = (body: string) => postLine({ kind: 'post', body, author: { id: me.id, name: me.name } });
  direct(people[3]!, [message(people[3]!, 3280, 'Just got home. Thanks again!'),
    message(people[3]!, 12, 'Did you see this one?\n' + alex('My first ORN arrived at sunrise. #sunrise') + '\n' + postLink(98)),
    message(me, 10, postLink(62)), message(people[3]!, 9, 'A post on Orien\n' + postLink(4)), message(people[3]!, 8, postLink(94))]);
  // Orien writing to someone about their own account, as the Market does: named, but not said to be the bot.
  direct({ id: orienBot.id, name: orienBot.name }, [message(orienBot, 75, 'Sell orders now lock their ORN, so they sell while your wallet is closed. Your old sell orders stay up until December 30. To switch, cancel them and list again in the newest Orien Wallet.')]);
  const last = { ...message(people[4]!, 45, 'The build is ready to try.'), effect: 'send-supernova',
    reactions: [{ emoji: '🚀', count: 3, me: false, names: ['river', 'jules', 'jonah'], super: 1, super_at: now - 40 * 60 }] };
  const face = ({ id, name }: Person) => ({ id, name });
  const group = { id: 2, name: 'Weekend projects', count: 4, faces: people.slice(2, 5).map(face), last, updated: last.created, unread: true };
  inbox.groups.push(group);
  // As the server does: group members come without their looks.
  threads.set('group:2', { group: { ...group, admin: true, max: 50 }, members: [me, ...people.slice(2, 5)].map(({ look: _, ...member }) => member), me: me.id, messages: [message(me, 322, 'How’s the game coming along?'),
    { ...message(people[3]!, 60, 'Notes from today: https://explorer.orien.network/'), link: { url: 'https://explorer.orien.network/', site: 'Orien Explorer',
      title: 'Orien Explorer', description: 'Browse checkpoints and validators.', image: { name: 'sample-4', width: 96, height: 96 } } }, last,
    pic(message(people[2]!, 40, 'Returning soon to Orien Wallet'), 'sample-5'),
    { ...pic(message(me, 30, 'Looks great, ship it'), 'sample-1'), reply_to: { id: last.id, body: last.body, author_name: people[4]!.name } }] });
  // Smaller groups, whose icons have fewer faces: two others, one other, nobody else.
  for (const [id, name, others] of [[4, 'Rig builders', [5, 6]], [5, 'Lena and me', [6]], [6, 'Notes', []]] as [number, string, number[]][]) {
    const said = message(people[others[0] ?? -1] ?? me, 190 + id, others.length ? 'New fans arrived today.' : 'Order more fans');
    const small = { id, name, count: others.length + 1, faces: others.map(i => face(people[i]!)), last: said, updated: said.created, unread: false };
    inbox.groups.push(small);
    threads.set('group:' + id, { group: { ...small, admin: true, max: 50 }, members: [me, ...others.map(i => people[i]!)].map(({ look: _, ...member }) => member), me: me.id, messages: [said] });
  }
  // A crew's chat: drawn as the crew's hexagon.
  const crewLast = message(people[1]!, 20, 'Two more hours and we hit round the clock 🌙');
  const crewChat = { id: 3, name: 'Night Shift', count: 9, last: crewLast, updated: crewLast.created, unread: false, crew: { emblem: 'moon', colour: 'violet' } };
  inbox.groups.push(crewChat);
  // Sent before the Market named a group message's mentions: the wallet finds them among the members.
  const shift = message(people[0]!, 26, '@rowan can you keep the Mac mini on tonight? @river is out');
  threads.set('group:3', { group: { ...crewChat, admin: false, max: 50 }, members: [me, ...people.slice(0, 3)].map(({ look: _, ...member }) => member), me: me.id, messages: [shift, crewLast] });

  function get(chat: Chat) {
    const data = threads.get(chatKey(chat));
    if (!data) throw 'not-found';
    return data;
  }
  const images = new Map<string, string>([[ogLink.image.name, ogPicture]]);
  const imagesOf = ['🌅', '🎉', '🌊', '🍀', '✨', '🚀'].map((symbol, i) => {
    const name = 'sample-' + i;
    const svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect fill="#353143" width="96" height="96"/><text x="48" y="67" font-size="48" text-anchor="middle">' + symbol + '</text></svg>';
    images.set(name, 'data:image/svg+xml,' + encodeURIComponent(svg));
    return { id: name, url: name, preview: name, width: 96, height: 96 };
  });
  const bans = new Set<number>();
  // Settled Rays for super reactions here (the sample Community keeps its own).
  let rays = 24;
  const gift: Envelope = { id: ++next, orn: '2000000000', shares: 1, yours: false, left: 1,
    claims: [], state: 'open', expires: now + 86400, sender: people[4]!, skin: people[4]!.look!.envelope };
  direct(gift.sender, [{ ...message(gift.sender, 168, 'Red envelope'), kind: 'envelope', envelope: gift }]);
  const envelopes: Envelope[] = [gift, ...shared];
  // A group chat envelope that ten people have already emptied.
  const split = ['430000000', '630000000', '1280000000', '400000000', '1710000000', '1610000000', '1770000000', '110000000', '830000000', '1230000000'];
  const emptied: Envelope = { id: ++next, orn: '10000000000', shares: 10, yours: false, left: 0, state: 'done', expires: now + 36000, sender: people[5]!,
    claims: ['sol_rider', 'kai', 'nor', 'chris', 'minerva', 'lin', 'austin', 'abc', 'zed', 'tova'].map((name, i) => ({ id: 60 + i, name, orn: split[i]!, luckiest: i === 6 })) };
  envelopes.push(emptied);
  room.messages.push({ ...message(people[5]!, 1, 'Red envelope'), kind: 'envelope', envelope: emptied });
  // Exchange offers shared here, numbered as in preview/exchange.ts: one to buy, one to sell into, some that ended.
  const shareOffer = (side: 'sell' | 'buy', offer: number, orn: number, sol: number, said = '') =>
    [said, offerLine(side, orn, sol), offerLink({ side, offer })].filter(Boolean).join('\n');
  room.messages.push(message(people[4]!, 0.5, shareOffer('buy', 32, 1_000, 3.9)), message(people[2]!, 0.4, shareOffer('sell', 190, 75, 0.2925)),
    message(people[3]!, 0.3, shareOffer('sell', 205, 1_100, 4.532, 'Selling some of what I mined this month. Any amount is fine 🌅')),
    message(people[0]!, 0.2, shareOffer('buy', 2, 1_500, 5.685)));
  // Mini apps, as in preview/apps.ts: one there, one that has left Discover.
  room.messages.push(message(people[2]!, 0.15, appLine('Old Maze') + '\n' + appLink('old-maze')),
    message(people[4]!, 0.1, ['Beat my time 🏁', appLine('Voxel Racer'), appLink('voxel-racer')].join('\n')));
  // As `me/wheel?unit=rays` answers: Rays prizes, added to your Rays at once.
  const wheel: Wheel = { unit: 'rays', active: true, signed_in: true,
    prizes: [[20, 500], [30, 300], [50, 130], [100, 50], [250, 15], [1000, 5]].map(([rays, chance]) => ({ rays: rays!, chance: chance! })),
    hours: 9, hours_required: 3, wallet: 'sample-main-only', today: null,
    tiers: [{ hours: 3, spins: 1 }, { hours: 8, spins: 2 }, { hours: 14, spins: 3 }, { hours: 20, spins: 4 }],
    spins: [], spins_earned: 2, spins_left: 2, can_spin: true, reason: null, next: now + 86400 };
  // ?wheel=orn: a Market from before the Rays switch, which ignores `?unit=rays`
  // and answers the old ORN wheel. ?wheel=slow: the wheel takes a while to load.
  const wheelMode = typeof location === 'undefined' ? '' : new URLSearchParams(location.search).get('wheel') ?? '';
  if (wheelMode === 'orn') {
    delete wheel.unit;
    wheel.prizes = [['0.5', 500], ['1', 300], ['2', 130], ['5', 50], ['10', 15], ['50', 5]].map(([orn, chance]) => ({ orn: orn as string, chance: chance as number }));
  }
  let translate = true;
  function summary(chat: Chat) {
    const data = get(chat);
    return data.conversation ?? inbox.groups.find(g => g.id === data.group?.id);
  }
  function append(chat: Chat, m: Message) {
    get(chat).messages.push(m);
    const row = summary(chat);
    if (row) { row.last = m; row.updated = m.created; row.unread = false; }
  }
  let nextHelp = 0;
  const sites = new Map<number, import('../features/orienverse/world.ts').Projects['items']>();
  function village(district = 0) {
    const data = sampleWorld(pet.pet, district, [me, ...people], pet.home);
    const board = data.village!.projects;
    board.items = sites.get(district) ?? board.items;
    board.retryAfter = Math.max(0, Math.ceil((nextHelp - Date.now()) / 1000));
    board.helped = board.retryAfter > 0;
    return data;
  }
  function action(a: Action): unknown {
    switch (a.kind) {
      case 'translation': return { on: translate };
      case 'preference': translate = a.on; break;
      case 'translate': return { translations: {} };
      case 'read': inbox.roomRead = Math.max(inbox.roomRead ?? 0, a.id); break;
      case 'typing': case 'report': break;
      case 'clear':
        inbox.conversations = inbox.conversations.filter(c => c.id !== a.id);
        threads.delete('direct:' + a.id);
        break;
      case 'block': get({ kind: 'direct', id: a.id }).conversation!.blocked = a.on; break;
      case 'contact': {
        const key = a.address.split('-')[2] ?? '';
        const found = people.find(p => p.name === key || p.name === key + '_m');
        if (!found) throw 'not-found';
        return found;
      }
      case 'profile': {
        // As the server does: OrienBot and Oriens come back as plain accounts that take no messages.
        const found: Person | undefined = [me, ...mentionable].find(p => p.id === a.id);
        if (!found || (!found.bot && !found.pet)) return { account: found, takes_messages: true };
        return { account: { id: found.id, name: found.name }, takes_messages: false };
      }
      case 'listing': return { listing: { title: 'Studio print', description: 'A limited-edition print.' } };
      case 'create': {
        const id = ++next;
        const members = [me, ...people.filter(p => a.members.includes(p.name))];
        if (!a.name.trim() || members.length < 2) throw 'invalid';
        const note = { ...message(me, 0, 'You created ' + a.name), kind: 'system' };
        const group: Group = { id, name: a.name, count: members.length, faces: members.filter(m => m.id !== me.id).slice(0, 3).map(face), updated: now, last: note, unread: false };
        inbox.groups.push(group);
        threads.set('group:' + id, { group: { ...group, admin: true }, me: me.id, members, messages: [note] });
        return { id };
      }
      case 'rename': case 'admin': case 'add': case 'kick': {
        const chat = { kind: 'group', id: a.id } as const;
        const data = get(chat);
        if (a.kind === 'kick' && a.member === me.id) {
          inbox.groups = inbox.groups.filter(g => g.id !== a.id);
          threads.delete(chatKey(chat));
          break;
        }
        if (a.kind === 'rename') data.group!.name = a.name;
        if (a.kind === 'admin') data.members = data.members!.map(p => p.id === a.member ? { ...p, admin: a.on } : p);
        if (a.kind === 'kick') data.members = data.members!.filter(p => p.id !== a.member);
        if (a.kind === 'add') data.members!.push({ ...people.find(p => p.name === a.name)! });
        data.group!.count = data.members!.length;
        (data.group as Group).faces = data.members!.filter(m => m.id !== me.id).slice(0, 3).map(face);
        Object.assign(summary(chat)!, data.group);
        break;
      }
      case 'edit': case 'remove': case 'react': {
        const thread = get(a.chat);
        const m = thread.messages.find(m => m.id === a.id);
        if (!m) throw 'not-found';
        if (a.kind === 'edit') {
          m.body = a.body;
          m.edited = now;
          for (const reply of thread.messages) if (reply.reply_to?.id === m.id) reply.reply_to.body = m.body;
        } else if (a.kind === 'remove') {
          if (a.chat.kind === 'room') thread.messages = thread.messages.filter(other => other !== m);
          else Object.assign(m, { kind: 'deleted', body: '', reactions: [], gif: null, pictures: [], reply_to: null });
        } else {
          const reactions = m.reactions ??= [];
          const found = reactions.find(r => r.emoji === a.emoji);
          // As supers.rs does: 5 Rays, once per emoji, and it stays.
          if (a.super) {
            if (found?.super_me) throw 'super-again';
            if (rays < 5) throw 'short';
            rays -= 5;
            const at = Math.floor(Date.now() / 1000);
            if (found) Object.assign(found, { me: true, count: found.me ? found.count : found.count + 1, super: (found.super ?? 0) + 1, super_at: at, super_me: true });
            else reactions.push({ emoji: a.emoji, count: 1, me: true, names: [me.name], super: 1, super_at: at, super_me: true });
            return { on: true, super: true, balance: rays };
          }
          if (found?.super_me) throw 'super-stays';
          if (found) {
            found.count += found.me ? -1 : 1;
            found.me = !found.me;
            m.reactions = reactions.filter(r => r.count > 0);
          } else reactions.push({ emoji: a.emoji, count: 1, me: true, names: [me.name] });
        }
        break;
      }
      case 'ban':
        if (a.on) bans.add(a.id); else bans.delete(a.id);
        for (const p of people) p.banned = bans.has(p.id);
        break;
      case 'bans': return { bans: people.filter(p => bans.has(p.id)).map(p => ({ ...p, account: p.id })) };
      case 'gifs': return { gifs: imagesOf, next: null };
      case 'upload': {
        const name = 'upload-' + ++next;
        images.set(name, a.data);
        return { name };
      }
      case 'config': return { min_orn: '1000000000', min_share: '100000000', address: 'sample-envelope-only',
        max_shares: 100, allowance_per_mille: 1, hours: 24 };
      case 'envelopes': return { envelopes: envelopes.filter(e => e !== gift && !e.yours && !e.mine) };
      case 'envelope': return envelopes.find(e => e.id === a.id);
      case 'gift': {
        // As the Market does: sent in the envelope skin you wear now.
        const envelope: Envelope = { id: ++next, orn: a.orn, shares: a.shares, yours: true,
          left: a.shares, claims: [], state: 'open', expires: now + 86400, sender: me, skin: me.look?.envelope ?? null };
        envelopes.push(envelope);
        append(a.chat, { ...message(me, 0, 'Red envelope'), kind: 'envelope', envelope });
        break;
      }
      case 'claim': {
        const envelope = envelopes.find(e => e.id === a.id);
        if (!envelope || envelope.yours || envelope.mine) throw 'refused';
        envelope.mine = envelope.orn;
        envelope.left = 0;
        envelope.state = 'done';
        envelope.claims.push({ ...me, orn: envelope.orn, luckiest: false });
        return { envelope, wallet: a.wallet, got: envelope.mine };
      }
      case 'wheel': return wheelMode === 'slow' ? new Promise(done => setTimeout(() => done(wheel), 60_000)) : wheel;
      case 'pet': petSummary(); return pet;
      case 'pethistory': return { messages: petLog, more: false };
      case 'petorder':
        // Rays only, as the Market; the free accounts pay nothing.
        if (!pet.free && !a.rays) throw 'invalid';
        if (a.item === 'adopt' && pet.pet) {
          if (!pet.pet.name) throw 'Name your Orien first.';
          if (pet.prices.rays!.egg == null) throw 'Your house is full.';
        }
        if (a.rays) {
          const cost = a.item === 'adopt' ? pet.prices.rays!.egg ?? pet.prices.rays!.adopt : pet.prices.packs.find(p => p.meals === a.meals)!.rays!;
          if (pet.rays!.balance < cost) throw 'short';
          pet.rays!.balance -= cost;
        }
        if (a.item === 'adopt' && pet.pet) {
          // The one in Messages moves home; the new egg takes its place.
          pet.home = [...pet.home ?? [], away(pet.pet)];
          const meals = pet.pet.meals;
          hatch(null, 5150 + nextHome);
          Object.assign(pet.pet!, { fed_days: 1, stage: 'Visitor', next: { stage: 'Local', days: 6 }, memory: '', memory_at: null, meals, chat: false });
          petLog = [];
          housed();
          petSummary();
          return { order: null, state: pet };
        }
        if (a.item === 'adopt') { hatch(null); pet.pet!.fed_days = 1; pet.pet!.stage = 'Visitor'; pet.pet!.next = { stage: 'Local', days: 6 }; pet.pet!.memory = ''; pet.pet!.memory_at = null; pet.pet!.meals = 2; }
        else pet.pet!.meals += a.meals;
        petSummary();
        return { order: null, state: pet };
      case 'petname': {
        if (people.some(p => p.name.toLowerCase() === a.name.toLowerCase()) || a.name.toLowerCase() === 'biscuit') throw 'name-taken';
        Object.assign(pet.pet!, { name: a.name, chat: true, account: 41 });
        const hello = said(false, 'So this is the outside. Bright. I’m ' + a.name + ', apparently. What do I call you?');
        petLog.push(hello);
        petSummary();
        return { messages: [hello], state: pet };
      }
      case 'petfeed': {
        const meal = () => { if (pet.pet!.meals < 1) throw 'The pantry is empty. Buy food first.'; pet.pet!.meals -= 1; };
        for (const h of pet.home ?? []) if ((a.all || a.id === h.id) && h.can_feed) {
          meal();
          Object.assign(h, { fed_today: true, can_feed: false, mood: 'fed', fed_days: h.fed_days + 1 });
        }
        if (a.id !== undefined || (a.all && !pet.pet!.can_feed)) { petSummary(); return { messages: [], state: pet }; }
        pet.pet!.meals += 1;
        Object.assign(pet.pet!, { meals: pet.pet!.meals - 1, fed_today: true, can_feed: false, chat: true, mood: 'fed', fed_days: pet.pet!.fed_days + 1 });
        const thanks = said(false, 'Food. Excellent. Thanks. So what’s the plan today?');
        petLog.push(thanks);
        petSummary();
        return { messages: [thanks], state: pet };
      }
      case 'petactive': {
        const coming = pet.home?.find(h => h.id === a.id);
        if (!coming || !pet.pet) throw 'not-found';
        if (!pet.pet.name) throw 'Name your Orien first.';
        pet.home = [...pet.home!.filter(h => h !== coming), away(pet.pet)];
        const meals = pet.pet.meals;
        hatch(coming.name, coming.seed);
        Object.assign(pet.pet!, { stage: coming.stage, mood: coming.mood, fed_today: coming.fed_today, can_feed: coming.can_feed,
          chat: coming.fed_today, fed_days: coming.fed_days, meals, memory: '', memory_at: null, outfit: outfitNow() });
        petLog = [said(false, 'Back in Messages. The house is nice, but I missed this window.')];
        petSummary();
        return { state: pet };
      }
      case 'petsay': {
        const mine = said(true, a.body), reply = petAnswer(a.body);
        petLog.push(mine, reply);
        pet.pet!.said += 1;
        petSummary();
        return { messages: [mine, reply], state: pet };
      }
      case 'worldhelp': {
        const board = village(a.district).village!.projects;
        const site = board.items.find(item => item.kind === a.project);
        if (site && !board.helped && a.day === board.day && site.progress < site.goal) {
          board.helped = true;
          board.retryAfter = 86_400;
          nextHelp = Date.now() + board.retryAfter * 1000;
          if (++site.progress === site.goal) site.finished = Math.floor(Date.now()/90000);
          sites.set(a.district, board.items);
        }
        return copy(board);
      }
      case 'petforget':
        // Forget everything: the whole document goes.
        Object.assign(pet.pet!, { memory: '', memory_at: null });
        return pet;
      case 'petmemory': {
        const memory = a.memory.trim();
        if (Array.from(memory).length > 6000) throw 'invalid';
        Object.assign(pet.pet!, { memory, memory_at: memory ? Math.floor(Date.now() / 1000) : null });
        return pet;
      }
      case 'announcements': {
        const page = a.before ? news.messages.filter(m => m.id < a.before!) : news.messages;
        return { ...news, messages: page.slice(-50), more: page.length > 50 };
      }
      case 'announce': {
        if (!news.can_post) throw 'refused';
        const post = announced(0, a.body, a.pictures ?? []);
        post.created = Math.floor(Date.now() / 1000);
        news.messages.push(post);
        news.read = post.id;
        settle();
        return { id: post.id };
      }
      case 'announceedit': case 'announceremove': {
        const post = news.messages.find(m => m.id === a.id);
        if (!news.can_post || !post) throw 'not-found';
        if (a.kind === 'announceedit') Object.assign(post, { body: a.body, edited: true });
        else news.messages = news.messages.filter(m => m !== post);
        settle();
        break;
      }
      case 'announceread': news.read = Math.max(news.read, a.upto); settle(); break;
      case 'shout': return shoutCheck();
      case 'adventure': if (!pet.pet) throw 'Adopt an Orien to go on the adventure.'; return battles.adventure();
      case 'battlestart': return battles.start(a.chapter, a.stage, a.team);
      case 'battleround': return battles.round(a.id, a.round, a.picks);
      case 'battleleave': return battles.leave(a.id);
      case 'battle': return battles.battle(a.id);
      case 'shoutmessage': {
        const m = room.messages.find(m => m.id === a.id);
        if (!m) throw 'shout-gone';
        if (m.author?.id !== me.id) throw 'shout-own';
        return { shout: startShout(m) };
      }
      case 'shoutend': {
        const live = liveShout();
        if (!live || !(isFounder(me) || live.message.author?.id === me.id)) throw 'not-found';
        const logged = sampleShouts.find(entry => entry.id === live.id);
        if (logged) logged.ended = true;
        shout = null;
        return { ended: true };
      }
      case 'spin': {
        if (!wheel.can_spin) throw 'refused';
        // 50 Rays, then 30.
        const slot = wheel.spins_left--;
        wheel.can_spin = wheel.spins_left > 0;
        const rays = wheel.prizes[slot]!.rays ?? 0, orn = wheel.prizes[slot]!.orn;
        const spun = orn != null ? { slot, orn, wallet: 'sample-main-only', status: 'paying' } : { slot, rays, orn: null, wallet: 'sample-main-only', status: 'added' };
        wheel.spins.push(spun);
        wheel.today = spun;
        if (!wheel.can_spin) wheel.reason = 'you\'ve used today\'s 2 spins. Mine 5 more hours for another';
        append({ kind: 'room' }, orn != null ? { ...message(me, 0, '🎡 I won ' + orn + ' ORN on the lucky wheel!'), wheel: { orn, slot, turn: wheel.spins.length } }
          : { ...message(me, 0, '🎡 I won ' + rays.toLocaleString('en') + ' Rays on the lucky wheel!'), wheel: null, wheel_rays: { rays, slot, turn: wheel.spins.length } });
        return wheel;
      }
      default: throw 'unavailable';
    }
    return {};
  }
  if (missed) inbox.roomRead = room.messages.at(-missed - 1)!.id;
  return {
    sharePost(post, body) {
      const shared = { ...message(me, 0, body), post: copy(post) };
      room.messages.push(shared);
      return shared.id;
    },
    async inbox() { return copy({ ...inbox, room: { ...room, ...missed && { messages: room.messages.slice(-60), more: true, version: 1 }, shout: liveShout() } }); },
    async world(_viewer, district) { return copy(village(district)); },
    async status() {
      const latest = newestTalk(room.messages);
      const unread = inbox.conversations.find(c => c.unread && c.last);
      return { me: me.id, notice: unread ? { conversation: unread.id, message: unread.last!.id } : undefined, roomRead: inbox.roomRead ?? 0, latest: latest?.id, mine: latest?.mine,
        privateUnread: [...inbox.groups, ...inbox.conversations].filter(c => c.unread).length };
    },
    async thread(_, chat, before, cursor, open) {
      const row = summary(chat);
      if (row && open && !before) row.unread = false;
      const page = copy(get(chat));
      if (chat.kind === 'room') page.shout = liveShout();
      if (chat.kind === 'room' && missed) {
        await new Promise(resolve => setTimeout(resolve, 300));
        const from = cursor && !before ? page.messages.filter(m => m.id > cursor.after) : page.messages.filter(m => !before || m.id < before);
        const size = cursor && !before ? cursor.few ? 1 : 100 : 60;
        Object.assign(page, { version: 1, more: from.length > size, messages: cursor && !before ? from.slice(0, size) : from.slice(-size) }, cursor && !before && { changed: [] });
      }
      return page;
    },
    async search(_, chat, term, before) {
      await new Promise(resolve => setTimeout(resolve, 300));
      const words = searchWords(term);
      const found = get(chat).messages.filter(m => m.id > 0 && (!before || m.id < before) && foundText(m, words, m.author?.name ?? '', m.body, [m.post?.body]) !== undefined).reverse();
      return { messages: copy(found.slice(0, 30)), next: found.length > 30 ? found[29]!.id : null };
    },
    async people(_, term) { return { people: copy(mentionable.filter(p => p.name.toLowerCase().includes(term.toLowerCase()))) }; },
    async picture(name) {
      if (name.startsWith('data:image/')) return name;
      const image = images.get(name);
      if (!image) throw 'not-found';
      return image;
    },
    async action<A extends Action>(_: number | null, request: A) { return copy(await action(request)) as Result<A['kind']>; },
    async send({ chat, body, replyTo, gif, pictures, effect, shout: shouting, sticker }) {
      // Orien Network takes a moment, so a message shows as sending first.
      await new Promise(resolve => setTimeout(resolve, 900));
      // A shout that can't start sends nothing, as the Market does.
      if (shouting) {
        if (chat.kind !== 'room') throw 'invalid';
        const check = shoutCheck();
        if (check.why === 'busy') throw 'shout-busy';
        if (check.why === 'short') throw 'shout-short';
      }
      // As the Market does: a sticker needs the pack and an Orien to draw it from.
      if (sticker && !stickerPack.owned) throw 'sticker-pack';
      if (sticker && !pet.pet) throw 'pet-none';
      if (chat.kind === 'person') {
        if (!threads.has('direct:' + chat.id)) direct({ id: chat.id, name: chat.name }, []);
        chat = { kind: 'direct', id: chat.id };
      }
      const data = get(chat);
      if (data.conversation?.blocked) throw 'blocked';
      // As the Market does: only a send effect the shop sells, and only one you own.
      if (effect && !effect.startsWith('send-')) throw 'effect-unknown';
      if (effect && !sampleEffects.has(effect)) throw 'effect-unowned';
      const sent = sticker ? stuck(me, 0, sticker, mineNow()) : message(me, 0, body);
      sent.created = Math.floor(Date.now() / 1000);
      if (effect) sent.effect = effect;
      if (gif) { sent.gif = gif; sent.kind = chat.kind === 'room' ? 'text' : 'gif'; }
      if (pictures?.length) {
        // With their real sizes, as the Market sends them.
        sent.pictures = await Promise.all(pictures.map(async name => {
          if (typeof Image === 'undefined') return { name, width: 320, height: 240 };
          const image = new Image();
          image.src = images.get(name) ?? '';
          await image.decode().catch(() => {});
          return { name, width: image.naturalWidth || 320, height: image.naturalHeight || 240 };
        }));
        if (chat.kind !== 'room') sent.kind = 'photo';
      }
      // A group names only its own members.
      sent.mentions = (data.members ?? mentionable).filter(person => body.includes('@' + person.name));
      const quote = data.messages.find(m => m.id === replyTo);
      const writer = quote && (quote.author ?? [me, ...people].find(p => p.id === quote.sender));
      if (quote) sent.reply_to = { id: quote.id, body: quote.body, author_name: writer?.name ?? '' };
      if (chat.kind === 'direct') delete sent.author;
      append(chat, sent);
      if (shouting) return { id: sent.id, shout: startShout(sent) };
      return { id: sent.id, conversation: data.conversation?.id };
    },
  };
}

import { newestTalk, type Action, type Chat, type Cursor, type Messenger, type Receipt, type TextRequest } from '../services/messages.ts';
import { gifs } from './community.ts';
import { check, guard } from './guard.ts';
import { ask, battle, get, open, picture, pictureUrl, post, put, query, remember, remove, same } from './network.ts';

// What `read_messages`, `message_action` and `send_text` do in the app (src-tauri/src/messages.rs and
// messages/actions.rs), asked from the page.

function base(chat: Chat): string {
  if (chat.kind === 'room') return 'room';
  if (chat.kind === 'direct') return 'conversations/' + chat.id;
  if (chat.kind === 'group') return 'groups/' + chat.id;
  throw 'invalid';
}

export function pagePath(chat: Chat, before?: number, cursor?: Cursor, seen = false): string {
  const older = before ? '&before=' + before : '';
  const looking = seen && !before;
  if (chat.kind === 'room') {
    const here = looking ? '&here=true' : '';
    if (cursor && !before) return `room/messages?limit=${cursor.few ? 1 : 100}&after=${cursor.after}&changes=${cursor.changes}${here}`;
    return `room/messages?limit=60${older}${here}`;
  }
  if (chat.kind === 'direct') {
    if (before) throw 'invalid';
    return base(chat) + (seen ? '' : '?peek=1');
  }
  return looking ? base(chat) : base(chat) + '?peek=true' + older;
}

const missing = (error: unknown) => { if (error === 'not-found') return undefined; throw error; };

async function inbox(viewer: number | null): Promise<any> {
  // The public room first: it says who is signed in, and is all a guest needs.
  const room = await get('room/messages?limit=60');
  const me: number | null = room.you?.id ?? null;
  if (viewer && viewer !== me) throw 'account-changed';
  remember(me);
  const page: any = { me, name: room.you?.name ?? null, room, conversations: [], groups: [] };
  if (!me) return page;
  const [direct, groups, account, pet, news] = await Promise.all([
    get('conversations'), get('groups').catch(missing), get('me'),
    get('pets/summary').catch(error => error === 'not-found' ? null : undefined),
    get('announcements/summary').catch(() => undefined),
  ]);
  if (account.account?.id !== me) throw 'account-changed';
  page.roomRead = account.room_read;
  page.conversations = direct.conversations;
  if (groups) page.groups = groups.groups; else page.groupsOff = true;
  if (pet === null) page.petsOff = true; else if (pet) page.pet = pet.pet;
  if (typeof news?.unread === 'number') page.announcements = news;
  return page;
}

async function status(): Promise<any> {
  const room = await get('room/messages?limit=1&spins=false');
  const me: number | null = room.you?.id ?? null;
  // A Market from before `spins` may still answer a lucky wheel win, which is never news.
  const last = newestTalk(room.messages ?? []);
  if (!me) return { me, roomRead: 0, privateUnread: 0, latest: last?.id, mine: last?.mine };
  const [account, news] = await Promise.all([get('me'), get('announcements/summary').catch(() => undefined)]);
  if (account.account?.id !== me) throw 'account-changed';
  let notice;
  if (account.unread > 0) {
    const { conversations } = await get('conversations');
    const newest = conversations.filter((c: any) => c.unread === true && c.last?.id).sort((a: any, b: any) => b.last.id - a.last.id)[0];
    if (newest) notice = { conversation: newest.id, message: newest.last.id };
  }
  return { me, roomRead: account.room_read ?? 0, privateUnread: (account.unread ?? 0) + (account.group_unread ?? 0) + (news?.unread ?? 0),
    latest: last?.id, mine: last?.mine, notice };
}

async function thread(viewer: number | null, chat: Chat, before?: number, cursor?: Cursor, seen = false): Promise<any> {
  if (chat.kind !== 'room' && !viewer) throw 'signed-out';
  // Reading an open chat also marks it read, so the account is checked first.
  if (seen && !before && viewer) await same(viewer, true);
  const page = await get(pagePath(chat, before, cursor, seen));
  const me = chat.kind === 'room' ? page.you?.id ?? null
    : (chat.kind === 'direct' ? page.conversation : page.group)?.id === (chat as { id: number }).id ? page.me : undefined;
  if (me === undefined || !Array.isArray(page.messages)) throw 'unavailable';
  if (me !== viewer) throw 'account-changed';
  return page;
}

export const searchPath = (chat: Chat, term: string, before?: number, lang?: string) =>
  `${base(chat)}/search?q=${encodeURIComponent(term)}${before ? '&before=' + before : ''}${lang ? '&lang=' + encodeURIComponent(lang) : ''}`;
async function search(viewer: number | null, chat: Chat, term: string, before?: number, lang?: string): Promise<any> {
  if (chat.kind !== 'room' && chat.kind !== 'group') throw 'invalid';
  if (chat.kind !== 'room' && !viewer) throw 'signed-out';
  const found = await get(searchPath(chat, term, before, lang));
  if (!Array.isArray(found?.messages)) throw 'not-found';
  if ((found.me ?? null) !== viewer) throw 'account-changed';
  return found;
}

const word = /^\w{0,20}$/;
async function people(viewer: number, term: string, room = false) {
  await same(viewer);
  if (!word.test(term)) throw 'invalid';
  return get(`${room ? 'room' : 'groups'}/people?q=${term}`);
}

const place = (tz: number, lang: string) => {
  if (!(tz >= -840 && tz <= 720) || !/^[A-Za-z-]{1,10}$/.test(lang)) throw 'invalid';
  return { tz, lang };
};
const named = (name: string) => {
  const clean = name.split(/\s+/).filter(Boolean).join(' ');
  check(clean, 40);
  return clean;
};

async function act(viewer: number | null, a: Action): Promise<any> {
  if (a.kind === 'link') return open(a.url);
  const anyone = a.kind === 'post' || a.kind === 'profile'
    || (a.kind === 'translate' && (a.chat.kind === 'room' || a.chat.kind === 'announcements'));
  if (!anyone) await same(viewer);
  switch (a.kind) {
    case 'contact': return get('wallets/' + encodeURIComponent(a.address));
    case 'read': return post('room/read', { id: a.id });
    case 'typing': return post(base(a.chat) + '/typing', { on: a.on });
    case 'edit': check(a.body.trim(), a.chat.kind === 'room' ? 500 : 2000);
      return put(`${base(a.chat)}/messages/${a.id}`, { body: a.body.trim() });
    case 'remove': return remove(`${base(a.chat)}/messages/${a.id}`);
    case 'react': return post(`${base(a.chat)}/messages/${a.id}/react`, { emoji: a.emoji, ...(a.super ? { super: true } : {}) });
    case 'report': guard(a.reason); return post('reports', { kind: a.target, id: a.id, reason: a.reason.trim() });
    case 'block': return post(`conversations/${a.id}/block`, { block: a.on });
    case 'clear': return post(`conversations/${a.id}/delete`);
    case 'profile': return get('profiles/' + a.id);
    case 'listing': return get('listings/' + a.id);
    case 'post': return get('community/posts/' + a.id);
    case 'envelope': return get('envelopes/' + a.id);
    case 'create': return post('groups', { name: named(a.name), members: a.members });
    case 'rename': return put('groups/' + a.id, { name: named(a.name) });
    case 'add': return post(`groups/${a.id}/members`, { names: [a.name] });
    case 'kick': return remove(`groups/${a.id}/members/${a.member}`);
    case 'admin': return put(`groups/${a.id}/members/${a.member}`, { admin: a.on });
    case 'ban': return a.on ? post('room/bans', { account: a.id }) : remove('room/bans/' + a.id);
    case 'bans': return get('room/bans');
    case 'envelopes': return get('room/envelopes');
    case 'config': return get('envelopes/config');
    case 'wheel': return get('me/wheel?unit=rays');
    case 'spin': return post('me/wheel?unit=rays');
    case 'translation': return get('translation');
    case 'preference': return post('translation', { on: a.on });
    case 'shout': return get('room/shout');
    case 'shoutend': return remove('room/shout');
    case 'shoutmessage': return post(`room/messages/${a.id}/shout`, null);
    case 'translate': return ask((a.chat.kind === 'announcements' ? 'announcements' : base(a.chat)) + '/translate',
      { method: 'POST', body: { ids: a.ids, lang: a.lang } });
    case 'gifs': return gifs(a.term, a.page);
    case 'upload': return ask('community/pictures', { method: 'POST', bytes: picture(a.data, ['jpeg', 'gif']), write: true });
    // With no wallet here, the envelope goes to the one linked to the account.
    case 'claim': return post(`envelopes/${a.id}/open`, a.wallet ? { wallet: a.wallet } : {});
    case 'pet': return get('pets/me?' + query({ ...place(a.tz, a.lang), open: a.open }));
    case 'pethistory': return get('pets/messages' + (a.before ? '?before=' + a.before : ''));
    case 'petsay': check(a.body.trim(), 500); return post('pets/messages', { body: a.body.trim(), ...place(a.tz, a.lang) });
    case 'petorder': return post('pets/orders', { kind: a.item, meals: a.meals, tz: a.tz, ...(a.rays ? { rays: true } : {}) });
    case 'petname': return post('pets/name', { name: a.name.trim().replace(/^@+/, ''), ...place(a.tz, a.lang) });
    case 'petfeed': return post('pets/feed', { ...place(a.tz, a.lang), ...(a.all ? { all: true } : a.id ? { id: a.id } : {}) });
    case 'petactive': return post('pets/active', { id: a.id });
    case 'worldhelp': return post('pets/world/help', { district: a.district, project: a.project, day: a.day });
    case 'petforget': return a.id ? remove('pets/facts/' + a.id) : post('pets/forget');
    case 'petmemory': if (a.memory.trim()) check(a.memory.trim(), 6000); return post('pets/memory', { memory: a.memory.trim() });
    case 'announcements': return get('announcements' + (a.before ? '?before=' + a.before : ''));
    case 'announce': if (a.body.trim() || !a.pictures?.length) check(a.body.trim(), 2000);
      return post('announcements', { body: a.body.trim(), pictures: a.pictures ?? [] });
    case 'announceedit': check(a.body.trim(), 2000); return put('announcements/' + a.id, { body: a.body.trim() });
    case 'announceremove': return remove('announcements/' + a.id);
    case 'announceread': return post('announcements/read', { upto: a.upto });
    case 'adventure': return battle('battle/adventure?tz=' + a.tz);
    case 'battlestart': return battle('battle/start', { chapter: a.chapter, stage: a.stage, team: a.team });
    case 'battleround': return battle(`battle/${a.id}/round`, { round: a.round, picks: a.picks });
    case 'battleleave': return battle(`battle/${a.id}/leave`, {});
    case 'battle': return battle('battle/' + a.id);
    // A red envelope is a payment, which only the wallet can make.
    default: throw 'unavailable';
  }
}

const wait = (ms: number) => new Promise(done => setTimeout(done, ms));

async function send(r: TextRequest): Promise<Receipt> {
  const { chat } = r;
  const body = r.body.trim();
  const media = !!r.gif || !!r.pictures?.length;
  if (r.sticker ? media || body : (r.pictures?.length ?? 0) > 4 || (r.gif && r.pictures?.length)
    || (media && body && chat.kind !== 'room') || (r.shout && chat.kind !== 'room')) throw 'invalid';
  if (!r.sticker && (body || !media)) check(body, chat.kind === 'room' ? 500 : 2000);
  let path: string;
  if (chat.kind === 'person') {
    // Never to someone who took this name since.
    const found = await people(r.viewer, chat.name);
    if (!found.people.some((p: { id: number; name: string }) => p.id === chat.id && p.name === chat.name)) throw 'not-found';
    path = `users/${chat.name}/messages`;
  } else { await same(r.viewer); path = base(chat) + '/messages'; }
  // The message has an id of its own, so sending it again while the connection is bad never posts it twice.
  const message = { body, reply_to: r.replyTo ?? null, gif: r.gif ?? null, pictures: r.pictures ?? [],
    client_id: r.clientId && /^[\w-]{8,64}$/.test(r.clientId) ? r.clientId : crypto.randomUUID(),
    ...(r.shout ? { shout: true } : {}), ...(r.effect ? { effect: r.effect } : {}), ...(r.sticker ? { sticker: r.sticker } : {}) };
  const until = Date.now() + 300_000;
  for (let pause = 2000; ; pause = Math.min(pause * 2, 15_000)) {
    try { return receipt(chat, await post(path, message), !!r.shout); }
    catch (error) {
      if (error !== 'unconfirmed' || Date.now() > until) throw error;
      await wait(pause);
      await same(r.viewer).catch(error => { if (error === 'account-changed' || error === 'signed-out') throw error; });
    }
  }
}

export function receipt(chat: Chat, answer: any, shout: boolean): Receipt {
  const private_ = chat.kind === 'direct' || chat.kind === 'person';
  const id = private_ ? answer.message?.id : answer.id;
  if (!id || (private_ && !answer.conversation)) throw 'unconfirmed';
  return { id, conversation: private_ ? answer.conversation : null, bot: answer.bot,
    ...(answer.consolidate === true ? { consolidate: true } : {}),
    ...(shout && 'shout' in answer ? { shout: answer.shout } : {}),
    ...(shout && typeof answer.shout_error === 'string' ? { shout_error: answer.shout_error } : {}) };
}

export const messages: Messenger = {
  youtube: 'direct', inbox, status, thread, search, people, send, picture: pictureUrl,
  action: act,
  world: async (viewer, district) => {
    if (viewer) await same(viewer, true);
    return get('pets/world' + (district === undefined ? '' : '?district=' + district));
  },
  savePostcard: async png => {
    const link = document.createElement('a');
    link.href = URL.createObjectURL(picture(png, ['png']));
    link.download = 'Orienverse.png';
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
    return true;
  },
};

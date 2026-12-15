import type { Post } from '../services/community.ts';
import { ogLink, ogPicture } from './og.ts';
import { squareGif, tallGif } from './gif.ts';
import { chatKey, type Action, type Chat, type Envelope, type Group, type Result, type Wheel, type Inbox, type Message, type Messenger, type Person, type Thread } from '../services/messages.ts';

// Entirely in memory. The preview has no native messaging commands or network access.
export function sampleMessenger(): Messenger & { sharePost(post: Post, body: string): number } {
  const copy = <T,>(value: T): T => value == null ? value : JSON.parse(JSON.stringify(value));
  const me = { id: 1, name: 'rowan', verified: true, banned: false, moderator: true, admin: true, look: { name: 'name-mint', frame: 'frame-mint', emblem: 'sign-sagittarius' } };
  const people: Person[] = ['mira', 'alex_m', 'river', 'jules', 'jonah', 'liam', 'lena'].map((name, index) => ({ name, id: index + 2 }));
  // A few looks from the Rays shop, so chats show frames, name colours and bubbles.
  people[0]!.look = { name: 'name-aurora', font: 'font-orbitron', frame: 'frame-eclipse', bubble: 'bubble-sweep', emblem: 'sign-leo' };
  people[1]!.look = { name: 'name-neon-pink', font: 'font-pacifico', size: 'size-larger', frame: 'frame-halo', bubble: 'bubble-rainbow', emblem: 'sign-aquarius' };
  people[3]!.look = { name: 'name-lagoon', frame: 'frame-hexagon', bubble: 'bubble-lagoon' };
  people[4]!.look = { name: 'name-gold-leaf', font: 'font-cinzel', frame: 'frame-black-hole', bubble: 'bubble-galaxy', emblem: 'planet-saturn' };
  let next = 10;
  const now = Math.floor(Date.now() / 1000);
  function message(author: Person, minutes: number, body: string): Message {
    return { id: ++next, kind: 'text', author, created: now - minutes * 60, body, mine: author.id === me.id, sender: author.id };
  }
  const room: Thread = { you: me, here: { count: 4, people: [me, ...people.slice(0, 3)] }, messages: [
    message(people[0]!, 185, 'Has anyone tried the new Explorer yet?'),
    message(people[1]!, 182, 'Yep. You can click a bar to open that hour’s checkpoint.'),
    { ...message(me, 165, 'That’s how I found my first mining reward this morning.'), reactions: [{ emoji: '🎉', count: 3, me: false }] },
    message(people[3]!, 76, 'Congrats! How long did you leave it running?'),
    message(me, 72, 'A couple of hours on the Mac mini.'),
    message(people[0]!, 4, 'Nice. I’m going to try mine after work.'),
    message(people[1]!, 3, 'Thats true 🦉'),
    message(people[0]!, 3, 'Haha yes'),
    message(people[0]!, 3, 'And a second short one right after'),
    { ...message(people[1]!, 2, 'For anyone new: https://orien.network/try/'), link: ogLink },
    { ...message(people[3]!, 1, ''), gif: tallGif },
    { ...message(me, 1, ''), gif: squareGif },
  ] };
  room.messages[1]!.earned = 2;
  const inbox: Inbox = { roomRead: 0, name: me.name, me: me.id, room, conversations: [], groups: [] };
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
  direct(people[0]!, [park, message(people[0]!, 11, 'Six works for me. See you there!'),
    pic(message(me, 9, 'Returning soon to Orien Wallet'), 'sample-2'),
    { ...pic(message(people[0]!, 6, 'This is the spot by the lake'), 'sample-3'), reply_to: { id: park.id, body: park.body, author_name: me.name } },
    pic(message(people[0]!, 5, ''), 'sample-4'),
    { ...message(me, 3, 'Here’s the link for your brother https://orien.network/try/'), link: ogLink },
    { ...message(people[0]!, 2, ''), kind: 'gif', gif: tallGif }], true);
  direct(people[1]!, [message(people[1]!, 90, 'I’ll send the notes this afternoon.')]);
  direct(people[2]!, [message(people[2]!, 1471, 'Coffee tomorrow?'), message(people[2]!, 1470, 'I’m free any time after ten.'),
    message(me, 1450, 'Sounds good. Usual place?'), message(me, 1449, 'I’ll bring the hardware wallet.')]);
  direct(people[3]!, [message(people[3]!, 3280, 'Just got home. Thanks again!')]);
  const last = message(people[4]!, 45, 'The build is ready to try.');
  const group = { id: 2, name: 'Weekend projects', count: 4, last, updated: last.created, unread: true };
  inbox.groups.push(group);
  // As the server does: group members come without their looks.
  threads.set('group:2', { group: { ...group, admin: true, max: 50 }, members: [me, ...people.slice(2, 5)].map(({ look: _, ...member }) => member), me: me.id, messages: [message(me, 322, 'How’s the game coming along?'),
    { ...message(people[3]!, 60, 'Notes from today: https://explorer.orien.network/'), link: { url: 'https://explorer.orien.network/', site: 'Orien Explorer',
      title: 'Orien Explorer', description: 'Browse checkpoints and validators.', image: { name: 'sample-4', width: 96, height: 96 } } }, last,
    pic(message(people[2]!, 40, 'Returning soon to Orien Wallet'), 'sample-5'),
    { ...pic(message(me, 30, 'Looks great, ship it'), 'sample-1'), reply_to: { id: last.id, body: last.body, author_name: people[4]!.name } }] });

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
  const gift: Envelope = { id: ++next, orn: '2000000000', shares: 1, yours: false, left: 1,
    claims: [], state: 'open', expires: now + 86400, sender: people[4]! };
  direct(gift.sender, [{ ...message(gift.sender, 168, 'Red envelope'), kind: 'envelope', envelope: gift }]);
  const envelopes: Envelope[] = [gift];
  const wheel: Wheel = { prizes: ['1','2','5','10','25','50'].map(orn => ({ orn, chance: 1 })),
    hours: 8, tiers: [{ hours: 3, spins: 1 }, { hours: 8, spins: 2 }], spins: [], spins_left: 2,
    can_spin: true, next: now + 86400, remaining: '1000' };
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
      case 'profile': return { account: [me, ...people].find(p => p.id === a.id), takes_messages: true };
      case 'listing': return { listing: { title: 'Studio print', description: 'A limited-edition print.' } };
      case 'create': {
        const id = ++next;
        const members = [me, ...people.filter(p => a.members.includes(p.name))];
        if (!a.name.trim() || members.length < 2) throw 'invalid';
        const note = { ...message(me, 0, 'You created ' + a.name), kind: 'system' };
        const group: Group = { id, name: a.name, count: members.length, updated: now, last: note, unread: false };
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
        const envelope: Envelope = { id: ++next, orn: a.orn, shares: a.shares, yours: true,
          left: a.shares, claims: [], state: 'open', expires: now + 86400, sender: me };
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
      case 'wheel': return wheel;
      case 'spin': {
        if (!wheel.can_spin) throw 'refused';
        const slot = wheel.spins_left--;
        wheel.can_spin = wheel.spins_left > 0;
        const orn = wheel.prizes[slot]!.orn;
        wheel.spins.push({ slot, orn, wallet: 'sample-main-only', status: 'paid' });
        append({ kind: 'room' }, { ...message(me, 0, 'Lucky wheel'), wheel: { orn, turn: slot } });
        return wheel;
      }
      default: throw 'unavailable';
    }
    return {};
  }
  return {
    sharePost(post, body) {
      const shared = { ...message(me, 0, body), post: copy(post) };
      room.messages.push(shared);
      return shared.id;
    },
    async inbox() { return copy(inbox); },
    async status() {
      const latest = room.messages.at(-1);
      const unread = inbox.conversations.find(c => c.unread && c.last);
      return { me: me.id, notice: unread ? { conversation: unread.id, message: unread.last!.id } : undefined, roomRead: inbox.roomRead ?? 0, latest: latest?.id, mine: latest?.mine,
        privateUnread: [...inbox.groups, ...inbox.conversations].filter(c => c.unread).length };
    },
    async thread(_, chat, before, _cursor, open) {
      const row = summary(chat);
      if (row && open && !before) row.unread = false;
      return copy(get(chat));
    },
    async people(_, term) { return { people: copy(people.filter(p => p.name.includes(term.toLowerCase()))) }; },
    async picture(name) {
      if (name.startsWith('data:image/')) return name;
      const image = images.get(name);
      if (!image) throw 'not-found';
      return image;
    },
    async action<A extends Action>(_: number | null, request: A) { return copy(action(request)) as Result<A['kind']>; },
    async send({ chat, body, replyTo, gif, pictures }) {
      if (chat.kind === 'person') {
        if (!threads.has('direct:' + chat.id)) direct({ id: chat.id, name: chat.name }, []);
        chat = { kind: 'direct', id: chat.id };
      }
      const data = get(chat);
      if (data.conversation?.blocked) throw 'blocked';
      const sent = message(me, 0, body);
      sent.created = Math.floor(Date.now() / 1000);
      if (gif) { sent.gif = gif; sent.kind = chat.kind === 'room' ? 'text' : 'gif'; }
      if (pictures?.length) {
        sent.pictures = pictures.map(name => ({ name, width: 320, height: 240 }));
        if (chat.kind !== 'room') sent.kind = 'photo';
      }
      sent.mentions = people.filter(person => body.includes('@' + person.name));
      const quote = data.messages.find(m => m.id === replyTo);
      const writer = quote && (quote.author ?? [me, ...people].find(p => p.id === quote.sender));
      if (quote) sent.reply_to = { id: quote.id, body: quote.body, author_name: writer?.name ?? '' };
      if (chat.kind === 'direct') delete sent.author;
      append(chat, sent);
      return { id: sent.id, conversation: data.conversation?.id };
    },
  };
}

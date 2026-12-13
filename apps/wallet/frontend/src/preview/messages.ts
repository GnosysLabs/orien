import { chatKey, type Chat, type Inbox, type Message, type Messenger, type Person, type Thread } from '../services/messages.ts';

// Entirely in memory. The preview has no native messaging commands or network access.
export function sampleMessenger(): Messenger {
  const copy = <T,>(value: T): T => JSON.parse(JSON.stringify(value));
  const me = { id: 1, name: 'rowan', verified: true, banned: false };
  const people = ['mira', 'alex_m', 'river', 'jules', 'jonah', 'liam', 'lena'].map((name, index) => ({ name, id: index + 2 }));
  let next = 10;
  const now = Math.floor(Date.now() / 1000);
  function message(author: Person, minutes: number, body: string): Message {
    return { id: ++next, author, created: now - minutes * 60, body, mine: author.id === me.id, sender: author.id };
  }
  const room: Thread = { you: me, messages: [
    message(people[0]!, 185, 'Has anyone tried the new Explorer yet?'),
    message(people[1]!, 182, 'Yep. You can click a bar to open that hour’s checkpoint.'),
    { ...message(me, 165, 'That’s how I found my first mining reward this morning.'), reactions: [{ emoji: '🎉', count: 3, me: false }] },
    message(people[3]!, 76, 'Congrats! How long did you leave it running?'),
    message(me, 72, 'A couple of hours on the Mac mini.'),
    message(people[0]!, 4, 'Nice. I’m going to try mine after work.'),
  ] };
  const inbox: Inbox = { name: me.name, me: me.id, room, conversations: [], groups: [] };
  const threads = new Map<string, Thread>([['room', room]]);
  function direct(person: Person, messages: Message[], unread = false) {
    const last = messages[messages.length - 1] ?? null;
    const conversation = { id: person.id, with: person.id, with_name: person.name, unread, blocked: false,
      updated: last?.created ?? now, last };
    inbox.conversations.push(conversation);
    threads.set('direct:' + person.id, { messages, conversation, me: me.id });
  }
  direct(people[0]!, [message(me, 97, 'Want to meet at the park before dinner?'), message(people[0]!, 11, 'Six works for me. See you there!')], true);
  direct(people[1]!, [message(people[1]!, 90, 'I’ll send the notes this afternoon.')]);
  direct(people[2]!, [message(people[2]!, 1470, 'Coffee tomorrow?'), message(me, 1450, 'Sounds good. Usual place?')]);
  direct(people[3]!, [message(people[3]!, 3280, 'Just got home. Thanks again!')]);
  const last = message(people[4]!, 45, 'The build is ready to try.');
  const group = { id: 2, name: 'Weekend projects', count: 4, last, updated: last.created, unread: true };
  inbox.groups.push(group);
  threads.set('group:2', { group, me: me.id, messages: [message(me, 322, 'How’s the game coming along?'), last] });

  function get(chat: Chat) {
    const data = threads.get(chatKey(chat));
    if (!data) throw 'not-found';
    return data;
  }
  return {
    async inbox() { return copy(inbox); },
    async thread(_, chat) { return copy(get(chat)); },
    async people(_, term) { return { people: people.filter(p => p.name.includes(term.toLowerCase())) }; },
    async send({ chat, body, replyTo }) {
      if (chat.kind === 'person') {
        direct({ id: chat.id, name: chat.name }, []);
        chat = { kind: 'direct', id: chat.id };
      }
      const data = get(chat);
      const sent = message(me, 0, body);
      sent.created = Math.floor(Date.now() / 1000);
      const quote = data.messages.find(m => m.id === replyTo);
      if (quote) sent.reply_to = { id: quote.id, body: quote.body, author_name: quote.author!.name };
      data.messages.push(sent);
      const row = data.conversation ?? (chat.kind === 'group' ? inbox.groups.find(g => g.id === data.group?.id) : undefined);
      if (row) { row.last = sent; row.updated = sent.created; row.unread = false; }
      return { id: sent.id, conversation: data.conversation?.id };
    },
  };
}

import type { Label } from '../labels.ts';

export type Person = { id: number; name: string; picture?: string | null };
export type Chat =
  | { kind: 'room' }
  | { kind: 'direct' | 'group'; id: number }
  | { kind: 'person'; id: number; name: string };

export interface Message {
  id: number;
  created: number;
  body: string;
  kind?: string;
  edited?: number;
  sender?: number;
  author?: Person | null;
  mine?: boolean;
  amount?: string | number | null;
  reply_to?: { id: number; author_name: string; body: string } | null;
  reactions?: { emoji: string; count: number; me: boolean }[];
  pictures?: { name: string; width: number; height: number }[];
  gif?: unknown;
  envelope?: unknown;
}

interface Summary { id: number; updated: number; unread: boolean; last: Message | null }
export interface Conversation extends Summary {
  with: number; with_name: string; with_picture?: string | null;
  listing_title?: string | null; blocked: boolean;
}
export interface Group extends Summary { name: string; count: number }

export interface Thread {
  messages: Message[];
  more?: boolean;
  you?: (Person & { verified: boolean; banned: boolean }) | null;
  me?: number;
  group?: Pick<Group, 'id' | 'name' | 'count'>;
  conversation?: Conversation;
}
export interface Inbox {
  me: number | null;
  name: string | null;
  room: Thread;
  conversations: Conversation[];
  groups: Group[];
}
export type Draft = { body: string; reply?: { id: number; author: string; body: string }; sending?: boolean; issue?: string };
export type ThreadRow = {
  chat: Chat; name: string; picture?: string | null; last?: Message | null; unread?: boolean;
  updated?: number; peer?: number; listing?: string | null; blocked?: boolean; count?: number;
};
export type MessageQuery =
  | { kind: 'inbox' }
  | { kind: 'thread'; chat: Chat; before?: number }
  | { kind: 'people'; term: string };
export type TextRequest = { viewer: number; chat: Chat; body: string; replyTo?: number };
export type Receipt = { id: number; conversation?: number | null };
export interface Messenger {
  inbox(viewer: number | null): Promise<Inbox>;
  thread(viewer: number | null, chat: Chat, before?: number): Promise<Thread>;
  people(viewer: number, term: string): Promise<{ people: Person[] }>;
  send(request: TextRequest): Promise<Receipt>;
  picture?(name: string): Promise<string>;
}

export function chatKey(chat: Chat) {
  return chat.kind === 'room' ? 'room' : chat.kind + ':' + chat.id;
}

export function rows(inbox: Inbox, room: string): ThreadRow[] {
  const others: ThreadRow[] = [
    ...inbox.conversations.map(c => ({
      chat: { kind: 'direct' as const, id: c.id }, name: c.with_name, peer: c.with, picture: c.with_picture,
      last: c.last, updated: c.updated, unread: c.unread, listing: c.listing_title, blocked: c.blocked,
    })),
    ...inbox.groups.map(g => ({
      chat: { kind: 'group' as const, id: g.id }, name: g.name, count: g.count,
      last: g.last, updated: g.updated, unread: g.unread,
    })),
  ];
  const last = inbox.room.messages[inbox.room.messages.length - 1];
  return [{ chat: { kind: 'room' }, name: room, last, updated: last?.created },
    ...others.sort((a, b) => (b.updated ?? 0) - (a.updated ?? 0))];
}

export function messageText(message: Message, t: (key: Label) => string): string {
  if (message.kind === 'deleted') return t('message removed');
  if (message.kind === 'request') return t('Payment request');
  if (message.kind === 'paid') return t('Marked as paid');
  if (message.kind === 'envelope' || message.envelope) return t('Sent a red envelope');
  if (message.kind === 'gif' || message.gif) return t('Sent a GIF');
  if (message.kind === 'photo' || message.pictures?.length) return message.body && message.body !== 'Photo' ? message.body : t('Sent a picture');
  return message.body;
}

// A fresh page replaces the overlapping range, including edits and removals.
// Keep older pages only if there is no gap between the two reads.
export function mergeThread(previous: Thread | undefined, page: Thread, older = false): Thread {
  if (!previous) return page;
  if (older) {
    const first = previous.messages[0]?.id ?? Infinity;
    return { ...previous, more: page.more, messages: [...page.messages.filter(m => m.id < first), ...previous.messages] };
  }
  const first = page.messages[0]?.id;
  if (page.more && first && previous.messages.some(m => m.id === first)) {
    const prefix = previous.messages.filter(m => m.id < first);
    if (prefix.length) return { ...page, more: previous.more, messages: [...prefix, ...page.messages] };
  }
  return page;
}

export function submitOnEnter(event: Pick<KeyboardEvent, 'key' | 'isComposing' | 'shiftKey' | 'keyCode'>) {
  return event.key === 'Enter' && !event.shiftKey && !event.isComposing && event.keyCode !== 229;
}

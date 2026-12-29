import { wheelWin, type Chat, type Message, type Messenger, type Thread } from '../../services/messages.ts';

/** What was typed, as the words to look for: in any order, in any case. */
export const searchWords = (term: string) => term.toLowerCase().split(/\s+/).filter(word => word && word !== '@').slice(0, 8);

/** The words of a message that has everything looked for, in what it says or in
 *  who said it, as the Market compares them (chat_search.rs). `shown` is how the
 *  chat puts it, `others` its translation and a shared post's words. */
export function foundText(message: Message, words: string[], author: string, shown: string, others: (string | null | undefined)[] = []): string | undefined {
  if (!words.length || message.kind === 'deleted' || message.kind === 'system' || wheelWin(message)) return;
  // A private photo's or GIF's body only says that it is one.
  const body = message.kind === 'photo' || message.kind === 'gif' ? '' : message.body;
  const texts = [...others, body].filter(text => !!text) as string[];
  const small = texts.map(text => text.toLowerCase()), name = author.toLowerCase();
  if (!words.every(word => small.some(text => text.includes(word)) ||
    (word[0] === '@' ? name.startsWith(word.slice(1)) : name.includes(word)))) return;
  const has = (text: string) => words.some(word => text.toLowerCase().includes(word));
  return [others[0], shown, ...texts].find(text => !!text && has(text)) ?? (others[0] || shown);
}

/** The part of `text` around the first match, cut into plain and matching pieces: every second one matches. */
export function excerpt(text: string, words: string[]): string[] {
  const line = text.replace(/\s+/g, ' ').trim();
  if (!words.length) return [line];
  const escaped = [...words].sort((a, b) => b.length - a.length).map(word => word.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
  const found = new RegExp('(' + escaped.join('|') + ')', 'giu');
  const at = line.search(found);
  let from = 0;
  if (at > 60) {
    const space = line.indexOf(' ', at - 45);
    from = space >= 0 && space < at ? space + 1 : at - 20;
    if (/[\udc00-\udfff]/.test(line[from]!)) ++from;
  }
  const pieces = line.slice(from, from + 400).split(found);
  if (from) pieces[0] = '…' + pieces[0];
  return pieces;
}

export interface Found { messages: Message[]; /** There may be more, further back. */ more: boolean }

/** Pages read back at a time from a Market that can't search yet. */
const PAGES = 12;

/** One chat's messages from before the loaded ones, searched a step at a time.
 *  The Market looks through all of them. One from before it could is read back
 *  page by page instead, and what was read is kept for the next words. */
export class PastSearch {
  private unable = false;
  private kept: Message[] = [];
  private before?: number;
  private older: boolean;
  private turn: Promise<unknown> = Promise.resolve();
  private client: Pick<Messenger, 'thread' | 'search'>;
  private viewer: number | null;
  private chat: Chat;

  constructor(client: Pick<Messenger, 'thread' | 'search'>, viewer: number | null, chat: Chat, page: Pick<Thread, 'messages' | 'more' | 'ahead'>) {
    this.client = client;
    this.viewer = viewer;
    this.chat = chat;
    // An older stretch has newer messages past its end: from the newest, then.
    this.before = page.ahead ? undefined : page.messages[0]?.id;
    this.older = !!(page.ahead || page.more);
  }

  /** Searches for `term` until something is found or there is no more. `add` gets each step's finds.
   *  `lang`: the language messages are translated into, for the Market's kept translations. */
  async run(term: string, matches: (message: Message) => boolean, alive: () => boolean, add: (found: Found) => void, next?: number, lang?: string): Promise<number | undefined> {
    if (this.chat.kind !== 'room' && this.chat.kind !== 'group') return;
    if (this.client.search && !this.unable) {
      try {
        for (;;) {
          const answer = await this.client.search(this.viewer, this.chat, term, next, lang);
          if (!alive()) return;
          // The Market stops after so many messages, even with nothing found.
          const done = !answer.next || answer.next === next || answer.messages.length > 0;
          next = answer.next ?? undefined;
          add({ messages: answer.messages, more: !!next });
          if (done) return next;
        }
      } catch (error) {
        if (error !== 'not-found') throw error;
        this.unable = true;
      }
    }
    // One at a time: two would read the same pages.
    const mine = this.turn.catch(() => {}).then(() => this.readBack(matches, alive, add));
    this.turn = mine;
    await mine;
    return;
  }

  private async readBack(matches: (message: Message) => boolean, alive: () => boolean, add: (found: Found) => void) {
    if (!alive()) return;
    add({ messages: this.kept.filter(matches), more: this.older });
    for (let pages = 0, found = 0; pages < PAGES && found < 20 && this.older; ++pages) {
      const page = await this.client.thread(this.viewer, this.chat, this.before);
      const first = page.messages[0]?.id;
      this.older = !!page.more && !!first && first !== this.before;
      this.before = first ?? this.before;
      this.kept.push(...page.messages);
      if (!alive()) return;
      const hits = page.messages.filter(matches);
      found += hits.length;
      add({ messages: hits, more: this.older });
    }
  }
}

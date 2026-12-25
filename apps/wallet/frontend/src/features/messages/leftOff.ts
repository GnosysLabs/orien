import { wheelWin, type Message, type Thread } from '../../services/messages.ts';

/** Fewer missed messages than this are in sight anyway: nothing to jump back to. */
export const MISSED = 5;

/** Where the reader left off in the group chat, when enough was said after `read`. */
export function leftOff(messages: Message[], read: number, viewer: number | null): number | undefined {
  if (!(read > 0)) return;
  const missed = messages.filter(m => m.id > read && !wheelWin(m) && !(m.mine ?? (!!viewer && (m.sender ?? m.author?.id) === viewer)));
  return missed.length >= MISSED ? read : undefined;
}

/** Whether the loaded messages go back as far as `left`. */
export const reaches = (page: Pick<Thread, 'messages' | 'more'>, left: number) =>
  !page.more || (page.messages[0]?.id ?? Infinity) <= left;

/** The chat around `left`: a page up to it and the page after it. It joins what's
 *  loaded when they meet. Otherwise it stands alone, with newer messages `ahead`. */
export function around(page: Thread, upto: Thread, after: Thread): Thread {
  const found = [...upto.messages, ...after.messages];
  const last = found.at(-1)?.id ?? 0;
  if (!after.more || last >= (page.messages[0]?.id ?? Infinity)) {
    const known = new Map(page.messages.map(m => [m.id, m]));
    return { ...page, more: upto.more, ahead: undefined,
      messages: [...found.map(m => known.get(m.id) ?? m), ...page.messages.filter(m => m.id > last)] };
  }
  return { ...page, messages: found, more: upto.more, ahead: true, version: Math.min(upto.version ?? 0, after.version ?? 0) };
}

import { chatKey, type Chat, type Messenger, type Receipt } from '../../services/messages.ts';
import type { Mailbox } from './mailbox.svelte.ts';
import { problem, rewordable, type Outgoing } from './model.ts';

/** The Messages page while it's open: what only it can show of a send. */
export type OutboxView = {
  /** The open chat's key. */
  open(): string;
  /** A message's photos have their names on Orien Network. */
  photos(out: Outgoing): void;
  /** Orien Network took a message written in `from`; `chat` is where it is now. */
  sent(from: string, chat: Chat, receipt: Receipt, out: Outgoing): void;
  /** The sign-in ended or changed. */
  expired(error: unknown): unknown;
};

/** After Orien Network takes a message: its draft learns what it answered, and
 *  a first message moves the chat's draft and waiting messages to its conversation. */
export function received(mailbox: Mailbox, from: string, chat: Chat, receipt: Receipt) {
  const { drafts, outbox } = mailbox;
  const draft = drafts[from], to = chatKey(chat);
  if (draft) {
    draft.consolidate = receipt.consolidate === true;
    if (receipt.bot === 'busy') draft.issue = 'OrienBot is busy. Try again in a few minutes.';
  }
  if (to === from) return;
  // Unless something is written there already: the conversation can be opened before the answer comes.
  if (draft && !drafts[to]?.body.trim()) drafts[to] = draft;
  delete drafts[from];
  const moving = outbox[from] ?? [];
  for (const out of moving) out.chat = chat;
  delete outbox[from];
  outbox[to] = [...(outbox[to] ?? []), ...moving];
}

/** Sends what waits in a chat, one at a time, in the order written. One that
 *  doesn't go stays with Try again; the ones after it still go. It belongs to
 *  the mailbox, not the page, so leaving Messages neither stops it nor loses an
 *  answer. It stops when the mailbox is another account's, or nobody's. */
export async function flush(mailbox: Mailbox, messenger: Messenger, from: string) {
  // Another account or a locked wallet starts a new set, so this one also says whose messages these are.
  const flushing = mailbox.flushing, me = mailbox.viewer;
  const current = () => mailbox.flushing === flushing;
  if (!me || flushing.has(from)) return;
  flushing.add(from);
  let at = from;
  try {
    while (current()) {
      const out = mailbox.outbox[at]?.find(item => item.id == null && !item.failed);
      if (!out) return;
      try {
        for (const photo of out.photos ?? []) {
          photo.uploaded ??= (await messenger.action(me, { kind: 'upload', data: photo.data })).name;
          if (!current()) return;
          if (!photo.uploaded) throw 'unconfirmed';
        }
        mailbox.view?.photos(out);
        const receipt = await messenger.send({ chat: out.chat, viewer: me, body: out.body, replyTo: out.reply?.id, gif: out.gif,
          pictures: out.photos?.map(photo => photo.uploaded!), clientId: out.clientId,
          ...(out.effect ? { effect: out.effect } : {}), ...(out.sticker ? { sticker: out.sticker } : {}) });
        if (!current()) return;
        if (!receipt.id || (out.chat.kind === 'person' && !receipt.conversation)) throw 'unconfirmed';
        // Before anything else: with its id, it's never sent again.
        out.id = receipt.id;
        const chat = out.chat.kind === 'person' ? { kind: 'direct' as const, id: receipt.conversation! } : out.chat;
        const written = at, to = chatKey(chat);
        received(mailbox, written, chat, receipt);
        // A first message made the conversation: the rest go there.
        if (to !== at) {
          flushing.delete(at);
          at = flushing.has(to) ? '' : to;
          if (at) flushing.add(at);
        }
        mailbox.view?.sent(written, chat, receipt, out);
        if (!at) return;
      } catch (error) {
        if (!current()) return;
        // It went: only showing it failed.
        if (out.id != null) { console.error(error); continue; }
        if (['signed-out', 'account-changed', 'locked'].includes(String(error))) {
          mailbox.view?.expired(error);
          mailbox.account(undefined);
          return;
        }
        const draft = mailbox.drafts[at];
        // What it says has to change: back in the box, when the box is on screen and free.
        if (rewordable(error) && mailbox.view?.open() === at && draft && !draft.body.trim() && !draft.photos?.length && !draft.gif && !draft.edit && !out.sticker) {
          draft.body = out.body;
          if (out.photos?.length) draft.photos = out.photos;
          else if (out.gif) draft.gif = out.gif;
          draft.reply ??= out.reply;
          if (out.effect && !/^effect-/.test(String(error))) draft.effect ??= out.effect;
          mailbox.outbox[at] = (mailbox.outbox[at] ?? []).filter(item => item !== out);
        } else {
          // Try again sends it once however it went, so no "refresh first" here.
          out.failed = problem(error === 'unconfirmed' ? 'offline' : error);
          // Try again sends it without an effect that isn't yours.
          if (/^effect-/.test(String(error))) out.effect = undefined;
        }
        if (draft) draft.issue = out.failed ?? problem(error);
      }
    }
  } finally { if (at) flushing.delete(at); }
}

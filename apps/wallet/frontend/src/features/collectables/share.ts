import { getContext, setContext } from 'svelte';
import type { CollectableRow, CommunityClient } from '../../services/community.ts';
import type { Chat, Messenger, Person } from '../../services/messages.ts';
import type { MessageTarget } from '../messages/mailbox.svelte.ts';
import type { BoardOffer, ReadBoard } from '../exchange/share.ts';
import type { AppSource } from '../apps/share.ts';
import { clipUrl } from './collections.ts';

export type Piece = { collection: string; n: number };
export type SharedPiece = Piece & { url: string; caption: string };
/** The public feed, the group chat, or one person's direct messages. */
export type Destination = 'community' | 'room' | Person;
export type Sharing = {
  viewer?: number | null;
  client?: CommunityClient;
  open?: (piece: Piece, buy?: CollectableRow) => void;
  /** Opens an OrienTube video, from this chat if it's shared in one.
   *  Absent where OrienTube can't play yet. */
  watch?: (id: string, chat?: MessageTarget) => void;
  /** Opens someone's page in OrienTube. Absent where OrienTube can't play yet. */
  creator?: (name: string) => void;
  /** Reads the Market's list of open Exchange offers, and what became of others (exchange/share.ts). */
  offers?: ReadBoard;
  /** Opens the Exchange with this offer filled in, to look over before anything is bought or sold.
   *  Absent where there is no Exchange, as on phones. */
  trade?: (offer: BoardOffer) => void;
  /** Reads Discover for the cards of shared apps (apps/share.ts). Absent: they ask the Market. */
  apps?: AppSource;
  /** Opens an app's page in Apps, from this chat if it's shared in one. Absent where there are no apps, as on phones. */
  openApp?: (id: string, chat?: MessageTarget) => void;
  /** `picture` is a JPEG data URL to send with the words. */
  send?: (destination: Destination, body: string, clientId: string, picture?: string) => Promise<unknown>;
  /** Who can be sent a direct message: with no name, the people last written with. */
  people?: (name: string) => Promise<Person[]>;
};
const key = Symbol('collectable sharing');
export const setSharing = (scope: Sharing) => setContext(key, scope);
export const sharing = () => getContext<Sharing | undefined>(key);

export const chatOf = (destination: 'room' | Person): Chat =>
  destination === 'room' ? { kind: 'room' } : { kind: 'person', id: destination.id, name: destination.name };

/** Sends a picture with its words, if any. The group chat and Community keep the two together;
 *  a direct message takes the words first, then the picture, as Messages sends them. Trying
 *  again with the same `clientId` never sends either part to a chat twice. */
export async function sendPicture(community: CommunityClient, messenger: Messenger | undefined, viewer: number,
  destination: Destination, body: string, clientId: string, picture: string) {
  if (destination === 'community') {
    const { name } = await community.request(viewer, { kind: 'upload', data: picture });
    if (!name) throw 'unconfirmed';
    return community.request(viewer, { kind: 'publish', post: { body, pictures: [name] } });
  }
  if (!messenger) throw 'unavailable';
  const chat = chatOf(destination), room = destination === 'room';
  const { name } = await messenger.action(viewer, { kind: 'upload', data: picture });
  if (!name) throw 'unconfirmed';
  if (!room && body) await messenger.send({ viewer, chat, body, clientId: clientId + '-words' });
  return messenger.send({ viewer, chat, body: room ? body : '', pictures: [name], clientId });
}

// Older clients see a playable public link. Only an exact official URL on the
// last line identifies a piece. Never take a seller, price or address from text.
export function sharedPiece(body?: string | null): SharedPiece | undefined {
  const match = /(?:^|\n)(https:\/\/orien\.network\/(?:media\/collectables\/1\/large\/(\d{2,3})\.mp4|api\/market\/collectables\/media\/(c[0-9a-f]{16})\/(\d{1,3})\/large\.mp4))$/.exec(body ?? '');
  if (!body || !match) return;
  const collection = match[3] ?? '1';
  const n = Number(match[2] ?? match[4]);
  if (match[1] !== clipUrl(collection, n)) return;
  return { collection, n, url: match[1], caption: body.slice(0, match.index).trimEnd() };
}

/** The words shown above a shared piece, video, offer or app: everything but its link, and the line
 *  that says an offer or app in words (the last one, whatever language `text` is translated into). */
export function captionOf(piece: { url: string; caption: string; line?: boolean } | undefined, text: string) {
  if (!piece) return text;
  if (!piece.caption) return '';
  if (!text.endsWith(piece.url)) return text;
  const said = text.slice(0, -piece.url.length).trimEnd();
  return piece.line ? said.slice(0, Math.max(0, said.lastIndexOf('\n'))).trimEnd() : said;
}

// Visible cards for the same account and collection share a single poll.
// Discard a late poll if a checkout or listing change supplied fresher data.
type Reader = { client: CommunityClient; update: (items: CollectableRow[]) => void };
type Watch = { readers: Set<Reader>; items?: CollectableRow[]; version: number; stop?: () => void };
const watches = new Map<string, Watch>();
export function updateListings(viewer: number, collection: string, items: CollectableRow[]) {
  const watch = watches.get(viewer + '/' + collection);
  if (!watch) return;
  watch.version++;
  watch.items = items;
  for (const reader of watch.readers) reader.update(items);
}
export function watchListings(viewer: number, collection: string, reader: Reader) {
  const id = viewer + '/' + collection;
  let watch = watches.get(id);
  if (!watch) {
    const group: Watch = { readers: new Set(), version: 0 };
    watches.set(id, group);
    watch = group;
    const refresh = async () => {
      const first = group.readers.values().next().value;
      if (!first) return;
      const version = group.version;
      try {
        const { items } = await first.client.request(viewer, { kind: 'collectables', collection });
        if (watches.get(id) === group && version === group.version) updateListings(viewer, collection, items);
      } catch { /* Retry on the next poll. The viewer always rechecks before review. */ }
      if (watches.get(id) === group) timer = setTimeout(refresh, 30_000);
    };
    let timer = setTimeout(refresh, 0);
    group.stop = () => clearTimeout(timer);
  }
  watch.readers.add(reader);
  if (watch.items) reader.update(watch.items);
  return () => {
    watch.readers.delete(reader);
    if (!watch.readers.size) {
      watch.stop?.();
      watches.delete(id);
    }
  };
}

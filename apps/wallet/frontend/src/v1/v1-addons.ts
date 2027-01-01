// Wallet 1.x's bridge to pets, the Rays shop and its looks. Built as one plain
// script (v2-addons.js) and loaded by ui/index.html before the old app's own
// script, so the 1.x UI can draw the same items without becoming Wallet 2.0.
import './packs.ts';
import './v1-addons.css';
import './shop-base.css';
import '../components/super.css';
import { mount, unmount } from 'svelte';
export { networkTabs, linkedRecipients, usernameTerm } from '../services/portfolio.ts';
export { photoGestures } from '../components/photoGestures.ts';
export { matchesMessage } from '../services/messages.ts';
// Lookalike addresses: the same rule for what is one, in Activity and on Send.
export { imitated, markSuspicious, resembles, shared } from '../services/lookalike.ts';
// Super reactions: the same prismatic burst and chip as Wallet 2.0.
// Reactions that show as they're tapped: new OrienV1.ReactionTaps().
export { ReactionTaps } from '../services/reactionTaps.ts';
export { superBurst, SUPER_PRICE } from '../components/superBurst.ts';
// Send with effect: the same canvas effects 2.0 plays over a chat
// (OrienV1.playSendEffect, sendEffectOf, firstPlay, sendEffects), and the same
// rule for when one plays (SendWatch).
import { firstPlay, playSendEffect, sendEffectOf, sendEffects, SendWatch } from '../features/looks/sendEffects.ts';
export { firstPlay, playSendEffect, sendEffectOf, sendEffects, SendWatch };
import type WalletConnect from '../features/walletconnect/WalletConnect.svelte';
import V1WalletConnect from './V1WalletConnect.svelte';
import V1Portfolio from './V1Portfolio.svelte';
import type { ComponentProps } from 'svelte';
import { packs } from '../preferences.svelte.ts';
import type { Label } from '../labels.ts';
import V1Nexus from './V1Nexus.svelte';
import V1Crew from './V1Crew.svelte';
import V1OrienTube from './V1OrienTube.svelte';
import V1Collectables from './V1Collectables.svelte';
import { clearBanners, warmBanners } from '../features/collectables/catalog.svelte.ts';
import { collectablesClient } from './collectables-client.ts';
import type { Invoke } from './crew-client.ts';
import V1Passport from './V1Passport.svelte';
import { covers } from '../features/passport/context.ts';
import V1ProfilePieces from './V1ProfilePieces.svelte';
import { sharedPiece as pieceIn, captionOf } from '../features/collectables/share.ts';
import { resume, sharedVideo } from '../features/orientube/share.ts';
export { captionOf };
import { sharedOffer } from '../features/exchange/share.ts';
import { sharedApp } from '../features/apps/share.ts';
import { linkedPost } from '../features/community/postLink.ts';
/** A collectable, an OrienTube video, an Exchange offer, a mini app or a Community post shared in a post or message. */
export const sharedPiece = (body?: string | null) => pieceIn(body) ?? sharedVideo(body) ?? sharedOffer(body) ?? sharedApp(body) ?? linkedPost(body);
import V1SharePost from './V1SharePost.svelte';
import V1SharedPiece from './V1SharedPiece.svelte';
import V1PieceViewer from './V1PieceViewer.svelte';
import type { Pay } from '../features/collectables/pay.ts';
import V1CrewInvite from './V1CrewInvite.svelte';
import V1Envelope, { type V1EnvelopeView } from './V1Envelope.svelte';
import type { Messenger } from '../services/messages.ts';
import { crewNotice, crewWin } from '../features/crew/notices.ts';
import { grantNames, inviteCode } from '../features/crew/crew.ts';
import V1World from './V1World.svelte';
import V1Shop from './V1Shop.svelte';
import V1Meme, { type V1MemeView } from './V1Meme.svelte';
import V1MemeMaker from './V1MemeMaker.svelte';
import { drawable } from '../features/memes/templates.ts';
import { typed } from '../features/memes/reader.ts';
import type { Meme } from '../features/memes/meme.ts';
import V1Stickers from './V1Stickers.svelte';
import Sticker from '../features/pets/Sticker.svelte';
import { MOOD_NAME, type StickerMood } from '../features/pets/stickers';
import { outfitOf } from '../features/pets/outfits';
import { forgetStickerShop, knownSticker } from './stickers';
import Hosted from './Hosted.svelte';
import Orien from '../features/pets/Orien.svelte';
import PetAvatar from '../features/pets/PetAvatar.svelte';
import Emblem from '../features/looks/Emblem.svelte';
import CrewEmblem from '../features/crew/Emblem.svelte';
import Effect from '../features/looks/Effect.svelte';
import Rain from '../features/looks/Rain.svelte';
import {
  beatOf as looksBeat, bubbleOf, byId, effectOf, emblemOf, envelopeOf, frameOf, items, paintName, slots, tabs, wear, wheelOf,
  type Item,
} from '../features/looks/looks';
import { envelopeLook, miniWheel, slice, SPECKS, wheelSkin, type WheelSkin } from '../features/looks/skins';
import { refit, track } from '../features/looks/fit';
export { refit };
import type { Look, Person, Slot } from '../services/community';
import V1Earnings, { type Given } from './V1Earnings.svelte';

let passportHost: V1Passport | undefined;
export function preparePassport(options?: ComponentProps<typeof V1Passport>) {
  if (passportHost) void unmount(passportHost);
  passportHost = undefined;
  covers.clear();
  if (!options) return;
  const target = document.getElementById('passport-mount')!;
  passportHost = mount(V1Passport, { target, props: options }) as V1Passport;
  const menu = document.getElementById('me-menu')!;
  passportHost.entry('menu', document.getElementById('me-passport'), 'menu', undefined, () => menu.hidden = true);
  passportHost.entry('notices', document.getElementById('nt-stamps'), 'notices');
}
export function passportProfile(member: Person, blocked: boolean) {
  if (!passportHost) return false;
  passportHost.entry('cover', document.getElementById('sl-passport'), 'cover', member);
  passportHost.entry('swap', blocked ? null : document.getElementById('sl-swap'), 'swap', member);
  return true;
}
export function passportMini(target: HTMLElement | null, member?: Person, close?: () => void) {
  passportHost?.entry('mini', target, 'swap', member, close);
}

let wc: V1WalletConnect | undefined;
export function walletConnect(options?: ComponentProps<typeof WalletConnect>) {
  if (wc) void unmount(wc);
  wc = options ? mount(V1WalletConnect, { target: document.querySelector('main')!, props: { language, options } }) as V1WalletConnect : undefined;
}
export function openWalletConnect() { wc?.manage(); }
export function leaveWalletConnect() { wc?.leave(); }

let shop: { host: HTMLElement; app: ReturnType<typeof mount> } | undefined;

let portfolio: { host: HTMLElement; app: ReturnType<typeof mount> } | undefined;
export function closePortfolio() {
  if (!portfolio) return;
  unmount(portfolio.app);
  if (portfolio.host.id === 'chain-home') {
    portfolio.host.hidden = true;
    portfolio.host.className = '';
    portfolio.host.dispatchEvent(new Event('network-closed'));
  } else portfolio.host.remove();
  portfolio = undefined;
}
export function openPortfolio(options: Omit<ComponentProps<typeof V1Portfolio>, 'language' | 'close'>) {
  if (shop || portfolio || crew || collectables) return;
  const host = options.tab === undefined ? document.createElement('div') : document.getElementById('chain-home')!;
  host.hidden = false;
  host.className = 'orien v1-addon-host';
  host.setAttribute('data-no-i18n', '');
  if (options.tab === undefined) document.body.appendChild(host);
  const app = mount(V1Portfolio, { target: host, props: { ...options, language: language(), close: closePortfolio } });
  portfolio = { host, app };
}

/** The Rays shop (or, with `pet`, the pet). `startTab` opens it on one of
 *  its tabs by label, e.g. 'Send effects'. */
export function openShop(options: { pet?: { changed: (readThrough?: number) => void }; gift?: Person; language?: string; startTab?: string; onClose?: (worn: Look | null) => void } = {}) {
  if (shop) return;
  closeStickers();
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host';
  host.setAttribute('data-no-i18n', '');
  document.body.appendChild(host);
  const close = (worn: Look | null) => {
    if (!shop) return;
    unmount(shop.app);
    shop.host.remove();
    shop = undefined;
    // The sticker pack, or the Orien and what it wears, may have changed there.
    forgetStickerShop();
    options.onClose?.(worn);
  };
  const app = mount(V1Shop, {
    target: host,
    props: { pet: options.pet, gift: options.gift, language: options.language || 'en', startTab: options.startTab, close },
  });
  shop = { host, app };
}

let earningsOn: { address: string; app: ReturnType<typeof mount> & { update(given: Given): void } } | undefined;
/** The staking earnings calculator in the Staking screen's Calculator tab, given that
 *  screen's figures each time it reads them. Another wallet starts it afresh. */
export function earnings(target: HTMLElement, given: Given) {
  if (earningsOn?.address === given.address) { earningsOn.app.update(given); return; }
  if (earningsOn) void unmount(earningsOn.app);
  target.classList.add('orien');
  const app = mount(V1Earnings, { target, props: { language: language(), first: given } }) as NonNullable<typeof earningsOn>['app'];
  earningsOn = { address: given.address, app };
}

let nexus: { host: HTMLElement; app: ReturnType<typeof mount> } | undefined;
export function closeNexus() {
  if (!nexus) return;
  const { host, app } = nexus;
  nexus = undefined;
  void unmount(app);
  host.remove();
}
export function openNexus(options: Omit<ComponentProps<typeof V1Nexus>, 'language' | 'close'>) {
  if (nexus || shop || village || crew || collectables) return;
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host';
  host.setAttribute('data-no-i18n', '');
  document.body.appendChild(host);
  const app = mount(V1Nexus, { target: host, props: { ...options, language: language(), close: closeNexus } });
  nexus = { host, app };
}

export { forgetPages } from './last-answers.ts';

let crew: { host: HTMLElement; app: ReturnType<typeof mount> & { inside(): boolean; follow(link: CrewLink): void; back(): void } } | undefined;
export function closeCrew() {
  if (!crew) return;
  const { host, app } = crew;
  crew = undefined;
  void unmount(app);
  host.remove();
}
/** The 2.0 Crew page: OrienV1.openCrew({ viewer, invoke, current, signIn, link }).
 *  With `link` (from crewLink) it opens on that crew's invite, or searches for
 *  the crew; when Crew is already open, the link goes to the open page. */
export function openCrew(options: Omit<ComponentProps<typeof V1Crew>, 'language' | 'close'>) {
  if (crew) { if (options.link) crew.app.follow(options.link); return; }
  if (nexus || shop || village || portfolio || collectables) return;
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host v1-crew-host';
  host.setAttribute('data-no-i18n', '');
  document.body.appendChild(host);
  const app = mount(V1Crew, { target: host, props: { ...options, language: language(), close: closeCrew } }) as NonNullable<typeof crew>['app'];
  crew = { host, app };
}

let pieceViewer: { host: HTMLElement; app: ReturnType<typeof mount> & { back(): void } } | undefined;
const pieceSlots = new Map<HTMLElement, ReturnType<typeof mount>>();
// This host survives closing the gallery. Discard its private covers on lock
// or sign-out, and never capture the lifetime of one mounted phone screen.
let bannerViewer: number | undefined;
export function prepareCollectables(viewer: number | undefined, invoke: Invoke, current: () => boolean) {
  if (viewer === bannerViewer) return;
  clearBanners();
  bannerViewer = viewer;
  if (viewer) warmBanners(collectablesClient({ invoke, viewer, current }), viewer);
}

let tube: { host: HTMLElement; app: ReturnType<typeof mount> & { inside(): boolean; back(): void; watch(id: string): void } } | undefined;
export function closeOrienTube() {
  if (!tube) return;
  const { app, host } = tube;
  tube = undefined;
  void unmount(app);
  host.remove();
}
/** Shows a video on the OrienTube page if that's open; says whether it is. */
export function watchVideo(id: string, at = 0) {
  Object.assign(resume, { id: at > 0 ? id : '', at });
  if (!tube) return false;
  tube.app.watch(id);
  return true;
}
export function openOrienTube(options: Omit<ComponentProps<typeof V1OrienTube>, 'language' | 'close'>) {
  if (tube || collectables || nexus || shop || village || portfolio || crew || !options.current()) return;
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host';
  host.setAttribute('data-no-i18n', '');
  document.body.appendChild(host);
  const app = mount(V1OrienTube, { target: host, props: { ...options, language: language(), close: closeOrienTube } }) as NonNullable<typeof tube>['app'];
  tube = { host, app };
}

let collectables: { host: HTMLElement; app: ReturnType<typeof mount> & { inside(): boolean; back(): void } } | undefined;
export function closeCollectables() {
  if (!collectables) return;
  const { host, app } = collectables;
  collectables = undefined;
  void unmount(app);
  host.remove();
}
/** The 2.0 Collectables page: OrienV1.openCollectables({ viewer, invoke, current, pay }).
 *  `pay` is how this phone sends ORN (features/collectables/pay.ts). */
export function openCollectables(options: Omit<ComponentProps<typeof V1Collectables>, 'language' | 'close'>) {
  if (collectables || nexus || shop || village || portfolio || crew) return;
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host v1-collectables-host';
  host.setAttribute('data-no-i18n', '');
  document.body.appendChild(host);
  const app = mount(V1Collectables, { target: host, props: { ...options, language: language(), close: closeCollectables } }) as NonNullable<typeof collectables>['app'];
  collectables = { host, app };
}

/** Collectables inside a 1.x screen: OrienV1.mountPieces(element, { show, viewer, owned,
 *  featured, invoke, current, pay }). `show` is 'featured', 'pieces' or 'pick'. Mounting
 *  again into the same element replaces what was there; an empty `show` just clears it. */
export function mountPieces(target: HTMLElement, options: (Omit<ComponentProps<typeof V1ProfilePieces>, 'language' | 'open'> & { pay?: Pay }) | null) {
  const before = pieceSlots.get(target);
  if (before) { void unmount(before); pieceSlots.delete(target); }
  target.replaceChildren();
  if (!options) return;
  const { pay, ...rest } = options;
  const open = (list: { collection: string; n: number }[], index: number) =>
    openPieceViewer({ list, index, viewer: rest.viewer, invoke: rest.invoke, current: rest.current, pay });
  pieceSlots.set(target, mount(V1ProfilePieces, { target, props: { ...rest, language: language(), open } }));
}
export function mountSharedPiece(target: HTMLElement, options: Omit<ComponentProps<typeof V1SharedPiece>, 'language' | 'open'> & { pay?: Pay }) {
  const { pay, ...rest } = options;
  const app = mount(V1SharedPiece, { target, props: { ...rest, language: language(),
    open: (piece, buy) => openPieceViewer({ list: [piece], index: 0, buy, viewer: rest.viewer, invoke: rest.invoke, current: rest.current, pay }),
  } });
  return () => { void unmount(app); };
}
export function closePieceViewer() {
  if (!pieceViewer) return;
  const { host, app } = pieceViewer;
  pieceViewer = undefined;
  void unmount(app);
  host.remove();
}
function openPieceViewer(options: Omit<ComponentProps<typeof V1PieceViewer>, 'language' | 'close'>) {
  closePieceViewer();
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host v1-piece-viewer-host';
  host.setAttribute('data-no-i18n', '');
  document.body.appendChild(host);
  const app = mount(V1PieceViewer, { target: host, props: { ...options, language: language(), close: () => queueMicrotask(closePieceViewer) } }) as NonNullable<typeof pieceViewer>['app'];
  pieceViewer = { host, app };
}

let sharePost: { host: HTMLElement; app: ReturnType<typeof mount> } | undefined;
export function closeSharePost() {
  if (!sharePost) return;
  const { host, app } = sharePost;
  sharePost = undefined;
  void unmount(app);
  host.remove();
}
/** The 2.0 share sheet for a Community post, to the group chat or in a direct message:
 *  OrienV1.openSharePost({ post, viewer, invoke, current, sent }). `sent` gets the
 *  Market's answer once it's in the group chat. */
export function openSharePost(options: Omit<ComponentProps<typeof V1SharePost>, 'language' | 'close'>) {
  closeSharePost();
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host v1-share-post-host';
  host.setAttribute('data-no-i18n', '');
  document.body.appendChild(host);
  const app = mount(V1SharePost, { target: host, props: { ...options, language: language(), close: () => queueMicrotask(closeSharePost) } });
  sharePost = { host, app };
}

export type CrewLink = { slug?: string; code?: string };
/** The first orien.network/c/<slug>[?i=<code>] link in a message, if any:
 *  its crew's slug and its 8-character invite code (upper case, as inviteCode gives). */
export function crewLink(text: string): CrewLink | undefined {
  const found = /\bhttps?:\/\/(?:www\.)?orien\.network\/c\/([a-z0-9-]*)\/?(?:\?([^\s#<>"']*))?/i.exec(text ?? '');
  if (!found) return undefined;
  const slug = found[1]?.toLowerCase() || undefined;
  const query = /(?:^|&)i=([0-9a-f]{8})(?![0-9a-f])/i.exec(found[2] ?? '');
  const code = query ? inviteCode('i=' + query[1]) : undefined;
  if (!slug && !code) return undefined;
  return { ...(slug ? { slug } : {}), ...(code ? { code } : {}) };
}

/** Desktop's crew invite card (Accept), for an invite link in a 1.x chat.
 *  Returns the function that takes it away again. */
export function mountCrewInvite(host: HTMLElement, opts: Omit<ComponentProps<typeof V1CrewInvite>, 'language'>): () => void {
  host.classList.add('orien', 'v1-crew-invite-host');
  host.setAttribute('data-no-i18n', '');
  let app: ReturnType<typeof mount> | undefined;
  try { app = mount(V1CrewInvite, { target: host, props: { ...opts, language: language() } }); }
  catch (e) { console.warn('crew invite', e); }
  return () => {
    if (!app) return;
    void unmount(app);
    app = undefined;
  };
}

/** Desktop's 3:2 red envelope on top of a 1.x send or open sheet: `set`
 *  repaints it (amount, sender, skin; `fresh` plays the opening), `destroy`
 *  takes it away. */
export function mountEnvelope(host: HTMLElement, view: V1EnvelopeView, picture?: Messenger['picture']) {
  host.classList.add('orien', 'v1-envelope-host');
  host.setAttribute('data-no-i18n', '');
  const app = mount(V1Envelope, { target: host, props: { view, picture, language: language() } }) as ReturnType<typeof mount> & { set(view: V1EnvelopeView): void };
  return {
    language: language(),
    set: (next: V1EnvelopeView) => app.set(next),
    destroy: () => { void unmount(app); host.replaceChildren(); },
  };
}

/** Whether this app can draw a post's meme. Its captions show as words otherwise. */
export const drawableMeme = (meme?: Meme | null) => drawable(meme);
/** A meme of ready captions only: this app has those in every language, so the
 *  Market has nothing to translate. */
export const memeSpoken = (meme: Meme | null | undefined, lang: string) => drawable(meme) && !typed(meme, lang);
/** A meme on a 1.x post: OrienV1.mountMeme(element, { meme, translation, translating,
 *  plain, remix, profile, by }). Returns the function that takes it away; its `set`
 *  tells the same picture what changed (a translation that arrived), so it isn't
 *  drawn again. */
export function mountMeme(target: HTMLElement, options: Omit<V1MemeView, 'language'> & Omit<ComponentProps<typeof V1Meme>, 'view'>) {
  const { plain, remix, profile, by, ...view } = options;
  const app = mount(V1Meme, { target, props: { view: { ...view, language: language() }, plain, remix, profile, by } }) as ReturnType<typeof mount> & { set(view: V1MemeView): void };
  return Object.assign(() => { void unmount(app); }, {
    set: (next: Omit<V1MemeView, 'language'>) => app.set({ ...next, language: language() }),
  });
}

let maker: { host: HTMLElement; app: ReturnType<typeof mount> & { back(): void } } | undefined;
export function closeMemeMaker() {
  if (!maker) return;
  const { host, app } = maker;
  maker = undefined;
  void unmount(app);
  host.remove();
}
/** The 2.0 meme maker: OrienV1.openMemeMaker({ from, troupe, post, problem, current }).
 *  `from` ({ id, name, meme }) starts a remix. `post` sends the meme, then the
 *  page closes the maker; what it throws is shown in it, in `problem`'s words. */
export function openMemeMaker(options: Omit<ComponentProps<typeof V1MemeMaker>, 'language' | 'close'>) {
  if (maker || shop || nexus || village || crew || portfolio || tube || collectables) return;
  closeStickers();
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host v1-meme-host';
  host.setAttribute('data-no-i18n', '');
  document.body.appendChild(host);
  const app = mount(V1MemeMaker, { target: host, props: { ...options, language: language(), close: closeMemeMaker } }) as NonNullable<typeof maker>['app'];
  maker = { host, app };
}

let village: { host: HTMLElement; app: ReturnType<typeof mount> & { inside(): boolean; back(): void } } | undefined;
export function closeWorld() {
  if (!village) return;
  const { app, host } = village;
  village = undefined;
  void unmount(app);
  host.remove();
}
export function crewSystemText(body: string) {
  return crewNotice(body, key => packs[language()]?.labels[key] ?? key);
}
export function crewWinText(goal: string | null, rays: number | null) {
  return crewWin(goal, rays, key => packs[language()]?.labels[key] ?? key);
}
/** A Rays activity line for the crew kinds the 1.x sheet has no words of its
 * own for, in the app's language: "Crew goal met: Pool your hours", "mira
 * qualified through your invite". "" for any other kind. */
export function raysCrewText(kind: string, target: number, name: string) {
  const t = (key: Label) => packs[language()]?.labels[key] ?? key;
  if (kind === 'crew_goal') return t('Crew goal met: {0}').replace('{0}', t(grantNames[(Number(target) % 10) - 1] ?? 'Crew'));
  if (kind === 'crew_invite') return t('{0} qualified through your invite').replace('{0}', name);
  return '';
}
export function chatSearchLabel(key: 'Search messages' | 'Search older messages' | 'No results' | 'Messages' | 'Clear' | 'Cancel' | 'Loading…') {
  return packs[language()]?.labels[key] || key;
}
export function worldLabel() {
  const labels = packs[language()]?.labels;
  return [labels?.Gazette || 'Gazette', labels?.['Village projects'] || 'Village projects'].join(' · ');
}
export function openWorld(options: Omit<ComponentProps<typeof V1World>, 'language' | 'close'>) {
  if (village || shop || portfolio || crew) return;
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host';
  host.setAttribute('data-no-i18n','');
  document.body.appendChild(host);
  const app = mount(V1World, { target: host, props: { ...options, language: language(), close: closeWorld } });
  village = { host, app };
}
/** Whether Back would stay on the open page (a video to its list) rather than
 *  close it. The iPhone swipe asks, so Home never shows behind a step inside a page. */
export function backInside() {
  if (sharePost || pieceViewer || stickers || portfolio || maker) return false;
  const page = village ?? crew ?? tube ?? collectables;
  if (page) return page.app.inside();
  return !nexus && !!shop?.host.querySelector('.pshop .sheet .done, .pet > .heading [aria-pressed=true]');
}
export function back() {
  if (passportHost?.active()) {
    document.querySelector<HTMLButtonElement>('#passport-host .layer .veil')?.click();
    return true;
  }
  if (wc?.back()) return true;
  if (sharePost) {
    // From picking a person to the sheet, then out of it. Not while something is being sent.
    const veil = sharePost.host.querySelector<HTMLButtonElement>('.layer .veil');
    if (veil) veil.click(); else closeSharePost();
    return true;
  }
  if (pieceViewer) {
    const veils = pieceViewer.host.querySelectorAll<HTMLButtonElement>('.layer .veil');
    if (veils.length) veils[veils.length - 1]?.click(); else pieceViewer.app.back();
    return true;
  }
  if (stickers) { closeStickers(); return true; }
  if (maker) { maker.app.back(); return true; }
  if (village) {
    const veil = village.host.querySelector<HTMLButtonElement>('.layer .veil');
    if (veil) veil.click(); else village.app.back();
    return true;
  }
  if (portfolio) {
    const buttons = portfolio.host.querySelectorAll<HTMLButtonElement>('.layer .veil');
    if (buttons.length) buttons[buttons.length - 1]?.click(); else closePortfolio();
    return true;
  }
  if (crew) {
    const veils = crew.host.querySelectorAll<HTMLButtonElement>('.layer .veil');
    if (veils.length) veils[veils.length - 1]?.click(); else crew.app.back();
    return true;
  }
  if (tube) { tube.app.back(); return true; }
  if (collectables) {
    const veils = collectables.host.querySelectorAll<HTMLButtonElement>('.layer .veil');
    if (veils.length) veils[veils.length - 1]?.click(); else collectables.app.back();
    return true;
  }
  if (nexus) {
    const veils = nexus.host.querySelectorAll<HTMLButtonElement>('.layer .veil');
    if (veils.length) veils[veils.length - 1]?.click(); else closeNexus();
    return true;
  }
  const portrait = document.querySelector<HTMLDialogElement>('dialog[data-pet-portrait][open]');
  if (portrait) { portrait.close(); return true; }
  if (!shop) return false;
  const find = (selector: string) => shop?.host.querySelector<HTMLButtonElement>(selector);
  const button = find('.ask-card button[type=button]') ?? find('.layer .veil') ??
    find('.pshop .sheet .done') ?? find('.pet > .heading [aria-pressed=true]') ??
    find('.pet > .heading button') ?? find('.v1-shop > header .v1-back');
  button?.click();
  return true;
}

export function closeShop() {
  if (!shop) return;
  unmount(shop.app);
  shop.host.remove();
  shop = undefined;
  forgetStickerShop();
}

let stickers: { host: HTMLElement; app: ReturnType<typeof mount> } | undefined;
export function closeStickers() {
  if (!stickers) return;
  const { host, app } = stickers;
  stickers = undefined;
  void unmount(app);
  host.remove();
}
/** The sticker picker over a 1.x chat (V1Stickers): OrienV1.openStickers({
 *  viewer, invoke, pet, reply, pick, shop, adopt }). `pick` sends the mood;
 *  the sheet closes itself after a pick, a tap beside it, ✕ or Escape. */
export function openStickers(options: Omit<ComponentProps<typeof V1Stickers>, 'language' | 'close'>) {
  if (stickers || shop || nexus || village || crew || portfolio) return;
  const host = document.createElement('div');
  host.className = 'orien v1-addon-host';
  host.setAttribute('data-no-i18n', '');
  document.body.appendChild(host);
  const self = { host, app: undefined as unknown as ReturnType<typeof mount> };
  const close = () => { if (stickers === self) closeStickers(); };
  self.app = mount(V1Stickers, { target: host, props: { ...options, language: language(), close } });
  stickers = self;
}
export { forgetStickerShop };

/** An Orien sticker on a 1.x chat message, `size` pixels square: a
 *  placeholder that hydrate() draws it into (Sticker.svelte, which moves it).
 *  The same sticker always gives the same HTML, so a repaint of the chat
 *  keeps the one showing. Empty for a sticker this app can't draw: the
 *  message's words show then. */
export function stickerHtml(value: unknown, size = 120) {
  const sticker = knownSticker(value);
  if (!sticker) return '';
  const data = JSON.stringify({ mood: sticker.mood, seed: Number(sticker.seed), stage: sticker.stage ?? null, evo: sticker.evo ?? 0, outfit: sticker.outfit ?? null });
  const attr = (text: string) => text.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  return `<span class="v1-sticker" data-v1-sticker="${attr(data)}" data-size="${size}" style="width:${size}px;height:${size}px"></span>`;
}
/** Whether a message's sticker is one this app draws. */
export const isSticker = (value: unknown) => !!knownSticker(value);

/** A name painted with its shop colour/font/size, as an HTML string. Once
 *  on the page, hydrate() makes it shrink to fit rather than be cut off. */
export function nameHtml(name: string, look?: Look | null) {
  const el = document.createElement('span');
  el.textContent = name;
  paintName(el, look);
  return el.outerHTML;
}

/** An avatar's contents inside its shop frame, if it wears one. */
export function frameHtml(inner: string, look: Look | null | undefined, size: number) {
  const frame = frameOf(look);
  if (!frame) return inner;
  return `<span class="look-frame look-${frame.art}${frame.shaped ? ' look-shaped' : ''}" style="--s:${size}px;--look-tone:${frame.tone};width:${size}px;height:${size}px">${inner}</span>`;
}

/** Classes and inline custom properties for a chat bubble's shop skin. */
export function bubbleInfo(look?: Look | null) {
  const bubble = bubbleOf(look);
  return bubble ? { class: bubble.class, style: bubble.style, rain: bubble.rain } : { class: '', style: '', rain: false };
}

/** Where a message's looks start in their loops (--look-beat), so a chat never blinks all at once. */
export const beatOf = (id: number | string) => looksBeat(id);

/** Placeholders are mounted by hydrate(), after the old UI sets innerHTML. */
export function emblemHtml(look: Look | null | undefined, size = 15) {
  const item = emblemOf(look);
  // A collector's gem comes first, as on desktop (features/looks/Sign.svelte).
  const gem = look?.gem
    ? `<span class="v1-gem" role="img" aria-label="Collector" title="Collector" style="--s:${Math.round(size * .9)}px"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10.5 3 8 9l4 13 4-13-2.5-6"/><path d="M17 3a2 2 0 0 1 1.6.8l3 4a2 2 0 0 1 .013 2.382l-7.99 10.986a2 2 0 0 1-3.247 0l-7.99-10.986A2 2 0 0 1 2.4 7.8l2.998-3.997A2 2 0 0 1 7 3z"/><path d="M2 9h20"/></svg></span>`
    : '';
  return gem + (item ? `<span class="v1-emblem" data-v1-emblem="${item.id}" data-size="${size}"></span>` : '');
}
/** A crew's chat icon: the crew's hexagon emblem, as desktop draws it, in
 *  place of the plain group icon. `cls` are the avatar's classes; the emblem
 *  fills the avatar box. Empty when the group isn't a crew's. */
export function crewIconHtml(crew: { emblem?: unknown; colour?: unknown; animated?: unknown } | null | undefined, cls = 'avatar') {
  if (!crew || typeof crew.emblem !== 'string' || !crew.emblem) return '';
  const data = JSON.stringify({ emblem: crew.emblem, colour: typeof crew.colour === 'string' ? crew.colour : null, animated: crew.animated === true });
  const attr = (v: string) => v.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  return `<span class="${attr(cls)} v1-crew-icon" data-v1-crew="${attr(data)}" aria-hidden="true"></span>`;
}
export function effectHtml(look: Look | null | undefined) {
  const item = effectOf(look);
  return item ? `<span class="v1-effect" data-v1-effect="${item.id}"></span>` : '';
}
export function rainHtml() {
  return '<span class="v1-rain" data-v1-rain></span>';
}

/** The lucky wheel skin someone wears (the classic wheel when none), for
 *  the old app's spin sheet and wins card to paint with slice() and SPECKS. */
export function wheelSkinOf(look?: Look | null): WheelSkin {
  return wheelSkin(wheelOf(look)?.id);
}
/** How a red envelope sent in `skin` (an envelope item id, or null) is
 *  painted: { key, class, style }, nothing for the plain red one. */
export function envelopeInfo(skin?: string | null) {
  return envelopeLook(skin);
}
/** The same for the envelope skin someone wears now (the send sheet's preview). */
export function envelopeInfoOf(look?: Look | null) {
  return envelopeLook(envelopeOf(look)?.id);
}

const language = () => document.documentElement.lang || 'en';
/** The pieces on the page. The old UI repaints by innerHTML and never says
 *  when one goes, and Svelte keeps a mounted piece, with all it drew, until
 *  it is unmounted: Messages alone redraws one every ten seconds. */
const placed = new Map<HTMLElement, ReturnType<typeof mount>>();
const gone = new WeakSet<HTMLElement>();
let sweeping = 0;
const place = (target: HTMLElement, piece: any, props: Record<string, unknown>) => {
  try { placed.set(target, mount(Hosted, { target, props: { piece, props, language: language() } })); } catch (e) { console.warn('look piece', e); }
  sweeping ||= window.setTimeout(sweep, 5000);
};
/** Lets go of pieces off the page for two looks in a row: a repaint can take
 *  one off for a moment and put it back. One put back later is drawn again. */
function sweep() {
  sweeping = 0;
  let waiting = false;
  for (const [target, app] of placed) {
    if (target.isConnected) { gone.delete(target); continue; }
    if (!gone.has(target)) { gone.add(target); waiting = true; continue; }
    placed.delete(target);
    void unmount(app);
    delete target.dataset.v1Mounted;
  }
  if (waiting) sweeping = window.setTimeout(sweep, 5000);
}

/** Mount the animated pieces in a freshly rendered piece of the 1.x UI,
 *  and fit its names (looks/fit.ts). */
export function hydrate(root: ParentNode = document) {
  for (const el of root.querySelectorAll<HTMLElement>('[data-v1-pet]:not([data-v1-mounted])')) {
    el.dataset.v1Mounted = '1';
    const pet = JSON.parse(el.dataset.v1Pet!);
    const size = Number(el.dataset.size);
    if (pet) place(el, PetAvatar, { pet, size, name: pet.name, standalone: !el.closest('button') });
    else place(el, Orien, { size: size * .8, egg: 'still', close: true });
  }
  if (root instanceof HTMLElement && root.dataset.fit) track(root);
  for (const el of root.querySelectorAll<HTMLElement>('[data-fit]')) track(el);
  for (const el of root.querySelectorAll<HTMLElement>('[data-v1-emblem]:not([data-v1-mounted])')) {
    const item = byId.get(el.dataset.v1Emblem || '');
    if (!item) continue;
    el.dataset.v1Mounted = '1';
    place(el, Emblem, { item, size: Number(el.dataset.size) || 15 });
  }
  // A crew icon can be the added node itself (a chat's header sets it first in its row).
  const crews = [...root.querySelectorAll<HTMLElement>('[data-v1-crew]:not([data-v1-mounted])')];
  if (root instanceof HTMLElement && root.matches('[data-v1-crew]:not([data-v1-mounted])')) crews.unshift(root);
  for (const el of crews) {
    el.dataset.v1Mounted = '1';
    let crew;
    try { crew = JSON.parse(el.dataset.v1Crew || ''); } catch { /* Not one to draw. */ }
    if (crew?.emblem) place(el, CrewEmblem, { emblem: crew.emblem, colour: crew.colour, animated: !!crew.animated, size: 40 });
  }
  for (const el of root.querySelectorAll<HTMLElement>('[data-v1-effect]:not([data-v1-mounted])')) {
    const item = byId.get(el.dataset.v1Effect || '');
    if (!item) continue;
    el.dataset.v1Mounted = '1';
    place(el, Effect, { item });
  }
  for (const el of root.querySelectorAll<HTMLElement>('[data-v1-rain]:not([data-v1-mounted])')) {
    el.dataset.v1Mounted = '1';
    place(el, Rain, { cell: 11, under: true });
  }
  for (const el of root.querySelectorAll<HTMLElement>('[data-v1-sticker]:not([data-v1-mounted])')) {
    el.dataset.v1Mounted = '1';
    let sticker;
    try { sticker = knownSticker(JSON.parse(el.dataset.v1Sticker || '')); } catch { /* Not one to draw. */ }
    if (!sticker) continue;
    const mood: StickerMood = sticker.mood;
    place(el, Sticker, {
      seed: Number(sticker.seed), mood, stage: sticker.stage, evo: sticker.evo, outfit: outfitOf(sticker.outfit as Record<string, string | null> | null),
      size: Number(el.dataset.size) || 120, label: packs[language()]?.labels[MOOD_NAME[mood] as Label] ?? MOOD_NAME[mood],
    });
  }
}

export { byId, items, slots, tabs, wear, type Item, type Look, type Slot };
export { envelopeLook, envelopeOf, miniWheel, slice, SPECKS, wheelOf, wheelSkin };

if (typeof window !== 'undefined') {
  (window as any).OrienV1 = { preparePassport, passportProfile, passportMini, worldLabel, openWorld, closeWorld, openShop, closeShop, openOrienTube, closeOrienTube, watchVideo, openCollectables, closeCollectables, mountPieces, closePieceViewer, openSharePost, closeSharePost, back, nameHtml, frameHtml, bubbleInfo, emblemHtml, effectHtml, rainHtml, hydrate, items, byId, slots, tabs, wear,
    playSendEffect, sendEffectOf, firstPlay, sendEffects, SendWatch };
}

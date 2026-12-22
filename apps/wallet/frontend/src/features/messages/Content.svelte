<script lang="ts">
  import type { Snippet } from 'svelte';
  import UserLabel from './UserLabel.svelte';
  import Ray from '../../components/Ray.svelte';
  import Envelope from './Envelope.svelte';
  import Globe from '@lucide/svelte/icons/globe';
  import { display } from '../../preferences.svelte.ts';
  import { orn } from '../../services/explorer.ts';
  import { banner, video } from '../../services/community.ts';
  import { messageText, wheelWin, type Message, type Messenger, type Person } from '../../services/messages.ts';
  import { emojiCount, mentionsOf, type Panel } from './model.ts';
  import Picture from './Picture.svelte';
  import Rain from '../looks/Rain.svelte';
  import SharedCard from '../collectables/SharedCard.svelte';
  import { captionOf, type SharedPiece } from '../collectables/share.ts';
  import VideoCard from '../orientube/VideoCard.svelte';
  import type { SharedVideo } from '../orientube/share.ts';
  import OfferCard from '../exchange/OfferCard.svelte';
  import PostMeme from '../memes/PostMeme.svelte';
  import { drawable } from '../memes/templates.ts';
  import type { SharedOffer } from '../exchange/share.ts';
  import type { MessageTarget } from './mailbox.svelte.ts';
  import Media from './Media.svelte';
  import Emblem from '../crew/Emblem.svelte';
  import InviteCard from '../crew/InviteCard.svelte';
  import { feed as feedContext, type FeedState } from '../community/feed.svelte.ts';
  import Story from '../community/Story.svelte';
  import { headlines, type Post } from '../../services/community.ts';
  import { crewWin } from '../crew/notices.ts';
  import { crewInviteIn } from '../crew/crew.ts';
  import { MediaQuery } from 'svelte/reactivity';
  import Sticker from '../pets/Sticker.svelte';
  import { isMood, MOOD_NAME } from '../pets/stickers.ts';
  import type { Label } from '../../labels.ts';

  let { skin, piece, tube, offer, chat, message, translation, original = $bindable(), picture, open, youtube, quote, members, spoken, translating }: {
    piece?: SharedPiece; tube?: SharedVideo; offer?: SharedOffer;
    /** Where a shared video's Back returns to. */
    chat?: MessageTarget; original?: boolean; quote?: Snippet;
    /** The sender's bubble skin, worn by a caption under a photo, GIF or card. */
    skin?: { class?: string; style?: string; rain?: boolean };
    /** A group's members, for its messages that don't say whom they name. */
    members?: Person[];
    /** The Market's translation of a shared meme's captions, and whether chats are translated at all. */
    spoken?: string | null; translating?: boolean;
    youtube: Messenger['youtube'];
    message: Message; translation?: string | null; picture: Messenger['picture']; open: (panel: Panel) => void;
  } = $props();
  const { t, format } = display();
  // Crew invite links get a card with Accept, where Orien Network is signed in.
  const crewFeed: FeedState | undefined = (() => { try { return feedContext(); } catch { return undefined; } })();
  const crewCode = $derived(crewFeed ? crewInviteIn(message.body) : undefined);
  const photos = $derived(message.pictures?.length);
  const envelope = $derived(message.envelope);
  const gif = $derived(message.gif);
  // An Orien sticker is drawn in place of its words, which are for apps that can't draw it.
  // A mood this app doesn't know shows those words instead.
  const sticker = $derived(message.kind !== 'deleted' && message.sticker && isMood(message.sticker.mood) ? message.sticker : undefined);
  const small = new MediaQuery('max-width: 700px');
  const text = $derived(captionOf(piece ?? tube ?? offer, translation && !original ? translation : message.body));
  // Always parse the original. Translation and chat updates must not restart a player.
  const videoId = $derived(youtube && !message.post_only ? video(message.body ?? '') : undefined);
  const mentions = $derived(mentionsOf(message, members));
  const words = $derived(text?.split(/(https?:\/\/[^\s<>"']+|@[A-Za-z0-9_]{1,20})/gi) ?? []);
  const showText = $derived(!!text && !message.post_only && !sticker && !(message.kind === 'gif' && gif) && !(message.kind === 'photo' && photos));
  // A photo or GIF stays outside the bubble; its caption and any reply quote get a bubble of their own.
  // A crew invite card and a sticker also sit outside the bubble, like a photo.
  const caption = $derived(message.kind !== 'deleted' && !!(piece || tube || offer || photos || gif || crewCode || sticker || (message.post && !message.post.gone)) && (showText || !!quote));
  const big = $derived(!message.reply_to && (!message.kind || message.kind === 'text') ? emojiCount(message.body) : 0);
  // A shared meme is a picture like any other: outside the bubble, with no card
  // around it. If this app doesn't know its scene, its words show on the post's card.
  const meme = $derived(message.post && !message.post.gone && drawable(message.post.meme) ? message.post.meme : undefined);
  // A lucky wheel win: Rays, or ORN on the old wheel in chat history.
  const win = $derived(wheelWin(message));
  const prize = $derived(win && format(win.unit === 'rays' ? '{0} Rays' : '{0} ORN', win.amount));
</script>

{#snippet player(id: string)}
  <div class="video">
    <iframe title="YouTube video" loading="lazy"
      src={youtube === 'direct' ? 'https://www.youtube-nocookie.com/embed/' + id + '?rel=0' : 'https://orien.network/embed/youtube/?v=' + id}
      sandbox="allow-scripts allow-same-origin" allow="encrypted-media; picture-in-picture; fullscreen"
      allowfullscreen referrerpolicy="strict-origin-when-cross-origin"></iframe>
  </div>
{/snippet}

{#snippet body()}
  <span class="body" class:e1={big === 1} class:e2={big === 2} class:e3={big === 3} dir="auto">{#each words as word}
    {@const person = word.startsWith('@') && mentions?.find(p => p.name.toLowerCase() === word.slice(1).toLowerCase())}
    {#if person}<button class="link" onclick={() => open({ kind: 'profile', person })}>{word}</button>{:else if /^https?:\/\//i.test(word)}<button class="link" onclick={() => open({ kind: 'link', url: word })}>{word}</button>{:else}{word}{/if}
  {/each}</span>
  {#if translation}
    <button class="translate" onclick={() => original = !original}><Globe size={11}/>{#if original}<span>{t('Show translation')}</span>{:else}<span>{t('Translated')}</span><span class="dot">·</span><span>{t('Show original')}</span>{/if}</button>
  {/if}
{/snippet}

{#if caption}
  <div class="caption {skin?.class ?? ''}" class:skin={!!skin} style={skin?.style}>{#if skin?.rain}<Rain cell={10} under/>{/if}{@render quote?.()}{#if showText}{@render body()}{/if}</div>
{:else}
  {@render quote?.()}
{/if}
{#if message.kind === 'deleted'}
  {t('message removed')}
{:else if sticker}
  <Sticker seed={Number(sticker.seed)} mood={sticker.mood} stage={sticker.stage} evo={sticker.evo} outfit={sticker.outfit} size={small.current ? 104 : 132}
    label={t(MOOD_NAME[sticker.mood] as Label)}/>
{:else if envelope}
  <button class="gift" onclick={() => open({ kind: 'envelope', id: envelope.id })}>
    <Envelope gift={envelope}/>
  </button>
{:else if win}
  {@const jackpot = win.jackpot}
  <button class="wheel-card" class:jackpot onclick={() => open({ kind: 'wheel' })}>
    <span class="mini" aria-hidden="true">{#if jackpot}🏆{:else}<svg viewBox="-52 -52 104 104"><circle r="49" fill="#2a1d06"/><circle r="45.5" fill="none" stroke="#f2c94c" stroke-width="7"/><path d="M0 0L0 -40A40 40 0 0 1 34.64 -20Z" fill="#f2c94c"/><path d="M0 0L34.64 -20A40 40 0 0 1 34.64 20Z" fill="#e8404a"/><path d="M0 0L34.64 20A40 40 0 0 1 0 40Z" fill="#4f8cff"/><path d="M0 0L0 40A40 40 0 0 1 -34.64 20Z" fill="#3fbf7f"/><path d="M0 0L-34.64 20A40 40 0 0 1 -34.64 -20Z" fill="#a66bff"/><path d="M0 0L-34.64 -20A40 40 0 0 1 0 -40Z" fill="#0d0904"/><circle r="40" fill="none" stroke="#f7d774" stroke-width="1.5"/><circle r="9" fill="#f2c94c" stroke="#7a4f0e" stroke-width="1.5"/></svg>{/if}</span>
    <span><b>{format(jackpot ? 'JACKPOT! Won {0}' : 'Won {0}', prize)}</b><small>{t('on the lucky wheel. Spin yours')}</small></span>
  </button>
{:else if message.crew}
  {@const crew = message.crew}
  {@const slug = crew.slug}
  <svelte:element this={slug ? 'button' : 'div'} class="crew-card" role={slug ? 'button' : undefined} onclick={slug ? () => open({ kind: 'link', url: 'https://orien.network/c/' + slug }) : undefined}>
    <Emblem emblem={crew.emblem} colour={crew.colour} size={34}/>
    <span><b>{crew.name}</b><small>{crewWin(crew.goal, crew.rays, t)}</small>
      {#if crew.miners.length}<small class="miners">{crew.miners.map(name => '@' + name).join(' ')}</small>{/if}</span>
  </svelte:element>
{:else if message.rays}
  <strong><Ray size={17}/> {message.rays.people} people earned {message.rays.rays != null ? message.rays.rays + ' Rays' : message.rays.orn + ' ORN in Rays'} this week.</strong>
  <small class="winners">
    {#each message.rays.top ?? [] as person}<UserLabel {person} load={picture}/>{/each}
  </small>
{:else if message.kind === 'request' || message.kind === 'paid'}
  <span>{messageText(message, t)}{message.amount != null ? ' · ' + orn(message.amount) + ' ORN' : ''}</span>
{:else}
  {#if showText}
    {#if !caption}{@render body()}{/if}
    {#if videoId}{@render player(videoId)}{/if}
  {:else if !piece && !tube && !offer && !gif && !photos && !message.post}{messageText(message, t)}{/if}
  {#if message.post && meme}
    {@const post = message.post}
    {@const by = post.author?.name}
    <!-- Its own buttons work; anywhere else on it opens the post. -->
    <div class="drawn">
      <button class="open" aria-label={post.body} onclick={() => open({ kind: 'post', id: post.id })}></button>
      <PostMeme {meme} translation={spoken} {translating} by={by === message.author?.name ? undefined : by}
        profile={name => open({ kind: 'profile', person: { id: name === by ? post.author!.id : meme.from!.id, name } })}/>
    </div>
  {:else if message.post}
    {@const post = message.post}
    {@const news = !post.gone && post.kind && post.kind !== 'post' ? headlines[post.kind] : undefined}
    {@const sharedVideo = youtube && !post.gone && post.body && video(post.body)}
    <div class="card post">
      {#if !post.gone && post.author?.banner}<span class="art" aria-hidden="true"><Picture file={post.author.banner} load={picture} label=""/></span>{/if}
      <button class="open" disabled={post.gone} onclick={() => open({ kind: 'post', id: post.id })}>
        <small class="eyebrow">{news ?? t('Community')}</small>
        <span class="who">{#if post.author}<UserLabel person={post.author} load={picture}/>{:else}Orien Network{/if}</span>
        {#if !news}<span class="said" dir="auto">{post.gone ? t('Not available') : post.body || message.body}</span>{/if}
      </button>
      <!-- One of the network's own posts, whole. The card opens it, so nothing inside takes a click. -->
      {#if news && crewFeed}<div inert><Story post={post as Post}/></div>{/if}
      {#if sharedVideo && sharedVideo !== videoId}{@render player(sharedVideo)}{/if}
      {#if !post.gone && (post.pictures?.length || post.gif)}
        <Media pictures={post.pictures} gif={post.gif} {picture} {open}/>
      {/if}
      <small class="foot">{post.replies ?? 0} replies · {post.reposts ?? 0} reposts</small>
    </div>
  {/if}
  {#if piece}
    <SharedCard {piece}/>
  {:else if tube}
    <VideoCard id={tube.video} {chat}/>
  {:else if offer}
    <OfferCard shared={offer}/>
  {:else if crewCode && crewFeed}
    <InviteCard code={crewCode} f={crewFeed}/>
  {:else if photos || gif}
    <Media pictures={message.pictures} {gif} {picture} {open}/>
  {:else if !videoId && message.link?.url && /^https?:\/\//i.test(message.link.url)}
    {@const link = message.link}
    {@const ratio = link.image?.name ? banner(link.image) : undefined}
    <button class="card site" class:wide={!!ratio} class:thumb={!!link.image?.name && !ratio} onclick={() => open({ kind: 'link', url: link.url })}>
      {#if link.image?.name}
        <span class="photo" style:aspect-ratio={ratio}>
          <Picture file={link.image.name} load={picture} label={t('Photos')}/>
        </span>
      {/if}
      <span class="words">
        {#if link.site}<small>{link.site}</small>{/if}
        <strong>{link.title || link.url}</strong><small>{link.description || link.url}</small>
      </span>
    </button>
  {/if}
{/if}

<style>
  .body { white-space: pre-wrap; user-select: text; -webkit-user-select: text; }
  .e1 { font-size: 52px; line-height: 1.15; letter-spacing: .04em; }
  .e2 { font-size: 42px; line-height: 1.15; letter-spacing: .04em; }
  .e3 { font-size: 34px; line-height: 1.15; letter-spacing: .04em; }
  .link { color: var(--accent); text-align: left; }
  .link:hover { opacity: .75; }
  .link:focus-visible { background: var(--selected); border-radius: 4px; }
  .translate { display: flex; align-items: center; gap: 5px; width: fit-content; height: 22px; margin-top: 6px; padding: 0 9px; white-space: nowrap;
    border: 1px solid color-mix(in srgb, currentColor 30%, transparent); border-radius: 999px; background: none; color: inherit; opacity: .75; font: inherit; font-size: 11.5px; cursor: pointer; }
  .translate :global(svg) { flex: none; }
  .translate .dot { opacity: .6; }
  .translate:hover { opacity: 1; background: color-mix(in srgb, currentColor 8%, transparent); }
  .winners { display: flex; flex-wrap: wrap; gap: 5px 10px; margin-top: 4px; }
  strong, small { display: block; }
  strong { font-weight: 560; }
  small { color: var(--quiet); font-size: 11px; }
  .card { display: grid; gap: 5px; text-align: left; padding: 11px; margin: 5px 0; background: var(--panel); border-radius: 8px; }
  /* A link card: one width, like a shared post, however long its words. */
  .site { width: 420px; max-width: 100%; grid-template-columns: minmax(0, 1fr); gap: 10px; }
  .words { display: grid; gap: 5px; min-width: 0; }
  .photo { display: block; overflow: hidden; border-radius: 6px; }
  /* A banner (1.91:1 for OpenGraph) spans the card in its own shape, never cropped. */
  .wide .photo { width: 100%; }
  /* A squarer picture is a thumbnail beside the words. */
  .thumb { grid-template-columns: 64px minmax(0, 1fr); align-items: center; gap: 11px; }
  .thumb .photo { width: 64px; height: 64px; }
  .card:hover { outline: 1px solid var(--accent); }
  .video { position: relative; width: 460px; max-width: 100%; aspect-ratio: 16 / 9; margin-top: 8px;
    overflow: hidden; border-radius: 12px; background: #000; }
  .video iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; }
  .drawn { position: relative; }
  .drawn :global(.made) { margin-top: 4px; }
  .drawn .open { position: absolute; inset: 0; z-index: 1; border-radius: 12px; }
  .drawn :global(.under button) { position: relative; z-index: 2; }
  .post { position: relative; overflow: hidden; isolation: isolate; width: min(420px, 100%); grid-template-columns: minmax(0, 1fr); gap: 9px; padding: 13px 15px;
    margin: 4px 0 2px; border: 1px solid var(--stroke); border-radius: 16px; background: var(--surface, var(--panel)); }
  .post .art { position: absolute; top: 0; left: 0; width: 75%; max-height: 150px; overflow: hidden; opacity: .5; z-index: -1; pointer-events: none;
    mask-image: linear-gradient(to bottom, #000, transparent), linear-gradient(to right, #000 40%, transparent); mask-composite: intersect; }
  .post .art :global(img) { display: block; width: 100%; height: 150px; object-fit: cover; }
  .post .eyebrow { font-size: 11px; font-weight: 700; letter-spacing: .05em; text-transform: uppercase; color: var(--quiet); }
  .post .who { display: block; margin: 5px 0 4px; font-weight: 600; }
  .post .said { display: block; white-space: pre-wrap; overflow-wrap: anywhere; }
  .post .foot { padding-top: 2px; }
  .post .video { margin-top: 0; }
  .post button { text-align: left; }
  .post button::after { content: ''; position: absolute; inset: 0; }
  .body ~ :global(.media), .translate + :global(.media) { margin-top: 6px; }
  .caption + :global(.media) { margin-top: 4px; }
  .wheel-card { display: flex; align-items: center; gap: 12px; width: min(260px, 100%); margin: 6px 0 2px; padding: 12px 16px 12px 12px; border: 0; border-radius: 16px;
    background: linear-gradient(135deg, #f2c94c, #d4932a); color: #3a2604; font: inherit; text-align: left; cursor: pointer; }
  .wheel-card.jackpot { background: linear-gradient(135deg, #2a1d06, #0d0904); color: #ffd75e; box-shadow: inset 0 0 0 1.5px #f2c94c, 0 0 18px rgba(242,201,76,.3); }
  .crew-card { display: flex; align-items: center; gap: 12px; width: min(320px, 100%); margin: 6px 0 2px; padding: 12px 16px 12px 12px; border: 1px solid var(--stroke); border-radius: 14px;
    background: linear-gradient(135deg, #1a1530, #0e0d14); color: var(--ink); font: inherit; text-align: left; }
  button.crew-card { cursor: pointer; }
  button.crew-card:hover { border-color: #8f7ad6; }
  .crew-card b { display: block; font-size: 14px; font-weight: 650; }
  .crew-card small { display: block; margin-top: 2px; font-size: 12px; color: var(--dim); }
  .crew-card .miners { color: #c9b8ff; }
  .wheel-card .mini { display: grid; place-items: center; width: 30px; height: 30px; font-size: 26px; line-height: 1; flex: none; }
  .wheel-card .mini svg { width: 30px; height: 30px; display: block; }
  .wheel-card b { display: block; font-size: 14px; font-weight: 650; }
  .wheel-card small { display: block; margin-top: 2px; font-size: 12px; color: inherit; opacity: .8; }
  .wheel-card:hover { filter: brightness(1.06); outline: none; }
  .gift { display: block; width: 240px; max-width: 100%; border-radius: 12px; }
</style>

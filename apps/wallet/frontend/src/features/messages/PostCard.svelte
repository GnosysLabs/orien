<script lang="ts">
  import Globe from '@lucide/svelte/icons/globe';
  import UserLabel from './UserLabel.svelte';
  import Picture from './Picture.svelte';
  import Media from './Media.svelte';
  import YouTube from './YouTube.svelte';
  import type { Panel } from './model.ts';
  import Story from '../community/Story.svelte';
  import { feed as feedContext } from '../community/feed.svelte.ts';
  import PostMeme from '../memes/PostMeme.svelte';
  import { drawable } from '../memes/templates.ts';
  import { display } from '../../preferences.svelte.ts';
  import { headlines, video, type Post } from '../../services/community.ts';
  import type { Messenger, SharedPost } from '../../services/messages.ts';

  // A Community post shared in a chat, and in the share sheet as it will look there.
  let { post, body, sharer, playing, picture, open, youtube, spoken, translating }: {
    post: SharedPost;
    /** Shown when the post has no words of its own here. */ body?: string;
    /** Who sent it: a meme says whose it is only when it's someone else's. */ sharer?: string;
    /** A YouTube video the message itself already plays. */ playing?: string;
    picture: Messenger['picture']; open: (panel: Panel) => void; youtube?: Messenger['youtube'];
    /** The Market's translation of the post's words (a meme's captions), and whether chats are translated at all. */
    spoken?: string | null; translating?: boolean;
  } = $props();
  const { t } = display();
  const community = (() => { try { return feedContext(); } catch { return undefined; } })();
  // A shared meme is a picture like any other: outside the bubble, with no card
  // around it. If this app doesn't know its scene, its words show on the post's card.
  const meme = $derived(!post.gone && drawable(post.meme) ? post.meme : undefined);
  const by = $derived(post.author?.name);
  const news = $derived(!post.gone && post.kind && post.kind !== 'post' ? headlines[post.kind] : undefined);
  // The post in the reader's language, as in the feed, with the original a tap away.
  const translation = $derived(translating && !post.gone && !news && post.body ? spoken : undefined);
  let kept = $state(false);
  const original = $derived(community ? !!community.originals[post.id] : kept);
  const said = $derived((!original && translation) || post.body || body);
  function flip() {
    if (community) community.originals[post.id] = !original;
    else kept = !original;
  }
  const clip = $derived(youtube && !post.gone && post.body ? video(post.body) : undefined);
</script>

{#if meme}
  <!-- Its own buttons work; anywhere else on it opens the post. -->
  <div class="drawn">
    <button class="open" aria-label={post.body} onclick={() => open({ kind: 'post', id: post.id })}></button>
    <PostMeme {meme} translation={spoken} {translating} by={by === sharer ? undefined : by}
      profile={name => open({ kind: 'profile', person: { id: name === by ? post.author!.id : meme.from!.id, name } })}/>
  </div>
{:else if post.loading}
  <div class="post" aria-busy="true"><small class="eyebrow">{t('Community')}</small><span class="said">{t('Loading…')}</span></div>
{:else}
  <div class="post">
    {#if !post.gone && post.author?.banner}<span class="art" aria-hidden="true"><Picture file={post.author.banner} load={picture} label=""/></span>{/if}
    <button class="open" disabled={post.gone} onclick={() => open({ kind: 'post', id: post.id })}>
      <small class="eyebrow">{news ?? t('Community')}</small>
      {#if !post.gone || post.author}<span class="who">{#if post.author}<UserLabel person={post.author} load={picture}/>{:else}Orien Network{/if}</span>{/if}
      {#if !news}<span class="said" dir="auto">{post.gone ? t('Not available') : said}</span>{/if}
    </button>
    {#if translation}
      <button class="translate" onclick={flip}><Globe size={11}/>{#if original}<span>{t('Show translation')}</span>{:else}<span>{t('Translated')}</span><span class="dot">·</span><span>{t('Show original')}</span>{/if}</button>
    {/if}
    <!-- One of the network's own posts, whole. The card opens it, so nothing inside takes a click. -->
    {#if news && community}<div inert><Story post={post as Post}/></div>{/if}
    {#if clip && clip !== playing}<YouTube id={clip} {youtube}/>{/if}
    {#if !post.gone && (post.pictures?.length || post.gif)}
      <Media pictures={post.pictures} gif={post.gif} {picture} {open}/>
    {/if}
    {#if !post.gone}<small class="foot">{post.replies ?? 0} {post.replies === 1 ? 'reply' : 'replies'} · {post.reposts ?? 0} {post.reposts === 1 ? 'repost' : 'reposts'}</small>{/if}
  </div>
{/if}

<style>
  small { display: block; color: var(--quiet); font-size: calc(11px * var(--chat-text, 1)); }
  .drawn { position: relative; }
  .drawn :global(.made) { margin-top: 4px; }
  .drawn .open { position: absolute; inset: 0; z-index: 1; border-radius: 12px; }
  .drawn :global(.under button) { position: relative; z-index: 2; }
  .post { display: grid; position: relative; overflow: hidden; isolation: isolate; width: min(420px, 100%); grid-template-columns: minmax(0, 1fr); gap: 9px; padding: 13px 15px;
    margin: 4px 0 2px; border: 1px solid var(--stroke); border-radius: 16px; background: var(--surface, var(--panel)); text-align: left; }
  .post:hover { outline: 1px solid var(--accent); }
  .art { position: absolute; top: 0; left: 0; width: 75%; max-height: 150px; overflow: hidden; opacity: .5; z-index: -1; pointer-events: none;
    mask-image: linear-gradient(to bottom, #000, transparent), linear-gradient(to right, #000 40%, transparent); mask-composite: intersect; }
  .art :global(img) { display: block; width: 100%; height: 150px; object-fit: cover; }
  .eyebrow { font-size: calc(11px * var(--chat-text, 1)); font-weight: 700; letter-spacing: .05em; text-transform: uppercase; color: var(--quiet); }
  .who { display: block; margin: 5px 0 4px; font-weight: 600; }
  .said { display: block; white-space: pre-wrap; overflow-wrap: anywhere; }
  /* Over the button that opens the post. */
  .translate { display: flex; position: relative; z-index: 1; align-items: center; gap: 5px; width: fit-content; height: calc(22px * var(--chat-text, 1)); padding: 0 9px; white-space: nowrap;
    border: 1px solid color-mix(in srgb, currentColor 30%, transparent); border-radius: 999px; opacity: .75; font-size: calc(11.5px * var(--chat-text, 1)); }
  .translate :global(svg) { flex: none; }
  .translate .dot { opacity: .6; }
  .translate:hover { opacity: 1; background: color-mix(in srgb, currentColor 8%, transparent); }
  .foot { padding-top: 2px; }
  .post :global(.video) { margin-top: 0; }
  .post button { text-align: left; }
  .post .open::after { content: ''; position: absolute; inset: 0; }
</style>

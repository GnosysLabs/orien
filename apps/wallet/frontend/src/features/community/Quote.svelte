<script lang="ts">
  import { headlines, klipy, type Quote } from '../../services/community.ts';
  import { storyArt } from './art.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Name from '../looks/Name.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import Picture from '../messages/Picture.svelte';
  import { display } from '../../preferences.svelte.ts';
  import MemeView from '../memes/MemeView.svelte';
  import { read } from '../memes/reader.ts';
  import { drawable } from '../memes/templates.ts';

  function count(n: number | undefined, word: string) {
    return (n ?? 0).toLocaleString() + ' ' + (n === 1 ? word : word === 'reply' ? 'replies' : word + 's');
  }

  let { post, picture, open, text }: {
    post: Quote; picture?: (file: string) => Promise<string>; open?: (id: number) => void; text?: string;
  } = $props();
  const { settings } = display();
  const meme = $derived(!post.gone && drawable(post.meme) ? post.meme : undefined);
</script>

{#if post.gone}
  <div class="quote">This post is no longer available.</div>
{:else}
  {@const network = post.kind !== 'post'}
  {@const name = post.author?.name || 'Orien Network'}
  {@const photo = post.pictures?.[0] ?? post.link?.image}
  {@const art = storyArt(post.kind)}
  <button class="quote" disabled={!open} onclick={() => { if (!post.gone) open?.(post.id); }}>
    {#if art}<img class="art" src={art} alt=""/>{/if}
    <div><Avatar {name} id={post.author?.id} file={post.author?.picture} kind={network ? 'room' : 'direct'} look={network ? null : lookOf(post.author)} load={picture} size={22}/>
      <strong>{#if network}{name}{:else}<Name {name} look={lookOf(post.author)} sign={13}/>{/if}</strong> · {new Date(post.created * 1000).toLocaleDateString()}</div>
    {#if !meme}<p>{network ? headlines[post.kind] ?? 'Orien Network' : text ?? post.body}</p>{/if}
    {#if meme}<span class="meme"><MemeView {meme} words={read(meme, settings.language, text === post.body ? null : text).words} lang={settings.language}/></span>{/if}
    {#if photo}<span><Picture file={photo.name} load={picture}/></span>
    {:else if post.gif && klipy(post.gif.preview)}<img src={post.gif.preview} alt="GIF"/>{/if}
    {#if post.link?.title}<p>{post.link.title}</p>{/if}
    {#if post.poll}<small>Poll · {count(post.poll.total, 'vote')}</small>{/if}
    {#if post.replies || post.reposts || post.reactions?.length}
      <small>{count(post.replies, 'reply')} · {count(post.reposts, 'repost')} · {count(post.reactions?.reduce((n,r) => n+r.count,0), 'reaction')}</small>
    {/if}
  </button>
{/if}

<style>
  .quote { display: block; text-align: left; padding: 11px 13px; font-size: 13px; background: var(--panel); color: var(--quiet); border: 1px solid var(--stroke); border-radius: 8px; margin-top: 9px; width: 100%; }
  .quote { position: relative; isolation: isolate; overflow: hidden; }
  .quote .art { position: absolute; inset: 0; z-index: -1; opacity: .28; width: 100%; height: 84px; margin: 0;
    -webkit-mask-image: linear-gradient(#000, transparent); mask-image: linear-gradient(#000, transparent); }
  .meme { display: block; width: 220px; margin-top: 8px; }
  .quote small { display: block; margin-top: 9px; font-size: 11.5px; }
  button.quote:disabled { cursor: default; opacity: 1; }
  .quote:enabled:hover { background: var(--surface); }
  .quote div { display: flex; align-items: center; gap: 7px; font-size: 12px; }
  p { margin-top: 7px; line-height: 1.5; white-space: pre-wrap; }
  span, img { display: block; height: 90px; width: 120px; margin-top: 8px; object-fit: cover; overflow: hidden; border-radius: 6px; }
</style>

<script lang="ts">
  import { banner, headlines, klipy, shape, type Quote } from '../../services/community.ts';
  import { storyArt } from './art.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Name from '../looks/Name.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import Picture from '../messages/Picture.svelte';
  import { display } from '../../preferences.svelte.ts';
  import MemeView from '../memes/MemeView.svelte';
  import { read } from '../memes/reader.ts';
  import { drawable, template } from '../memes/templates.ts';

  function count(n: number | undefined, word: string) {
    return (n ?? 0).toLocaleString() + ' ' + (n === 1 ? word : word === 'reply' ? 'replies' : word + 's');
  }

  let { post, picture, open, text }: {
    post: Quote; picture?: (file: string) => Promise<string>; open?: (id: number) => void; text?: string;
  } = $props();
  const { settings, t } = display();
  const meme = $derived(!post.gone && drawable(post.meme) ? post.meme : undefined);
</script>

{#if post.gone}
  <div class="quote">This post is no longer available.</div>
{:else}
  {@const network = post.kind !== 'post'}
  {@const name = post.author?.name || 'Orien Network'}
  {@const photos = post.pictures?.slice(0, 4) ?? []}
  {@const gif = post.gif && klipy(post.gif.url) ? post.gif : undefined}
  {@const image = post.link?.image}
  {@const words = network ? headlines[post.kind] ?? 'Orien Network' : text ?? post.body}
  {@const art = storyArt(post.kind)}
  <button class="quote" disabled={!open} onclick={() => { if (!post.gone) open?.(post.id); }}>
    {#if art}<img class="art" src={art} alt=""/>{/if}
    <div class="by"><Avatar {name} id={post.author?.id} file={post.author?.picture} kind={network ? 'room' : 'direct'} look={network ? null : lookOf(post.author)} load={picture} size={22}/>
      <strong>{#if network}{name}{:else}<Name {name} look={lookOf(post.author)} sign={13}/>{/if}</strong> · {new Date(post.created * 1000).toLocaleDateString()}</div>
    {#if !meme && words}<p>{words}</p>{/if}
    {#if meme}{@const T = template(meme.template)}<span class="meme" style:--ratio={T.w / T.h}><MemeView {meme} words={read(meme, settings.language, text === post.body ? null : text).words} lang={settings.language}/></span>{/if}
    <!-- As big as on the post itself (.photos in community.css). -->
    {#if photos.length}
      <div class="photos" class:single={photos.length === 1} style:--ratio={photos.length === 1 ? shape(photos[0]!) : undefined}>
        {#each photos as photo}<div><Picture file={photo.name} load={picture} label={t('Photos')}/></div>{/each}
      </div>
    {:else if gif}
      <div class="photos single" style:--ratio={shape(gif)}><div><img src={gif.url} loading="lazy" alt="GIF"/></div></div>
    {:else if image?.name && banner(image)}
      <div class="photos single" style:--ratio={shape(image)}><div><Picture file={image.name} load={picture}/></div></div>
    {:else if image?.name}<span class="thumb"><Picture file={image.name} load={picture}/></span>{/if}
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
  .meme { display: block; width: min(100%, 520px, calc(var(--tall, 440px) * var(--ratio))); margin-top: 8px; }
  .quote small { display: block; margin-top: 9px; font-size: 11.5px; }
  button.quote:disabled { cursor: default; opacity: 1; }
  .quote:enabled:hover { background: var(--surface); }
  .by { display: flex; align-items: center; gap: 7px; font-size: 12px; }
  p { margin-top: 7px; line-height: 1.5; white-space: pre-wrap; }
  /* A link's small or square picture, beside nothing worth enlarging. */
  .thumb { display: block; height: 90px; width: 120px; margin-top: 8px; object-fit: cover; overflow: hidden; border-radius: 6px; }
</style>

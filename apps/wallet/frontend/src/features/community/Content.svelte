<script lang="ts">
  import Check from '@lucide/svelte/icons/check';
  import { display } from '../../preferences.svelte.ts';
  import { banner, linked, video, klipy, type Post } from '../../services/community.ts';
  import SharedCard from '../collectables/SharedCard.svelte';
  import { sharedPiece, captionOf } from '../collectables/share.ts';
  import VideoCard from '../orientube/VideoCard.svelte';
  import { sharedVideo } from '../orientube/share.ts';
  import OfferCard from '../exchange/OfferCard.svelte';
  import { sharedOffer } from '../exchange/share.ts';
  import AppCard from '../apps/AppCard.svelte';
  import { sharedApp } from '../apps/share.ts';
  import Mention from '../messages/Mention.svelte';
  import Picture from '../messages/Picture.svelte';
  import Quote from './Quote.svelte';
  import { feed } from './feed.svelte.ts';
  import PostMeme from '../memes/PostMeme.svelte';
  import { drawable } from '../memes/templates.ts';

  let { post }: { post: Post } = $props();
  const f = feed();
  const { t } = display();
  const id = $derived(video(post.body));
  const photos = $derived(post.pictures?.slice(0, 4) ?? []);
  const poll = $derived(post.poll);
  const plain = $derived(post.kind === 'post' && !poll && !photos.length && !post.gif);
  const piece = $derived(plain ? sharedPiece(post.body) : undefined);
  const tube = $derived(plain ? sharedVideo(post.body) : undefined);
  const offer = $derived(plain ? sharedOffer(post.body) : undefined);
  const mini = $derived(plain ? sharedApp(post.body) : undefined);
  // A meme's words are on its picture. The body holds them for apps that can't draw it.
  const meme = $derived(drawable(post.meme) ? post.meme : undefined);
  const text = $derived(meme ? '' : captionOf(piece ?? tube ?? offer ?? mini, f.text(post)));
  const link = $derived(post.link);
  // An older Market sends only the names.
  const who = (name: string) => post.named?.find(p => p.name.toLowerCase() === name.toLowerCase()) ?? f.known(name);
  function open(url: string) {
    if (f.client.offline) { f.toast('Links stay offline in the preview.'); return; }
    void f.run('link', async () => { await f.call({ kind: 'open', url }); });
  }
  // A lone photo or GIF is drawn in its own shape, so no bars sit beside it.
  const shape = (media: { width?: number; height?: number }) => media.width && media.height ? media.width / media.height : 4 / 3;
  function site(url: string) {
    try { return new URL(url).hostname.replace(/^www\./,''); } catch { return ''; }
  }
  function left(ends: number) {
    const secs = ends - f.now;
    const [step, unit] = secs >= 86400 ? [86400, 'day'] as const : secs >= 3600 ? [3600, 'hour'] as const : [60, 'minute'] as const;
    const n = Math.max(1, Math.round(secs / step));
    return n + ' ' + unit + (n === 1 ? '' : 's') + ' left';
  }
  function vote(option: number) {
    if (!f.verify(false)) return;
    void f.run('vote' + post.id, async () => {
      const result = await f.call({ kind: 'vote', id: post.id, option });
      f.patch(post.id, { poll: result });
    });
  }
</script>

{#if text}
  <p dir="auto">{#each linked(text, post.mentions) as part}{#if part.url}<button class="link" title={part.url} onclick={() => open(part.url!)}>{part.text}</button>{:else if part.tag}<button class="link" onclick={() => f.tag(part.tag!)}>{part.text}</button>{:else if part.name}{@const person = who(part.name)}<Mention {person} me={person.name.toLowerCase() === f.you?.name.toLowerCase()} picture={f.picture}
    open={person.bot || person.pet ? undefined : () => f.dialog = {kind:'card', name:person.name}}/>{:else}{part.text}{/if}{/each}</p>
  {#if f.translated(post)}
    <button class="link muted" onclick={() => f.originals[post.id] = !f.originals[post.id]}>
      {t(f.originals[post.id] ? 'Show translation' : 'Show original')}
    </button>
  {/if}
{/if}
{#if id && !f.client.offline}
  <iframe src={'https://orien.network/embed/youtube/?v=' + id} title="YouTube video" loading="lazy"
    sandbox="allow-scripts allow-same-origin allow-presentation" allow="encrypted-media; picture-in-picture; fullscreen" referrerpolicy="strict-origin-when-cross-origin"></iframe>
{/if}
{#if meme}
  <PostMeme {meme} translation={f.translations[post.id]} translating={f.translating} profile={name => f.profile(name)}
    remix={() => { if (f.verify()) f.dialog = { kind: 'meme', from: { id: post.id, name: post.author?.name ?? '', meme } }; }}/>
{/if}
{#if piece}
  <SharedCard {piece}/>
{:else if tube}
  <VideoCard id={tube.video}/>
{:else if offer}
  <OfferCard shared={offer}/>
{:else if mini}
  <AppCard id={mini.app}/>
{:else if photos.length}
  <div class="photos" class:single={photos.length === 1} style:--ratio={photos.length === 1 ? shape(photos[0]!) : undefined}>
    {#each photos as photo}
      <button aria-label="Open photo" onclick={() => f.dialog = { kind:'photo', file:photo.name }}>
        <Picture file={photo.name} load={f.picture} label={t('Photos')}>
          {#snippet fallback()}<span class="muted">{t('Not available')}</span>{/snippet}
        </Picture>
      </button>
    {/each}
  </div>
{:else if post.gif && (klipy(post.gif.url) || (f.client.offline && post.gif.url.startsWith('data:image/')))}
  <img class="gif" src={post.gif.url} loading="lazy" alt="GIF" width={post.gif.width} height={post.gif.height} style:--ratio={shape(post.gif)}/>
{:else if poll}
  {@const closed = poll.closed || poll.ends <= f.now}
  {@const results = closed || poll.voted != null || post.mine}
  <div class="poll">
    {#each poll.options as option, i}
      {#if results}
        {@const percent = poll.total ? Math.round(100 * (option.votes ?? 0) / poll.total) : 0}
        <div class="result line" class:mine={poll.voted === i}>
          <i style:width={percent + '%'}></i>
          <span class="grow" dir="auto">{f.answer(post, i)}</span>{#if poll.voted === i}<Check size={15}/>{/if}
          <b>{percent}%</b>
        </div>
      {:else}
        <button class="action" disabled={f.pending['vote'+post.id]} onclick={() => vote(i)}>{f.answer(post, i)}</button>
      {/if}
    {/each}
    <small>{poll.total.toLocaleString()} {poll.total === 1 ? 'vote' : 'votes'} · {closed ? t('Final results') : left(poll.ends)}</small>
  </div>
{:else if link && /^https?:\/\//.test(link.url)}
  {@const ratio = link.image?.name ? banner(link.image) : undefined}
  <button class="preview" class:wide={!!ratio} title={link.url} onclick={() => open(link.url)}>
    {#if link.image?.name}<span class="image" style:aspect-ratio={ratio}><Picture file={link.image.name} load={f.picture}/></span>{/if}
    <span class="words"><small>{link.site || site(link.url)}</small>
      {#if link.title}<strong>{link.title}</strong>{/if}
      {#if link.description}<span>{link.description}</span>{/if}
    </span>
  </button>
{/if}
{#if post.quote}
  <Quote post={post.quote} picture={f.picture} text={!post.quote.gone ? f.text(post.quote) : undefined} open={id => f.post(id)}/>
{/if}

<style>
  p { white-space: pre-wrap; line-height: 1.55; margin: 8px 0 0; user-select: text; -webkit-user-select: text; }
  p .link { display: inline; text-align: left; max-width: 100%; overflow-wrap: anywhere; }
  .gif, iframe, .preview { display: block; width: 100%; margin-top: 10px; border-radius: 12px; border: 0; }
  /* Its own shape, the same as a lone photo (.photos.single in community.css). */
  .gif { width: min(100%, 520px, calc(440px * var(--ratio))); height: auto; aspect-ratio: var(--ratio); object-fit: cover; background: var(--surface); }
  iframe { aspect-ratio: 16/9; }
  /* Capped so a link never grows into a poster in a wide window. */
  .preview { display: flex; align-items: center; max-width: 520px; text-align: left; border: 1px solid var(--stroke); overflow: hidden; }
  .preview:hover { background: var(--surface); }
  .image { display: block; width: 110px; height: 100px; flex: none; }
  .wide { flex-direction: column; align-items: stretch; }
  /* A banner keeps its own shape (1.91:1 for OpenGraph), so nothing is cropped. */
  .wide .image { width: 100%; height: auto; }
  .wide .words { border-top: 1px solid var(--stroke); }
  .words { display: grid; gap: 4px; padding: 12px; font-size: 13px; }
  .words span { color: var(--quiet); display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; overflow: hidden; }
  .poll { display: grid; gap: 6px; margin-top: 12px; }
  .poll button { justify-content: start; }
  .result { position: relative; padding: 7px 10px; background: var(--surface); isolation: isolate; border-radius: 5px; overflow: hidden; font-size: 13px; }
  i { position: absolute; left: 0; top: 0; bottom: 0; background: var(--selected); z-index: -1; }
  .mine i { background: var(--accent); opacity: .25; }
</style>

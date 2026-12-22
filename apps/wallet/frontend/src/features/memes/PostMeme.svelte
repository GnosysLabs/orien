<script lang="ts">
  import Repeat from '@lucide/svelte/icons/wand-sparkles';
  import { display } from '../../preferences.svelte.ts';
  import { feed } from '../community/feed.svelte.ts';
  import MemeView from './MemeView.svelte';
  import { read, reader, translate } from './reader.svelte.ts';
  import { template } from './templates.ts';
  import type { Meme } from './meme.ts';

  /** A meme on a post, in the reader's language. */
  let { meme, by }: { meme: Meme; by?: string } = $props();
  const f = feed();
  const { t } = display();
  const T = $derived(template(meme.template));
  let original = $state(false);
  const mine = $derived(read(meme));
  const language = $derived(new Intl.DisplayNames(['en'], { type: 'language' }).of(meme.lang));
  // Typed words: asked for once this reader's language needs them.
  $effect(() => { if (mine.waiting) void translate(meme, reader.lang); });
</script>

<div class="made" style:--ratio={T.w / T.h}>
  <MemeView {meme} words={original ? meme.words : mine.words} lang={original ? meme.lang : reader.lang}/>
  <div class="line wrap under">
    <button class="action remix" onclick={() => { if (f.verify()) f.dialog = { kind: 'meme', from: meme, by }; }}><Repeat size={14}/>Remix{#if meme.remixes}<b>{meme.remixes}</b>{/if}</button>
    {#if meme.from}<span class="muted">Remix of <button class="link" onclick={() => f.profile(meme.from!)}>{meme.from}</button></span>{/if}
    {#if mine.translated}
      <span class="muted">{original ? 'Written in ' : 'Translated from '}{language}</span>
      <button class="link muted" onclick={() => original = !original}>{t(original ? 'Show translation' : 'Show original')}</button>
    {/if}
  </div>
</div>

<style>
  .made { width: min(100%, 520px, calc(560px * var(--ratio))); margin-top: 10px; }
  .under { gap: 6px 12px; margin-top: 10px; font-size: 12.5px; }
  .remix { gap: 6px; border-radius: 99px; }
  .remix b { color: var(--dim); font-weight: 500; }
</style>

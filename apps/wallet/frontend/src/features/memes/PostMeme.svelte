<script lang="ts">
  import Wand from '@lucide/svelte/icons/wand-sparkles';
  import { display } from '../../preferences.svelte.ts';
  import MemeView from './MemeView.svelte';
  import { read } from './reader.ts';
  import { template } from './templates.ts';
  import type { Meme } from './meme.ts';

  /** A meme on a post, in the reader's language. `translation` is the Market's, for typed words. */
  let { meme, translation, translating = true, remix, profile, by }: {
    meme: Meme; translation?: string | null; translating?: boolean; remix?: () => void; profile?: (name: string) => void;
    /** Whose meme it is, where nothing around it says so (a chat). */
    by?: string;
  } = $props();
  const { t, format, settings } = display();
  const T = $derived(template(meme.template));
  let original = $state(false);
  const mine = $derived(read(meme, settings.language, translation));
  const shown = $derived(translating && mine.translated && !original);
  const from = $derived(meme.from && format('Remix of {0}', '\n').split('\n'));
</script>

<div class="made" style:--ratio={T.w / T.h}>
  <MemeView {meme} words={shown ? mine.words : meme.words} lang={shown ? settings.language : meme.lang}/>
  {#if remix || by || from || (translating && mine.translated)}<div class="line wrap under">
    {#if remix}<button class="action remix" onclick={remix}><Wand size={14}/>{t('Remix')}{#if meme.remixes}<b>{meme.remixes.toLocaleString(settings.language)}</b>{/if}</button>{/if}
    {#if by}<button class="link" onclick={() => profile?.(by)}>{by}</button>{/if}
    {#if meme.from && from}<span class="muted">{from[0]}<button class="link" onclick={() => profile?.(meme.from!.name)}>{meme.from.name}</button>{from[1]}</span>{/if}
    {#if translating && mine.translated}
      <button class="link muted" onclick={() => original = !original}>{t(original ? 'Show translation' : 'Show original')}</button>
    {/if}
  </div>{/if}
</div>

<style>
  .made { width: min(100%, 520px, calc(560px * var(--ratio))); margin-top: 10px; }
  /* Whole here: a chat has no .line, .muted or .link of its own. */
  .under { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; margin-top: 10px; font-size: calc(12.5px * var(--chat-text, 1)); }
  .under .muted { color: var(--quiet); }
  .remix { gap: 6px; border-radius: 99px; }
  .remix b { color: var(--dim); font-weight: 500; }
</style>

<script lang="ts" module>
  import type { Meme } from '../features/memes/meme.ts';
  /** What the 1.x page knows about a meme on a post, and tells again when it changes. */
  export type V1MemeView = {
    language: string; meme: Meme;
    /** The Market's translation of the post's body, once it is here. */
    translation?: string | null;
    /** Whether posts are translated at all (Settings). */
    translating?: boolean;
  };
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import PostMeme from '../features/memes/PostMeme.svelte';
  import MemeView from '../features/memes/MemeView.svelte';
  import { read } from '../features/memes/reader.ts';
  import './phone-meme.css';

  // A meme on a 1.x post. `plain` is the picture alone, as in a quoted post.
  let { view: first, plain = false, remix, profile, by }: {
    view: V1MemeView; plain?: boolean; remix?: () => void; profile?: (name: string) => void; by?: string;
  } = $props();
  const shown = setDisplay(new Display({ language: untrack(() => first.language) }));
  let view = $state.raw(untrack(() => first));
  /** New words, counts or language, in the picture already showing. */
  export function set(next: V1MemeView) {
    shown.settings.language = next.language;
    view = next;
  }
  // On its own, so new words alone don't draw the picture again.
  const meme = $derived(view.meme);
  const translating = $derived(view.translating ?? true);
</script>

<div class="v1-meme" class:plain>
  {#if plain}
    <MemeView {meme} words={translating ? read(meme, view.language, view.translation).words : meme.words}
      lang={translating ? view.language : meme.lang}/>
  {:else}
    <PostMeme {meme} translation={view.translation} {translating} {remix} {profile} {by}/>
  {/if}
</div>

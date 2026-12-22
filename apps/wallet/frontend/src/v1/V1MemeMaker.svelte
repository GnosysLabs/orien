<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import MemeMaker from '../features/memes/MemeMaker.svelte';
  import type { NewMeme, Remix, Troupe } from '../features/memes/meme.ts';
  import './phone-meme.css';

  // The 2.0 meme maker over the 1.x wallet: the whole screen on a phone, 2.0's
  // own dialog in a wide window. `post` sends it; the page closes this after.
  let { language, from, troupe, post, problem, current, close }: {
    language: string; from?: Remix; troupe: () => Promise<Troupe>; post: (meme: NewMeme) => Promise<void>;
    problem: (error: unknown) => string; current: () => boolean; close: () => void;
  } = $props();
  setDisplay(new Display({ language: untrack(() => language) }));
  let sending = false;
  async function send(meme: NewMeme) {
    sending = true;
    try { await post(meme); } finally { sending = false; }
  }
  /** Android's back. A meme on its way stays until the Market answers. */
  export function back() { if (!sending) close(); }
  onMount(() => {
    // The 1.x app switched account or signed out under the page.
    const timer = setInterval(() => { if (!current()) close(); }, 2000);
    return () => clearInterval(timer);
  });
</script>

<div class="v1-shop v1-meme">
  <MemeMaker {from} {troupe} post={send} {problem} close={back}/>
</div>

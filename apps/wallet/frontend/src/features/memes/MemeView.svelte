<script lang="ts">
  import { scene, type Meme } from './meme.ts';
  import { template as find } from './templates.ts';
  import { fit } from './fit.ts';
  import { say } from './reader.ts';

  /** One meme: the scene, with its words set over it as real text. With `type` the words are typed right on the picture. */
  let { meme, words = meme.words, lang, type, tap }: {
    meme: Meme; words?: string[]; lang?: string; type?: (slot: number, text: string) => void; tap?: (cast: number) => void;
  } = $props();
  const T = $derived(find(meme.template));
  const markup = $derived(scene(T, meme.actors, meme.moods));
  let width = $state(0);
  let layer: HTMLElement;

  function pressed(event: MouseEvent) {
    const cast = (event.target as Element).closest('[data-cast]');
    if (cast && tap) tap(Number(cast.getAttribute('data-cast')));
  }
  function input(event: Event, i: number) {
    const node = event.currentTarget as HTMLElement;
    const text = node.innerText.replace(/\s*\n\s*/g, ' ');
    if (!text.trim()) node.textContent = ''; // Leaves no stray line break, so the hint shows again.
    type?.(i, text.trim() ? text : '');
  }
  function keys(event: KeyboardEvent, i: number) {
    if (event.key !== 'Enter' || event.isComposing) return;
    event.preventDefault();
    const all = layer.querySelectorAll<HTMLElement>('[contenteditable]');
    (all[i + 1] ?? all[0])?.focus();
  }
  // Typing owns the text while it goes on; anything else (the dice, a new template) writes it in.
  function typing(node: HTMLElement, text: string) {
    const put = (value: string) => { if (node.innerText.trim() !== value.trim()) node.textContent = value; };
    put(text);
    return { update: put };
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="view" class:live={!!tap} bind:clientWidth={width} style:aspect-ratio={T.w + ' / ' + T.h} onclick={pressed}>
  {@html markup}
  <!-- Not "words": Wallet 1.x has a look of its own for that class. -->
  <div class="captions" bind:this={layer} style:width={T.w + 'px'} style:height={T.h + 'px'} style:transform={'scale(' + width / T.w + ')'} {lang}>
    {#each T.text as slot, i (T.id + i)}
      {@const text = words[i] ?? ''}
      {@const max = slot.max ?? (slot.look === 'sign' ? 84 : 110)}
      <div class="slot {slot.look ?? 'meme'} {slot.align ?? 'middle'}" class:type style:left={slot.x + 'px'} style:top={slot.y + 'px'}
        style:width={slot.w + 'px'} style:height={slot.h + 'px'} style:color={slot.color} style:transform={slot.turn ? `rotate(${slot.turn}deg)` : undefined}
        onclick={event => { if (type) (event.currentTarget.firstElementChild as HTMLElement).focus(); }}>
        {#if type}
          <span contenteditable="plaintext-only" role="textbox" tabindex="0" aria-label={say(slot.hint, lang ?? 'en')} data-hint={say(slot.hint, lang ?? 'en')} spellcheck="false" dir="auto"
            use:typing={text} use:fit={{ text, max }} oninput={event => input(event, i)} onkeydown={event => keys(event, i)}></span>
        {:else}<span dir="auto" use:fit={{ text, max }}>{text}</span>{/if}
      </div>
    {/each}
  </div>
</div>

<style>
  @font-face { font-family: 'Orien Meme'; src: url('../../assets/fonts/anton.woff2') format('woff2'); font-weight: 100 900; font-display: swap; }
  .view { position: relative; width: 100%; overflow: hidden; border-radius: 12px; }
  .view > :global(svg) { position: absolute; inset: 0; width: 100%; height: 100%; }
  .live :global([data-cast]) { cursor: pointer; }
  .captions { position: absolute; left: 0; top: 0; transform-origin: 0 0; pointer-events: none; letter-spacing: 0; }
  .slot { position: absolute; display: flex; justify-content: center; align-items: center; text-align: center; border-radius: 18px; }
  .slot.top { align-items: flex-start; }
  .slot.bottom { align-items: flex-end; }
  .slot span { max-width: 100%; text-wrap: balance; }
  /* Korean breaks between words, not inside them. */
  .slot span:lang(ko) { word-break: keep-all; }
  .meme { color: #fff; font-family: 'Orien Meme', Impact, 'Arial Black', 'Hiragino Sans', 'PingFang SC', 'Noto Sans CJK JP', 'Noto Sans', sans-serif; font-weight: 900;
    line-height: 1.16; text-transform: uppercase; }
  /* On the words themselves, so the edge grows with their size. */
  .meme span { -webkit-text-stroke: .14em #000; paint-order: stroke fill; }
  .sign { font-weight: 750; line-height: 1.14; }
  .sign span { letter-spacing: -.015em; }
  /* Typing right on the picture: a soft box marks each place for words. */
  .type { pointer-events: auto; cursor: text; box-shadow: inset 0 0 0 3px #ffffff59; transition: box-shadow .15s; }
  .type.sign { box-shadow: inset 0 0 0 3px #0000001f; }
  .type:focus-within { box-shadow: inset 0 0 0 4px #fff; }
  .type.sign:focus-within { box-shadow: inset 0 0 0 4px #0006; }
  .type span { min-width: 1ch; outline: none; user-select: text; -webkit-user-select: text; }
  .type span:empty::before { content: attr(data-hint); opacity: .55; }
</style>

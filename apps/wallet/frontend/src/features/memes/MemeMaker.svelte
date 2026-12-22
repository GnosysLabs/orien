<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Dices from '@lucide/svelte/icons/dices';
  import Languages from '@lucide/svelte/icons/languages';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { MOODS } from '../pets/stickers.ts';
  import { drawOrien, type Stage } from '../pets/orien.ts';
  import { SAMPLE_ORIEN } from '../pets/outfits.ts';
  import MemeView from './MemeView.svelte';
  import { scene, type Actor, type Meme, type NewMeme, type Remix, type Troupe } from './meme.ts';
  import { template, templates } from './templates.ts';
  import { say } from './reader.ts';

  /** Pick a scene, type on it, post it. `from` starts as a remix of someone's meme. */
  let { from, troupe: load, post: send, close: leave, problem }: {
    from?: Remix; troupe: () => Promise<Troupe>; post: (meme: NewMeme) => Promise<void>; close: () => void;
    /** What to say when the Market turned it down. */
    problem: (error: unknown) => string;
  } = $props();
  const { t, format, settings } = display();
  const own = untrack(() => settings.language);
  let troupe = $state.raw<Troupe>();
  let friend = $state.raw<Troupe['friends'][number]>();
  // Until the Market says who can be in it, a sample Orien stands there.
  const me = $derived<Actor>(troupe?.you ?? { seed: SAMPLE_ORIEN, stage: 'Regular' });
  const actors = $derived(friend ? [me, friend] : [me]);
  onMount(() => {
    let live = true;
    load().then(found => { if (live) { troupe = found; friend = found.friends[0]; } }, () => { /* The scenes work without it. */ });
    return () => { live = false; };
  });
  let meme = $state<{ template: string; words: string[]; moods: Meme['moods'] }>(untrack(() => ({
    template: from?.meme.template ?? templates[0]!.id, words: from ? template(from.meme.template).text.map(() => '') : [],
    moods: [...from?.meme.moods ?? []] })));
  const T = $derived(template(meme.template));
  const full = $derived<Meme>({ ...meme, lang: own, actors });
  const costar = $derived(T.cast.some(c => c.who));
  // You may follow hundreds: their Oriens are drawn as you scroll to them.
  const BATCH = 24;
  let drawn = $state(BATCH);
  function along(row: HTMLElement) {
    if (drawn < (troupe?.friends.length ?? 0) && row.scrollLeft + row.clientWidth * 2 > row.scrollWidth) drawn += BATCH;
  }
  /** A mouse wheel only turns up and down; the row goes sideways. */
  function wheel(event: WheelEvent & { currentTarget: HTMLElement }) {
    const row = event.currentTarget;
    if (event.shiftKey || Math.abs(event.deltaY) <= Math.abs(event.deltaX) || row.scrollWidth <= row.clientWidth) return;
    event.preventDefault();
    row.scrollLeft += event.deltaMode ? event.deltaY * 30 : event.deltaY;
  }
  // Someone else's scene stays theirs to be credited for until another is picked.
  const remix = $derived(from && from.meme.template === meme.template ? from : undefined);
  const thumbs = $derived(Object.fromEntries(templates.map(item => [item.id, scene(item, actors)])));
  let busy = $state(false);
  let issue = $state('');

  const last: Record<string, number> = {};
  function roll() {
    const next = last[T.id] === undefined ? Math.floor(Math.random() * T.ideas.length) : (last[T.id]! + 1) % T.ideas.length;
    last[T.id] = next;
    meme.words = T.ideas[next]!.map(word => say(word, own));
  }
  function pick(id: string) {
    if (id === meme.template) return;
    // What was typed comes along, as far as the new scene has places for it.
    const places = template(id).text.length;
    const idea = T.ideas[last[meme.template] ?? -1];
    const wrote = !idea || idea.some((word, i) => say(word, own) !== meme.words[i]);
    meme = { template: id, moods: [], words: wrote ? Array.from({ length: places }, (_, i) => meme.words[i] ?? '') : [] };
    if (!meme.words.some(Boolean)) roll();
  }
  if (!untrack(() => from)) roll();
  function mood(cast: number) {
    const now = meme.moods[cast] ?? T.cast[cast]!.mood;
    const moods = T.cast.map((_, i) => meme.moods[i] ?? null);
    moods[cast] = MOODS[(MOODS.indexOf(now) + 1) % MOODS.length]!;
    meme.moods = moods;
  }
  function write(slot: number, text: string) {
    const words = T.text.map((_, i) => meme.words[i] ?? '');
    words[slot] = text;
    meme.words = words;
  }
  async function post() {
    if (busy || empty) return;
    busy = true; issue = '';
    try {
      await send({ template: T.id, lang: own, words: T.text.map((_, i) => (meme.words[i] ?? '').trim()), moods: T.cast.map((_, i) => meme.moods[i] ?? null),
        friend: costar ? friend?.id : undefined, from: remix?.id });
    } catch (e) { issue = problem(e); }
    finally { busy = false; }
  }
  const empty = $derived(!meme.words.some(word => word?.trim()));
  // The Market's own limits (memes.rs).
  const long = $derived(meme.words.some(word => [...word].length > 120) || [...meme.words.join('\n')].length > 400);
  function close() { if (!busy) leave(); }
</script>

<Modal z={6} title={t('Make a meme')} {close} {busy} bare size="wide">
  <div class="maker">
    <section class="stage">
      <div class="board" style:--ratio={T.w / T.h}>
        {#key meme.template}
          <MemeView meme={full} lang={own} type={write} tap={mood}/>
        {/key}
      </div>
      <p class="muted tip">{t('Type right on the picture. Tap an Orien to change its mood.')}</p>
      <p class="muted tip spoken"><Languages size={15}/>{t('Everyone sees your meme in their own language.')}</p>
    </section>
    <section class="side">
      <!-- Not a <header>: Wallet 1.x sizes every phone header for its screens. -->
      <div class="top"><h2>{remix ? format('Remix {0}’s meme', remix.name) : t('Make a meme')}</h2>
        <button class="icon" aria-label={t('Close')} onclick={close}><X size={17}/></button></div>
      <div class="picks">
        {#each templates as item (item.id)}
          <button class="pick" aria-pressed={item.id === meme.template} onclick={() => pick(item.id)}>
            <span class="thumb">{@html thumbs[item.id]}</span>{say(item.name, own)}
          </button>
        {/each}
      </div>
      {#if costar && troupe && !troupe.friends.length}
        <p class="muted nobody">{t('Follow people to put their Oriens in your memes.')}</p>
      {:else if costar && troupe}
        <div class="costar"><span>{t('Starring')}</span>
          <div class="friends" onscroll={event => along(event.currentTarget)} onwheel={wheel}>
            {#each troupe.friends.slice(0, drawn) as person (person.id)}
              <button aria-label={person.name} aria-pressed={person.id === friend?.id} onclick={() => friend = person}>
                {@html drawOrien(person.seed, { stage: person.stage as Stage, evo: person.evo, outfit: person.outfit, close: true, still: true })}<small>{person.name}</small>
              </button>
            {/each}
          </div>
        </div>
      {/if}
      {#if troupe && !troupe.you.adopted}<p class="muted adopt">{t('Adopt an Orien to put your own in the picture.')}</p>{/if}
      {#if long}<p class="issue" role="alert">{t('Those captions have too many words.')}</p>{/if}
      {#if issue}<p class="issue" role="alert">{issue}</p>{/if}
      <div class="go">
        <button class="action dice" onclick={roll}><Dices size={17}/>{t('Another caption')}</button>
        <button class="action primary" disabled={busy || empty || long} onclick={post}>{t(busy ? 'Posting' : 'Post')}</button>
      </div>
    </section>
  </div>
</Modal>

<style>
  .maker { display: grid; grid-template-columns: minmax(0, 1fr) 392px; height: min(720px, calc(100dvh - 34px)); min-height: 0; }
  section { min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .stage { align-items: center; justify-content: safe center; gap: 12px; padding: 22px; background: var(--background); overflow-y: auto; }
  .board { width: min(100%, calc((min(720px, 100dvh - 34px) - 130px) * var(--ratio))); }
  .tip { text-align: center; font-size: 12.5px; }
  .spoken { display: flex; align-items: center; justify-content: center; gap: 7px; }
  .spoken :global(svg) { flex: none; }
  .side { border-left: 1px solid var(--stroke); }
  .top { display: flex; align-items: center; justify-content: space-between; padding: 15px 14px 13px 20px; }
  h2 { font-size: 17px; font-weight: 640; letter-spacing: -.02em; }
  .picks { border-top: 1px solid var(--stroke); flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 14px 10px; align-content: start; padding: 16px 20px; }
  .pick { display: grid; gap: 6px; justify-items: center; align-content: start; font-size: 11.5px; line-height: 1.25; color: var(--quiet); text-align: center; overflow-wrap: normal; }
  .thumb { display: block; width: 100%; aspect-ratio: 1; border-radius: 10px; overflow: hidden; box-shadow: 0 0 0 1px var(--stroke); transition: transform .16s cubic-bezier(.2, .8, .2, 1); }
  .thumb :global(> svg) { width: 100%; height: 100%; pointer-events: none; }
  .pick:hover .thumb { transform: translateY(-2px); }
  .pick[aria-pressed=true] { color: var(--ink); font-weight: 600; }
  .pick[aria-pressed=true] .thumb { box-shadow: 0 0 0 2px var(--panel), 0 0 0 4px var(--ink); }
  .costar { display: flex; align-items: center; gap: 12px; padding: 9px 0 9px 20px; border-top: 1px solid var(--stroke); font-size: 12.5px; color: var(--quiet); }
  /* Only the friends scroll, to the very edge: the word beside them keeps its full width. */
  .costar span { flex: none; white-space: nowrap; }
  .friends { display: flex; align-items: center; gap: 6px; min-width: 0; margin-left: auto; padding-right: 20px; overflow-x: auto; scrollbar-width: none; }
  .costar button { flex: none; }
  .costar button { display: grid; justify-items: center; gap: 2px; padding: 4px 7px; border-radius: 10px; }
  .costar button[aria-pressed=true] { background: var(--selected); color: var(--ink); }
  .costar :global(svg) { width: 34px; height: 34px; }
  .costar small { font-size: 11px; white-space: nowrap; }
  .nobody { padding: 12px 20px; border-top: 1px solid var(--stroke); font-size: 12.5px; }
  .adopt { padding: 10px 20px 0; font-size: 12.5px; }
  .issue { padding: 10px 20px 0; color: var(--danger, #ff9d9d); }
  .go { display: flex; gap: 8px; padding: 14px 20px 18px; border-top: 1px solid var(--stroke); }
  .go .action { min-height: 46px; border-radius: 13px; font-size: 14.5px; font-weight: 560; padding-inline: 16px; }
  .go .primary { flex: 1; background: var(--ink); color: var(--background); border-color: transparent; }
  .go .primary:enabled:hover { background: var(--accent); }
  @media (max-width: 860px) {
    .maker { display: flex; flex-direction: column; height: calc(100dvh - 24px); }
    .stage { flex: 1; justify-content: flex-start; padding: 14px 14px 10px; gap: 9px; order: 1; }
    .board { width: min(100%, calc(40dvh * var(--ratio))); }
    .side { order: 2; border-left: 0; border-top: 1px solid var(--stroke); flex: none; }
    .side .top { position: absolute; top: 0; left: 0; right: 0; padding: 12px 10px 8px 16px; }
    .maker { padding-top: 52px; position: relative; }
    .picks { border: 0; flex: none; display: flex; gap: 10px; overflow-x: auto; padding: 8px 14px 10px; scrollbar-width: none; }
    .pick { flex: none; width: 82px; }
    .costar { padding: 4px 0 4px 14px; }
    .friends { padding-right: 14px; }
    .nobody { padding: 10px 14px; }
    .go { padding: 10px 14px calc(14px + env(safe-area-inset-bottom)); }
  }
  @media (prefers-reduced-motion: reduce) { .thumb { transition: none; } }
</style>

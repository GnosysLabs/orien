<script lang="ts">
  import { untrack } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import Dices from '@lucide/svelte/icons/dices';
  import Languages from '@lucide/svelte/icons/languages';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem } from '../../services/community.ts';
  import { feed } from '../community/feed.svelte.ts';
  import { MOODS } from '../pets/stickers.ts';
  import { drawOrien, type Stage } from '../pets/orien.ts';
  import MemeView from './MemeView.svelte';
  import { scene, type Actor, type Meme } from './meme.ts';
  import { template, templates } from './templates.ts';
  import { languages, read, say, translate, type Lang } from './reader.svelte.ts';
  import { friends, mine } from '../../preview/memes.ts';

  /** Pick a scene, type on it, post it. `from` starts as a remix of someone's meme. */
  let { from, by }: { from?: Meme; by?: string } = $props();
  const f = feed();
  const { t } = display();
  const me = mine();
  const own: Lang = 'en'; // The writer's language: the app's own once built.
  let friend = $state.raw<Actor>(friends[0]!);
  let meme = $state<Meme>(untrack(() => ({ template: from?.template ?? templates[0]!.id, words: from ? template(from.template).text.map(() => '') : [],
    lang: own, moods: [...from?.moods ?? []], actors: [], from: by })));
  const T = $derived(template(meme.template));
  const full = $derived<Meme>({ ...meme, actors: [me, friend] });
  const costar = $derived(T.cast.some(c => c.who));
  let kind = $state<'all' | 'words' | 'none'>('all');
  const shown = $derived(templates.filter(item => kind === 'all' || (kind === 'none') === !item.text.length));
  const thumbs = $derived(Object.fromEntries(templates.map(item => [item.id, scene(item, [me, friend])])));
  let busy = $state(false);
  let issue = $state('');
  // Seen as a reader in another language; typing happens in your own.
  let seen = $state<Lang>(own);
  const view = $derived(read(full, seen));
  let note = $state('');
  let asked = 0;

  const last: Record<string, number> = {};
  function roll() {
    seen = own; note = '';
    if (!T.ideas.length) return;
    const next = last[T.id] === undefined ? Math.floor(Math.random() * T.ideas.length) : (last[T.id]! + 1) % T.ideas.length;
    last[T.id] = next;
    meme.words = T.ideas[next]!.map(word => say(word, own));
  }
  function pick(id: string) {
    if (id === meme.template) return;
    seen = own; note = '';
    // What was typed comes along, as far as the new scene has places for it.
    const places = template(id).text.length;
    const typed = last[meme.template] === undefined || !T.ideas[last[meme.template]!]?.every((word, i) => word === meme.words[i]);
    meme = { ...meme, template: id, moods: [], from: from && id === from.template ? by : undefined,
      words: typed ? Array.from({ length: places }, (_, i) => meme.words[i] ?? '') : [] };
    if (!meme.words.some(Boolean)) roll();
  }
  if (!untrack(() => from)) roll();
  function mood(cast: number) {
    const now = meme.moods[cast] ?? T.cast[cast]!.mood;
    const moods = T.cast.map((_, i) => meme.moods[i]);
    moods[cast] = MOODS[(MOODS.indexOf(now) + 1) % MOODS.length];
    meme.moods = moods;
  }
  async function see(lang: Lang) {
    seen = lang; note = '';
    const token = ++asked;
    if (!read(full, lang).waiting) return;
    note = 'Translating…';
    const done = await translate(full, lang);
    if (token === asked) note = done ? '' : 'Your own words get translated when this is live. Ready captions already show it here.';
  }
  async function post() {
    if (busy) return;
    busy = true; issue = '';
    try { await f.postMeme($state.snapshot(full) as Meme); }
    catch (e) { issue = problem(e); }
    finally { busy = false; }
  }
  const empty = $derived(!!T.text.length && !meme.words.some(word => word?.trim()));
  function close() { if (!busy) f.dialog = undefined; }
</script>

<Modal z={6} title="Make a meme" {close} {busy} bare size="wide">
  <div class="maker">
    <section class="stage">
      <div class="board" style:--ratio={T.w / T.h}>
        {#key meme.template + (seen === own)}
          <MemeView meme={full} words={view.words} lang={seen} type={seen === own ? (i, text) => { const words = T.text.map((_, n) => meme.words[n] ?? ''); words[i] = text; meme.words = words; } : undefined} tap={mood}/>
        {/key}
      </div>
      <p class="muted tip">{T.text.length ? 'Type right on the picture. Tap an Orien to change its mood.' : 'No words needed, so everyone gets it. Tap an Orien to change its mood.'}</p>
      {#if T.text.length}
        <div class="see">
          <span class="line"><Languages size={15}/>See it as others will</span>
          <div class="chip-row">
            {#each Object.entries(languages) as [code, name]}
              <button class="ui-chip" lang={code} aria-pressed={seen === code} onclick={() => see(code as Lang)}>{name}</button>
            {/each}
          </div>
          {#if note}<p class="muted" role="status">{note}</p>{/if}
        </div>
      {/if}
    </section>
    <section class="side">
      <header><h2>{by && meme.from ? 'Remix ' + by + '’s meme' : 'Make a meme'}</h2>
        <button class="icon" aria-label={t('Close')} onclick={close}><X size={17}/></button></header>
      <div class="chip-row kinds">
        {#each [['all', 'All'], ['words', 'With words'], ['none', 'No words needed']] as const as [id, name]}
          <button class="ui-chip" aria-pressed={kind === id} onclick={() => kind = id}>{name}</button>
        {/each}
      </div>
      <div class="picks">
        {#each shown as item (item.id)}
          <button class="pick" aria-pressed={item.id === meme.template} onclick={() => pick(item.id)}>
            <span class="thumb">{@html thumbs[item.id]}</span>{item.name}
          </button>
        {/each}
      </div>
      {#if costar}
        <div class="costar"><span>With</span>
          {#each friends as person (person.name)}
            <button aria-label={person.name + '’s Orien'} aria-pressed={person.name === friend.name} onclick={() => friend = person}>
              {@html drawOrien(person.seed, { stage: person.stage as Stage, outfit: person.outfit, close: true, still: true })}<small>{person.name}</small>
            </button>
          {/each}
        </div>
      {/if}
      {#if issue}<p class="issue" role="alert">{issue}</p>{/if}
      <div class="go">
        {#if T.ideas.length}<button class="action dice" onclick={roll}><Dices size={17}/>Another caption</button>{/if}
        <button class="action primary" disabled={busy || empty} onclick={post}>{t(busy ? 'Posting' : 'Post')}</button>
      </div>
    </section>
  </div>
</Modal>

<style>
  .maker { display: grid; grid-template-columns: minmax(0, 1fr) 392px; height: min(720px, calc(100dvh - 34px)); min-height: 0; }
  section { min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .stage { align-items: center; justify-content: center; gap: 12px; padding: 22px; background: var(--background); overflow-y: auto; }
  .board { width: min(100%, calc((min(720px, 100dvh - 34px) - 190px) * var(--ratio))); }
  .tip { text-align: center; font-size: 12.5px; }
  .see { display: grid; justify-items: center; gap: 8px; font-size: 12.5px; color: var(--quiet); }
  .see .line { gap: 7px; }
  .see .chip-row { justify-content: center; flex-wrap: wrap; }
  .see p { text-align: center; }
  .side { border-left: 1px solid var(--stroke); }
  header { display: flex; align-items: center; justify-content: space-between; padding: 15px 14px 13px 20px; }
  h2 { font-size: 17px; font-weight: 640; letter-spacing: -.02em; }
  .kinds { padding: 0 20px 13px; border-bottom: 1px solid var(--stroke); }
  .picks { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 14px 10px; align-content: start; padding: 16px 20px; }
  .pick { display: grid; gap: 6px; justify-items: center; align-content: start; font-size: 11.5px; line-height: 1.25; color: var(--quiet); text-align: center; overflow-wrap: normal; }
  .thumb { display: block; width: 100%; aspect-ratio: 1; border-radius: 10px; overflow: hidden; box-shadow: 0 0 0 1px var(--stroke); transition: transform .16s cubic-bezier(.2, .8, .2, 1); }
  .thumb :global(> svg) { width: 100%; height: 100%; pointer-events: none; }
  .pick:hover .thumb { transform: translateY(-2px); }
  .pick[aria-pressed=true] { color: var(--ink); font-weight: 600; }
  .pick[aria-pressed=true] .thumb { box-shadow: 0 0 0 2px var(--panel), 0 0 0 4px var(--ink); }
  .costar { display: flex; align-items: center; gap: 6px; padding: 9px 20px; border-top: 1px solid var(--stroke); font-size: 12.5px; color: var(--quiet); }
  .costar span { margin-right: auto; }
  .costar button { display: grid; justify-items: center; gap: 2px; padding: 4px 7px; border-radius: 10px; }
  .costar button[aria-pressed=true] { background: var(--selected); color: var(--ink); }
  .costar :global(svg) { width: 34px; height: 34px; }
  .costar small { font-size: 11px; }
  .issue { padding: 10px 20px 0; color: var(--danger, #ff9d9d); }
  .go { display: flex; gap: 8px; padding: 14px 20px 18px; border-top: 1px solid var(--stroke); }
  .go .action { min-height: 46px; border-radius: 13px; font-size: 14.5px; font-weight: 560; padding-inline: 16px; }
  .go .primary { flex: 1; background: var(--ink); color: var(--background); border-color: transparent; }
  .go .primary:enabled:hover { background: var(--accent); }
  @media (max-width: 860px) {
    .maker { display: flex; flex-direction: column; height: calc(100dvh - 24px); }
    .stage { flex: 1; justify-content: flex-start; padding: 14px 14px 10px; gap: 9px; order: 1; }
    .board { width: min(100%, calc(40dvh * var(--ratio))); }
    .see .chip-row { flex-wrap: nowrap; justify-content: flex-start; overflow-x: auto; max-width: calc(100vw - 28px); scrollbar-width: none; }
    .see .chip-row button { flex: none; }
    .side { order: 2; border-left: 0; border-top: 1px solid var(--stroke); flex: none; }
    .side header { position: absolute; top: 0; left: 0; right: 0; padding: 12px 10px 8px 16px; }
    .maker { padding-top: 52px; position: relative; }
    .kinds { padding: 10px 14px 4px; border: 0; }
    .picks { flex: none; display: flex; gap: 10px; overflow-x: auto; padding: 8px 14px 10px; scrollbar-width: none; }
    .pick { flex: none; width: 82px; }
    .costar { padding: 4px 14px; }
    .go { padding: 10px 14px calc(14px + env(safe-area-inset-bottom)); }
  }
  @media (prefers-reduced-motion: reduce) { .thumb { transition: none; } }
</style>

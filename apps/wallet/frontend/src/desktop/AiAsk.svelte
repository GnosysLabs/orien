<script lang="ts">
  import { onMount, tick as settled } from 'svelte';
  import Bot from '@lucide/svelte/icons/bot';
  import { autoGrow } from '../components/autoGrow.ts';
  import Modal, { LEAVE } from '../components/Modal.svelte';
  import { askLines, askTitle, lettersIn, listLine, listTotals, LONGEST, rewordable, sendable } from '../features/settings/ai.ts';
  import { display } from '../preferences.svelte.ts';
  import type { Act, Ask, AskHost } from '../services/ai.ts';

  /**
   * An AI app set to "Ask me" wants to do something (src-tauri/src/ai.rs):
   * what it is, in full, and the person's yes or no. A list of changes is one
   * question: each can be taken out of it, and one yes does the rest. What a
   * post, reply or quote says can be changed right here before it goes out.
   * Questions queue in order. One the native side gave up on goes away by itself.
   *
   * It can come up while the person is typing or clicking elsewhere, so a
   * stray key never says yes: focus is on the dialog, not on a button, Enter
   * does nothing there, and for the first moment a click does nothing. In the
   * words being changed, Enter is a new line and Escape only leaves them.
   */
  let { host, wait = false }: { host: AskHost; /** A password is being typed: the question holds until that is over. */ wait?: boolean } = $props();
  const view = display();
  const { t, tr, format } = view;
  const SETTLE = 450;

  let queue = $state.raw<Ask[]>([]);
  // The last question, kept on screen while it fades.
  let held = $state.raw<Ask>();
  let sending = $state(false);
  let frame = $state<HTMLDivElement>();
  const current = $derived(queue[0]);
  const ask = $derived(current ?? held);
  const leaving = $derived(!queue.length && !!held);
  // What the person took out of the list, by its place there; another question starts whole.
  let taken = $state.raw<{ from: number; out: readonly number[] }>({ from: 0, out: [] });
  const out = $derived(taken.from === ask?.id ? taken.out : []);
  const totals = $derived(listTotals(ask?.acts.filter((_, i) => !out.includes(i)) ?? []));
  // The words the person changed, by their place, and the ones being changed now.
  let changed = $state.raw<{ from: number; words: Readonly<Record<number, string>> }>({ from: 0, words: {} });
  let writing = $state.raw<{ from: number; place: number; before: string }>();
  const reworded = $derived(changed.from === ask?.id ? changed.words : {});
  const writes = $derived(writing && writing.from === ask?.id && !out.includes(writing.place) ? writing.place : -1);
  const says = (act: Act, place: number) => reworded[place] ?? act.text ?? '';
  const stuck = $derived(!!ask?.acts.some((act, i) => rewordable(act) && !out.includes(i) && !sendable(act, says(act, i))));
  let shownAt = 0;
  // Only a question that wasn't up yet: one that comes in behind it changes nothing here.
  $effect(() => { if (current && !wait) shownAt = performance.now(); });

  function drop(gone: (item: Ask) => boolean) {
    const last = queue[0];
    const rest = queue.filter(item => !gone(item));
    if (rest.length === queue.length) return;
    queue = rest;
    if (rest.length || !last) return;
    held = last;
    setTimeout(() => { held = undefined; }, LEAVE);
  }

  onMount(() => {
    let alive = true;
    const pause = (ms: number) => new Promise(done => setTimeout(done, ms));
    void (async () => {
      let after = 0;
      while (alive) {
        const next = await host.next(after).catch(() => undefined);
        if (!alive) break;
        if (next === undefined) await pause(1500);
        else if (next) { after = next.id; queue = [...queue, next]; }
      }
    })();
    const watch = setInterval(async () => {
      if (!queue.length || sending) return;
      const seen = queue;
      const open = await host.open().catch(() => null);
      // Only those that were there before the look: a newer one isn't in its answer.
      if (open && alive) drop(item => seen.includes(item) && !open.includes(item.id));
    }, 1000);
    return () => { alive = false; clearInterval(watch); };
  });

  async function answer(allow: boolean) {
    const asked = queue[0];
    if (!asked || sending || (allow && stuck)) return;
    const words: Record<number, string> = {};
    if (allow) asked.acts.forEach((act, i) => {
      const text = says(act, i).trim();
      if (rewordable(act) && !out.includes(i) && text !== act.text) words[i] = text;
    });
    sending = true;
    try { await host.answer(asked.id, allow, allow ? [...out] : [], words).catch(() => {}); }
    finally { sending = false; drop(item => item.id === asked.id); }
  }
  function tick(place: number, on: boolean) {
    if (ask) taken = { from: ask.id, out: on ? out.filter(other => other !== place) : [...out, place].sort((a, b) => a - b) };
  }
  function reword(place: number, text: string) {
    if (ask) changed = { from: ask.id, words: { ...reworded, [place]: text } };
  }
  const part = (name: string, place: number) => frame?.querySelector<HTMLElement>(`[data-${name}="${place}"]`);
  async function write(act: Act, place: number) {
    if (!ask || sending) return;
    writing = { from: ask.id, place, before: says(act, place) };
    await settled();
    const field = part('words', place) as HTMLTextAreaElement | null | undefined;
    field?.focus();
    field?.setSelectionRange(field.value.length, field.value.length);
  }
  /** Leaves the words. Ones that can't go out go back to what they were. */
  async function written() {
    if (!ask || !writing) return;
    const { place, before } = writing, act = ask.acts[place];
    if (act && !sendable(act, says(act, place))) reword(place, before);
    writing = undefined;
    await settled();
    part('edit', place)?.focus({ preventScroll: true });
  }
  const click = (allow: boolean) => { if (performance.now() - shownAt > SETTLE) void answer(allow); };

  // A dialog of the page may be open underneath, listening for the same keys.
  function keys(event: KeyboardEvent) {
    if (!queue.length || !frame?.contains(document.activeElement)) return;
    // The keys of a word still being put together (Japanese, Chinese, Korean) are the field's own.
    if (event.isComposing) event.stopPropagation();
    else if (event.key === 'Escape' && document.activeElement instanceof HTMLTextAreaElement) {
      event.preventDefault(); event.stopPropagation();
      void written();
    } else if (event.key === 'Escape') {
      event.preventDefault(); event.stopPropagation();
      void answer(false);
    } else if (event.key === 'Tab') {
      event.preventDefault(); event.stopPropagation();
      const stops = [...frame.querySelectorAll<HTMLElement>('input:enabled, textarea:enabled, .ask button:enabled')];
      const at = stops.indexOf(document.activeElement as HTMLElement), step = event.shiftKey ? -1 : 1;
      stops[at < 0 ? (event.shiftKey ? stops.length - 1 : 0) : (at + step + stops.length) % stops.length]?.focus();
    } else if (event.key === 'Enter' && event.repeat && !(document.activeElement instanceof HTMLTextAreaElement)) event.preventDefault();
  }
  // The next question takes the same card: focus leaves the button just pressed.
  $effect(() => { if (current && !wait) frame?.focus({ preventScroll: true }); });
</script>

<svelte:window onkeydowncapture={keys}/>

{#snippet figures(lines: ReturnType<typeof askLines>)}
  {#each lines as line}<div class:strong={line.strong}><dt>{t(line.label)}</dt><dd>{line.value}</dd></div>{/each}
{/snippet}

{#snippet edit(act: Act, place: number)}
  {#if rewordable(act) && !out.includes(place)}
    {@const left = LONGEST - lettersIn(says(act, place).trim())}
    {#if writes === place}
      {#if left <= 100}<small class="left" class:over={left < 0}>{left}</small>{/if}
      <button type="button" class="edit" data-edit={place} disabled={sending || !sendable(act, says(act, place))} onclick={written}>{t('Done')}</button>
    {:else}
      <button type="button" class="edit" data-edit={place} disabled={sending} onclick={() => write(act, place)}>{t('Edit')}</button>
    {/if}
  {/if}
{/snippet}

{#snippet words(act: Act, place: number)}
  {#if act.emoji}<p class="emoji">{act.emoji}</p>{/if}
  {#if writes === place}
    {@const label = t(act.kind === 'reply' ? 'Post your reply' : 'What’s happening?')}
    <textarea rows="1" dir="auto" data-words={place} value={says(act, place)} use:autoGrow={says(act, place)} placeholder={label} aria-label={label}
      disabled={sending} oninput={event => reword(place, event.currentTarget.value)}></textarea>
  {:else if says(act, place)}<p class="selectable" dir="auto">{says(act, place)}</p>{/if}
{/snippet}

{#snippet files(act: Act)}
  {#if act.files?.length}
    <div class="files">
      <!-- A video's own file needs no name: the question is about nothing else. -->
      {#if act.kind !== 'upload_video'}<small>{t('Photos')}</small>{/if}
      {#each act.files as file}<p class="selectable"><bdi>{file}</bdi></p>{/each}
    </div>
  {/if}
{/snippet}

{#if ask && !wait}
  <!-- An app set up by hand may have no name yet: "Another app". -->
  {@const title = askTitle(tr(ask.app), ask.acts, view)}
  {@const [act] = ask.acts}
  {@const many = ask.acts.length > 1}
  {@const kept = ask.acts.length - out.length}
  <Modal {title} close={() => click(false)} busy={sending} bare z={58} size={many ? 'lg' : 'md'} {leaving} bind:frame>
    <div class="ask">
      <header>
        <span class="glyph" aria-hidden="true"><Bot size={18}/></span>
        <div>
          <h2>{title}</h2>
          <p>{t('Nothing happens unless you allow it.')}</p>
        </div>
      </header>
      {#if many}
        <ul>
          {#each ask.acts as act, i}
            {@const line = listLine(act, view)}
            <li class:out={out.includes(i)}>
              <div class="head">
                <label>
                  <input type="checkbox" checked={!out.includes(i)} disabled={sending} onchange={event => tick(i, event.currentTarget.checked)}/>
                  <span class="change">
                    <b>{line.text}</b>
                    {#if line.lines.length}<dl class="along">{@render figures(line.lines)}</dl>{/if}
                  </span>
                </label>
                {@render edit(act, i)}
              </div>
              {#if act.emoji || act.text || act.files?.length}
                <div class="body">{@render words(act, i)}{@render files(act)}</div>
              {/if}
            </li>
          {/each}
        </ul>
        {#if totals.sol || totals.orn}
          <dl class="totals">
            {#if totals.sol}<div class="strong"><dt>{t('You pay at most')}</dt><dd>{totals.sol} SOL</dd></div>{/if}
            {#if totals.orn}<div class="strong"><dt>{t('You sell at most')}</dt><dd>{totals.orn} ORN</dd></div>{/if}
          </dl>
        {/if}
      {:else if act}
        {#if act.emoji || act.text || act.files?.length}
          <div class="words">
            <div class="said">
              <div class="text">{@render words(act, 0)}</div>
              {@render edit(act, 0)}
            </div>
            {@render files(act)}
          </div>
        {/if}
        <dl>{@render figures(askLines(act))}</dl>
      {/if}
      <footer>
        <button type="button" class="no" disabled={sending} onclick={() => click(false)}>{t('Don’t allow')}</button>
        <button type="button" class="yes" disabled={sending || !kept || stuck} onclick={() => click(true)}>
          {!many ? t('Allow') : out.length ? format('Allow {0} of {1}', kept, ask.acts.length) : format('Allow all {0}', kept)}
        </button>
      </footer>
    </div>
  </Modal>
{/if}

<style>
  .ask { display: flex; flex-direction: column; min-height: 0; }
  header { flex: none; display: flex; gap: 14px; align-items: flex-start; padding: 24px 24px 20px; }
  .glyph { flex: none; display: grid; place-items: center; width: 34px; height: 34px; margin-top: 1px;
    border: 1px solid var(--divider); border-radius: 9px; color: var(--quiet); }
  h2 { font-size: 16.5px; line-height: 1.3; font-weight: 640; letter-spacing: -.02em; overflow-wrap: anywhere; text-wrap: balance; }
  header p { margin-top: 4px; color: var(--dim); font-size: 13px; line-height: 1.5; }
  /* Edge-to-edge hairlines between bands; text keeps its padding. */
  dl { flex: none; }
  dl div { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: baseline; gap: 2px 20px; padding: 13px 24px; border-top: 1px solid var(--divider); }
  dt { color: var(--dim); font-size: 13px; }
  dd { margin-left: auto; text-align: right; font-size: 14.5px; font-weight: 520; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .strong dd { font-size: 17px; font-weight: 640; letter-spacing: -.01em; }
  .words { flex: 0 1 auto; min-height: 0; overflow-y: auto; display: grid; gap: 14px; padding: 17px 24px; border-top: 1px solid var(--divider); }
  .said { display: flex; align-items: baseline; gap: 14px; }
  .text { flex: 1; min-width: 0; }
  .text p, .text textarea { font-size: 14.5px; line-height: 1.55; white-space: pre-wrap; overflow-wrap: anywhere; }
  /* The words stay where they are while they are changed, on a line of their own. */
  textarea { display: block; width: 100%; min-height: 0; margin: 0; padding: 0 0 4px; border: 0; border-bottom: 1px solid var(--dim); border-radius: 0; background: none;
    color: var(--ink); font-family: inherit; letter-spacing: inherit; resize: none; overflow: hidden; outline: none; }
  textarea:focus { border-color: var(--ink); }
  textarea::placeholder { color: var(--dim); }
  .edit { flex: none; margin: -4px -8px; padding: 4px 8px; border-radius: 6px; color: var(--quiet); font-size: 12.5px; line-height: 1.4; }
  .edit:enabled:hover, .edit:focus-visible { color: var(--ink); }
  .edit:disabled { color: var(--dim); }
  .left { flex: none; color: var(--dim); font-size: 12.5px; font-variant-numeric: tabular-nums; }
  .left.over { color: var(--danger, #e5675d); }
  .files { display: grid; gap: 3px; }
  .files small { color: var(--dim); font-size: 12.5px; }
  .files p { font-size: 12.5px; line-height: 1.5; overflow-wrap: anywhere; }
  .words .emoji { font-size: 38px; line-height: 1.2; text-align: center; }
  /* The changes scroll between the question and the answer. */
  ul { flex: 0 1 auto; min-height: 0; overflow-y: auto; margin: 0; padding: 0; list-style: none; border-top: 1px solid var(--divider); }
  li + li { border-top: 1px solid var(--divider); }
  li:has(label:hover) { background: var(--surface); }
  .head { display: flex; align-items: baseline; gap: 14px; padding-right: 24px; }
  label { flex: 1; min-width: 0; display: flex; gap: 14px; align-items: flex-start; padding: 13px 0 13px 24px; cursor: pointer; }
  .body { display: grid; gap: 8px; margin-top: -8px; padding: 0 24px 13px 56px; }
  .body p, .body textarea { font-size: 13.5px; line-height: 1.5; white-space: pre-wrap; overflow-wrap: anywhere; }
  .body .files p { font-size: 12.5px; }
  .body .emoji { font-size: 22px; line-height: 1.2; }
  input { flex: none; appearance: none; -webkit-appearance: none; display: grid; place-items: center; width: 18px; height: 18px; margin: 1px 0 0; padding: 0;
    border: 1.5px solid var(--dim); border-radius: 5px; background: none; cursor: pointer; }
  input:checked { border-color: var(--ink); background: var(--ink); }
  input:checked::after { content: ''; width: 5px; height: 9px; margin-top: -2px; border: solid var(--background); border-width: 0 2px 2px 0; transform: rotate(45deg); }
  input:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .change { flex: 1; min-width: 0; display: grid; gap: 5px; }
  .change b { font-size: 14px; line-height: 1.4; font-weight: 560; overflow-wrap: anywhere; }
  .along { display: flex; flex-wrap: wrap; gap: 3px 18px; }
  .along div { gap: 6px; justify-content: flex-start; padding: 0; border: 0; }
  .along dt { font-size: 12.5px; }
  .along dd, .along .strong dd { margin: 0; text-align: left; font-size: 12.5px; font-weight: 520; letter-spacing: 0; }
  .out .change, .out .body { opacity: .45; }
  .out b { text-decoration: line-through; }
  footer { flex: none; display: grid; grid-template-columns: 1fr 1fr; border-top: 1px solid var(--divider); }
  footer button { min-height: 50px; padding: 10px 14px; font-size: 14px; }
  .no { color: var(--quiet); border-right: 1px solid var(--divider); }
  .yes { font-weight: 600; font-variant-numeric: tabular-nums; }
  .yes:disabled { color: var(--dim); }
  footer button:enabled:hover, footer button:focus-visible { background: var(--surface); }
  .no:enabled:hover, .no:focus-visible { color: var(--ink); }
  .yes:enabled:hover, .yes:focus-visible { color: var(--accent); }
</style>

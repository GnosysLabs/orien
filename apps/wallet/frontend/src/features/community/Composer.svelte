<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import Chart from '@lucide/svelte/icons/chart-no-axes-column';
  import Image from '@lucide/svelte/icons/image';
  import X from '@lucide/svelte/icons/x';
  import { display } from '../../preferences.svelte.ts';
  import { offers, ready, type Face } from '../../services/community.ts';
  import { feed } from './feed.svelte.ts';
  import { lift, popup } from '../../components/popup.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import Name from '../looks/Name.svelte';
  import Quote from './Quote.svelte';
  import GifImage from './GifImage.svelte';

  let { parent, reply, name, to, mention }: { parent?: number; reply?: number; name?: string; to?: number; mention?: string } = $props();
  const f = feed();
  const { t, tr } = display();
  const key = untrack(() => parent ? parent + (reply ? ':' + reply + (to ? ':' + to : '') : '') : 'main');
  const draft = f.draft(key);
  const available = $derived(!draft.gif && !draft.poll && !draft.photos.length);
  const count = $derived(Array.from(draft.body).length);
  const placeholder = $derived(reply ? t('Replying to') + ' ' + name : t(parent ? 'Post your reply' : draft.poll ? 'Ask a question' : 'What’s happening?'));
  let text = $state() as HTMLTextAreaElement;
  let files: HTMLInputElement;
  let suggestions = $state<Face[]>([]);
  let list = $state<HTMLElement>();
  let near: Face[] | undefined;
  let selected = $state(0);
  let reading = $state(false);
  let seq = 0;
  let timer: ReturnType<typeof setTimeout>;

  onMount(() => {
    if (mention && !draft.body) draft.body = '@' + mention + ' ';
    if (reply) { text.focus(); text.setSelectionRange(text.value.length, text.value.length); }
  });
  onDestroy(() => { ++seq; clearTimeout(timer); });
  $effect(() => {
    const body = draft.body;
    text.style.height = 'auto';
    if (body) text.style.height = text.scrollHeight + 'px';
  });

  function at() { return /(?:^|\s)@([A-Za-z0-9_]{0,20})$/.exec(text.value.slice(0, text.selectionStart))?.[1]; }
  function clear() { ++seq; clearTimeout(timer); suggestions = []; near = undefined; }
  // As in the group chat, the list opens on the @ itself: those in the conversation
  // at once, then whom the Market finds. Whoever is chosen stays chosen.
  function suggest() {
    const term = at();
    if (term == null) { clear(); return; }
    const token = ++seq;
    clearTimeout(timer);
    near ??= f.near(parent, to ?? reply);
    const people = near;
    const you = f.you?.name;
    selected = 0;
    suggestions = offers(term, people, [], you);
    timer = setTimeout(async () => {
      try {
        const found = await f.call({ kind: 'members', term });
        if (token !== seq || term !== at()) return;
        const chosen = suggestions[selected]?.name;
        suggestions = offers(term, people, found.members, you);
        selected = Math.max(0, suggestions.findIndex(p => p.name === chosen));
        await tick();
        reveal();
      } catch { /* Those on screen are still offered, and a name can be typed by hand. */ }
    }, 150);
  }
  function reveal() { list?.querySelector('.highlight')?.scrollIntoView({ block: 'nearest' }); }
  function insert(person: Face) {
    const word = at();
    if (word == null) return;
    const end = text.selectionStart;
    const prefix = text.value.slice(0, end - word.length) + person.name + ' ';
    draft.body = prefix + text.value.slice(end).replace(/^ /, '');
    clear();
    void tick().then(() => { text.focus(); text.setSelectionRange(prefix.length, prefix.length); });
  }
  function keys(event: KeyboardEvent) {
    if (!suggestions.length || event.isComposing) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      selected = (selected + (event.key === 'ArrowDown' ? 1 : -1) + suggestions.length) % suggestions.length;
      void tick().then(reveal);
    } else if ((event.key === 'Enter' && !event.shiftKey) || event.key === 'Tab') insert(suggestions[selected]!);
    else if (event.key === 'Escape') clear();
    else return;
    event.preventDefault();
  }

  async function attach() {
    const picked = Array.from(files.files ?? []);
    files.value = '';
    draft.error = '';
    reading = true;
    try {
      for (const file of picked.slice(0, 4 - draft.photos.length)) {
        if (file.size > 8 * 1024 * 1024 || !['image/jpeg','image/png','image/webp','image/gif'].includes(file.type)) {
          draft.error = 'Choose a JPEG, PNG, WebP or GIF picture under 8 MB.';
          continue;
        }
        const data = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result));
          reader.onerror = reject;
          reader.readAsDataURL(file);
        });
        draft.photos.push({ data });
      }
    } catch { draft.error = 'Couldn’t read that picture.'; }
    finally { reading = false; }
  }
</script>

<div class="compose" class:reply={!!parent}>
  {#if f.you}<Avatar name={f.you.name} id={f.you.id} file={f.you.picture} look={lookOf(f.you)} load={f.picture} size={parent ? 26 : 34}/>{/if}
  <fieldset class="grow" disabled={draft.sending || reading}>
    <textarea rows="1" bind:this={text} bind:value={draft.body} {placeholder} aria-label={placeholder}
      oninput={suggest} onclick={suggest} onkeydown={keys} onblur={clear}></textarea>
    {#if suggestions.length}
      <!-- Outside the feed, so neither the next post nor the feed's edge covers it. -->
      <div bind:this={list} class="dropdown people" role="listbox" aria-label={t('Mention')} use:lift use:popup={{ trigger: text, close: clear }}>
        {#each suggestions as person, i (person.name)}
          <button role="option" aria-selected={selected === i} class:highlight={selected === i} onpointerdown={e => e.preventDefault()} onclick={() => insert(person)}>
            <Avatar name={person.name} file={person.picture} look={lookOf(person)} size={24} load={f.picture}/><span class="who"><Name name={person.name} look={lookOf(person)} sign={13}/></span>
          </button>
        {/each}
      </div>
    {/if}
    {#if draft.quote}
      <div class="quoted">
        <Quote post={draft.quote} picture={f.picture} text={f.text(draft.quote)}/>
        <button class="icon" aria-label="Remove quote" onclick={() => draft.quote = undefined}><X size={14}/></button>
      </div>
    {/if}
    {#if draft.photos.length || draft.gif}
      {@const single = draft.photos.length === 1 || !draft.photos.length}
      <div class="photos" class:single style:--ratio={!single ? undefined : draft.gif ? draft.gif.width / draft.gif.height : draft.photos[0]!.ratio}>
        {#each draft.photos as photo, i}
          <div><img src={photo.data} alt="Attachment" onload={e => { const img = e.currentTarget as HTMLImageElement; photo.ratio = img.naturalWidth / img.naturalHeight || undefined; }}/>
            <button class="icon" aria-label="Remove photo" onclick={() => draft.photos.splice(i, 1)}><X size={15}/></button>
          </div>
        {/each}
        {#if draft.gif}
          <div><GifImage url={draft.gif.preview} width={draft.gif.width} height={draft.gif.height}/>
            <button class="icon" aria-label="Remove GIF" onclick={() => draft.gif = undefined}><X size={15}/></button>
          </div>
        {/if}
      </div>
    {:else if draft.poll}
      <div class="poll">
        <div class="line"><h3 class="grow">{t('Poll')}</h3>
          <button class="icon" aria-label="Remove poll" onclick={() => draft.poll = undefined}><X size={14}/></button>
        </div>
        {#each draft.poll.options as _, i}
          <input class="field" bind:value={draft.poll.options[i]} maxlength="25" placeholder={'Choice ' + (i+1) + (i >= 2 ? ' (optional)' : '')}/>
        {/each}
        {#if draft.poll.options.length < 4}<button class="link" onclick={() => draft.poll?.options.push('')}>+ {t('Add a choice')}</button>{/if}
        <div class="line wrap"><span class="muted">{t('Poll length')}</span>
          {#each [24,72,168] as hours}
            <button class="action tiny" aria-pressed={draft.poll.hours === hours} onclick={() => { if (draft.poll) draft.poll.hours = hours; }}>
              {hours / 24} {hours === 24 ? 'day' : 'days'}
            </button>
          {/each}
        </div>
      </div>
    {/if}
    {#if draft.error}<p class="muted" role="alert">{tr(draft.error)}</p>{/if}
    <div class="tools line wrap">
      <input hidden multiple bind:this={files} type="file" accept="image/jpeg,image/png,image/webp,image/gif" onchange={attach}/>
      <button class="icon" aria-label={t('Add photos')} title={t('Add photos')} disabled={!!draft.gif || !!draft.poll || draft.photos.length >= 4}
        onclick={() => files.click()}><Image size={16}/></button>
      <button class="icon" aria-label={t('Add a GIF')} title={t('Add a GIF')} disabled={!available}
        onclick={() => f.dialog = { kind: 'gif', draft }}><strong>GIF</strong></button>
      {#if !parent}
        <button class="icon" aria-label={t('Make a meme')} title={t('Make a meme')} disabled={!available}
          onclick={() => { if (f.verify()) f.dialog = { kind: 'meme' }; }}><strong>Meme</strong></button>
      {/if}
      {#if !parent}
        <button class="icon" aria-label={t('Poll')} title={t('Poll')} disabled={!available}
          onclick={() => { draft.poll = { hours: 24, options: ['',''] }; text.focus(); }}><Chart size={17}/></button>
      {/if}
      <small class="grow" class:over={count > f.max}>{count ? f.max - count : ''}</small>
      {#if reply && parent}
        <button class="icon" onclick={() => { delete f.memory.drafts[key]; f.replies[parent!]!.answer = undefined; }}>{t('Cancel')}</button>
      {/if}
      <button class="action primary" disabled={count > f.max || !ready(draft, f.max)} onclick={() => f.submit(key, parent, reply)}>
        {t(draft.sending ? 'Posting' : parent ? 'Reply' : 'Post')}
      </button>
    </div>
  </fieldset>
</div>

<style>
  .compose { display: flex; gap: 12px; margin-inline: calc(var(--gutter, 0px) * -1); padding: 19px var(--gutter, 0px); border-bottom: 1px solid var(--stroke); }
  .compose.reply { border: 0; margin-inline: 0; padding: 14px 0 0; }
  fieldset { padding: 0; border: none; margin: 0; position: relative; }
  textarea { display: block; margin: 0; resize: none; border: none; background: transparent; color: var(--ink); width: 100%;
    max-height: 240px; padding: 6px 0; font: inherit; line-height: 1.5; outline: none; }
  textarea::placeholder { color: var(--dim); }
  .tools { gap: 4px; margin-top: 9px; }
  .reply textarea { font-size: 13px; padding: 3px 0; }
  .reply .tools { margin-top: 5px; }
  strong { font-size: 11px; }
  small { text-align: right; margin-right: 8px; }
  .over { color: #e58178; }
  .people { width: 250px; }
  .people button { gap: 9px; }
  /* Holds a glowing name, whose room to glow would else change the row's own padding. */
  .who { min-width: 0; }
  .poll { display: grid; justify-items: start; gap: 8px; margin: 8px 0 16px; font-size: 13px; }
  .poll .line { width: 100%; }
  .poll .action[aria-pressed=true] { background: var(--selected); color: var(--accent); }
  .quoted { position: relative; --tall: 300px; }
  .quoted .icon { position: absolute; right: 3px; top: 3px; }
  /* iPhone: the tool glyphs line up with the text, and Post is a compact pill. */
  :global(.phone) .compose:not(.reply) { padding-block: 14px 10px; }
  :global(.phone) .tools { gap: 0; margin: 4px 0 0 -14px; flex-wrap: nowrap; }
  :global(.phone) .tools .primary { min-height: 34px; padding: 0 18px; border-radius: 99px; font-size: .9375rem; font-weight: 600; }
  :global(.phone) .reply .tools .primary { min-height: 32px; padding: 0 14px; }
  :global(.phone) small { margin-right: 10px; }
  :global(.phone) .poll .action { min-height: 34px; padding: 0 12px; border-radius: 99px; }
  :global(.phone) .poll .field { min-height: 44px; }
</style>

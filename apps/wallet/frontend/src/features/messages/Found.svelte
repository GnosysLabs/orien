<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { messageText, type Chat, type Message, type Messenger, type Person, type Thread } from '../../services/messages.ts';
  import { excerpt, foundText, PastSearch, searchWords } from './search.ts';
  import UserLabel from './UserLabel.svelte';

  // What a search in a chat found, newest first, over the chat itself: the
  // loaded messages at once, then the rest of its history as it comes.
  let { term, chat, viewer, page, client, picture, author, writer, translated, spoken, lang, going, go, count = $bindable() }: {
    term: string; chat: Chat; viewer: number | null; page: Thread; client: Messenger; picture: Messenger['picture'];
    /** The name a message is found by, and who to draw beside it. */
    author: (message: Message) => string; writer: (message: Message) => Pick<Person, 'name' | 'picture' | 'bot' | 'look' | 'pet'> & { id?: number };
    translated: (id: number) => string | null | undefined; spoken?: (post: number) => string | null | undefined;
    /** The language messages are translated into, if they are. */
    lang?: string;
    /** The message being gone to. */
    going?: number; go: (id: number) => void;
    count?: string;
  } = $props();
  const { t, settings } = display();
  let past = $state.raw<Message[]>([]);
  let more = $state(false);
  let looking = $state(false);
  let failed = $state(false);
  let chosen = $state(0);
  let list = $state<HTMLDivElement>();
  let next: number | undefined;
  let turn = 0;
  const history = untrack(() => new PastSearch(client, viewer, chat, page));
  const words = $derived(searchWords(term));
  const asked = $derived(words.join(' '));
  const date = $derived(new Intl.DateTimeFormat(settings.language, { month: 'short', day: 'numeric' }));
  const year = $derived(new Intl.DateTimeFormat(settings.language, { month: 'short', day: 'numeric', year: 'numeric' }));
  const clock = $derived(new Intl.DateTimeFormat(settings.language, { hour: 'numeric', minute: '2-digit' }));

  // The Market's copy of a translation stands in until the chat has its own.
  const textOf = (m: Message, looked: string[], kept: Message | undefined = m) => foundText(m, looked, author(m), messageText(m, t),
    [translated(m.id) ?? (kept?.edited === m.edited ? kept?.translated : undefined), ...(m.post && !m.post.gone ? [m.post.body, spoken?.(m.post.id) ?? kept?.post_translated] : [])]);
  const results = $derived.by(() => {
    const found = new Map<number, { message: Message; text: string }>();
    for (const message of past) found.set(message.id, { message, text: textOf(message, words) ?? messageText(message, t) });
    // The loaded ones are the freshest, and have their translations.
    for (const message of page.messages) {
      const text = textOf(message, words, found.get(message.id)?.message);
      if (text !== undefined) found.set(message.id, { message, text });
      else found.delete(message.id);
    }
    return [...found.values()].sort((a, b) => b.message.id - a.message.id);
  });
  $effect(() => { count = results.length + (more ? '+' : ''); });

  function when(seconds: number) {
    const at = new Date(seconds * 1000), now = new Date();
    return at.toDateString() === now.toDateString() ? clock.format(at) : (at.getFullYear() === now.getFullYear() ? date : year).format(at) + ' · ' + clock.format(at);
  }

  async function look() {
    const id = ++turn, looked = words;
    looking = true;
    failed = false;
    try {
      const at = await history.run(asked, m => textOf(m, looked) !== undefined, () => id === turn, found => {
        const known = new Set(past.map(m => m.id));
        past = [...past, ...found.messages.filter(m => !known.has(m.id))];
        more = found.more;
      }, next, lang);
      if (id === turn) next = at;
    } catch { if (id === turn) failed = true; }
    finally { if (id === turn) looking = false; }
  }
  $effect(() => {
    void asked;
    void lang;
    return untrack(() => {
      ++turn;
      past = [];
      more = failed = false;
      next = undefined;
      chosen = 0;
      list?.scrollTo(0, 0);
      looking = !!asked;
      const timer = asked ? setTimeout(look, 250) : undefined;
      return () => { ++turn; clearTimeout(timer); };
    });
  });
  function scrolled() {
    if (list && more && !looking && !failed && list.scrollHeight - list.scrollTop - list.clientHeight < 400) void look();
  }

  /** The arrows pick a result and Enter goes to it, from the search box. */
  export function key(event: KeyboardEvent) {
    if (event.isComposing || !results.length) return;
    if (event.key === 'Enter') go(results[Math.min(chosen, results.length - 1)]!.message.id);
    else if (event.key === 'ArrowDown') chosen = Math.min(chosen + 1, results.length - 1);
    else if (event.key === 'ArrowUp') chosen = Math.max(chosen - 1, 0);
    else return;
    event.preventDefault();
    void tick().then(() => list?.querySelector('[data-chosen]')?.scrollIntoView({ block: 'nearest' }));
  }
</script>

<div class="found" bind:this={list} onscroll={scrolled} aria-busy={looking}>
  {#each results as { message, text }, i (message.id)}
    <button class="result" class:chosen={i === chosen} data-chosen={i === chosen ? '' : undefined} disabled={going !== undefined} aria-busy={going === message.id}
      onclick={() => { chosen = i; go(message.id); }}>
      <span class="by"><UserLabel person={writer(message)} load={picture} size={22}/><time datetime={new Date(message.created * 1000).toISOString()}>{going === message.id ? t('Loading…') : when(message.created)}</time></span>
      <span class="text" dir="auto">{#each excerpt(text, words) as piece, n}{#if n % 2}<mark>{piece}</mark>{:else}{piece}{/if}{/each}</span>
    </button>
  {/each}
  {#if looking}<p role="status">{t('Loading…')}</p>
  {:else if failed}<p role="alert">{t('Not available')} <button class="action" onclick={look}>{t('Try again')}</button></p>
  {:else}
    {#if !results.length}<p role="status">{t('No results')}</p>{/if}
    {#if more}<p><button class="action" onclick={look}>{t('Search older messages')}</button></p>{/if}
  {/if}
</div>

<style>
  .found { position: absolute; inset: 0; z-index: 4; overflow: auto; background: var(--background); padding: 6px clamp(10px, 1.6vw, 34px) 12px; }
  .result { display: block; width: 100%; padding: 10px 12px; border-radius: 9px; text-align: left; color: var(--ink); }
  .result:hover, .chosen { background: var(--selected); }
  .result:disabled { opacity: 1; cursor: default; }
  .by { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: calc(12.5px * var(--chat-text, 1)); font-weight: 550; }
  .by :global(.user) { min-width: 0; }
  time { flex: none; font-weight: 400; font-size: calc(11.5px * var(--chat-text, 1)); color: var(--dim); font-variant-numeric: tabular-nums; }
  .text { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; margin: 4px 0 0 27px; overflow-wrap: anywhere;
    font-size: calc(13.5px * var(--chat-text, 1)); line-height: 1.45; color: var(--quiet); }
  mark { background: color-mix(in oklab, var(--accent) 28%, transparent); color: var(--ink); border-radius: 3px; }
  p { margin: 18px 0; text-align: center; font-size: calc(12.5px * var(--chat-text, 1)); color: var(--dim); }
  :global(.phone) .found { padding: 4px 4px 12px; }
  :global(.phone) .result { min-height: 56px; }
</style>

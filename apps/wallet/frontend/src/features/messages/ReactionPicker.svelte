<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import Clock from '@lucide/svelte/icons/clock';
  import Search from '@lucide/svelte/icons/search';
  import { emojiPicker, sections } from '../../components/emoji.ts';
  import { popup } from '../../components/popup.ts';
  import { display } from '../../preferences.svelte.ts';

  let { trigger, quick, close, react }: {
    trigger: HTMLButtonElement; quick?: string[]; close: () => void; react: (emoji: string) => void;
  } = $props();
  const { t } = display();
  const icons: Record<string, string> = {
    people: '😀', nature: '🐻', foods: '🍔', activity: '⚽', places: '✈️', objects: '💡', symbols: '❤️', flags: '🏳️',
  };
  const { groups, search, remember } = untrack(() => emojiPicker(quick?.length ? quick : ['⛏️', '🔥', '❤️', '👏', '😂']));
  let input: HTMLInputElement;
  let grid: HTMLDivElement;
  let query = $state('');
  let current = $state(0);
  const shown = $derived(search(query));

  // Open above when possible. Keep incoming reactions on the chat side
  // of the divider even when the smiley is close to the sender's avatar.
  function position(card: HTMLElement, button: HTMLButtonElement) {
    const rect = button.getBoundingClientRect();
    const view = window.visualViewport;
    const edge = 12;
    const top = (view?.offsetTop ?? 0) + edge;
    const left = (view?.offsetLeft ?? 0) + edge;
    const bottom = top + (view?.height ?? innerHeight) - 2 * edge;
    const right = left + (view?.width ?? innerWidth) - 2 * edge;
    const width = Math.min(352, right - left);
    const above = rect.top - 6 - top;
    const below = bottom - rect.bottom - 6;
    const up = above >= 420 || above >= below;
    const height = Math.min(420, bottom - top, Math.max(200, above, below));
    const y = up ? rect.top - 6 - height : rect.bottom + 6;
    card.style.width = width + 'px';
    card.style.height = height + 'px';
    card.style.top = Math.max(top, Math.min(y, bottom - height)) + 'px';
    const incoming = button.closest('article:not(.own)');
    const x = Math.max(incoming?.getBoundingClientRect().left ?? left, rect.right - width);
    card.style.left = Math.max(left, Math.min(x, right - width)) + 'px';
  }

  onMount(() => {
    if (matchMedia('(hover: hover)').matches) input.focus({ preventScroll: true });
  });
  function scroll() {
    if (query.trim()) return;
    let index = 0;
    for (const section of grid.children) {
      if (!(section instanceof HTMLElement) || section.offsetTop > grid.scrollTop + 4) break;
      index++;
    }
    current = Math.max(0, index - 1);
  }
  async function jump(index: number) {
    query = '';
    await tick();
    const section = grid.children[index];
    if (section instanceof HTMLElement) grid.scrollTop = section.offsetTop;
    current = index;
  }
  function pick(emoji: string) {
    remember(emoji);
    close();
    react(emoji);
  }
</script>

<div class="picker" role="dialog" aria-live="off" aria-label={t('Choose a reaction')} use:popup={{ trigger, close, position }}>
  <div class="tabs">
    {#each groups as [id], i}
      {@const label = t(sections[id]!)}
      <button title={label} aria-label={label} aria-pressed={!query.trim() && current === i} onclick={() => jump(i)}>
        {#if i === 0}<Clock size={16}/>{:else}{icons[id]}{/if}
      </button>
    {/each}
  </div>
  <label class="search">
    <Search size={16}/>
    <input bind:this={input} bind:value={query} placeholder={t('Find an emoji')} aria-label={t('Find an emoji')}
      autocomplete="off" autocapitalize="none" spellcheck="false" maxlength="100"
      oninput={() => { grid.scrollTop = 0; current = 0; }}
      onkeydown={e => {
        if (e.key === 'ArrowDown' || (e.key === 'Enter' && !e.isComposing)) {
          e.preventDefault();
          grid.querySelector('button')?.focus();
        }
      }}/>
  </label>
  <div class="grid" bind:this={grid} onscroll={scroll}>
    {#each shown as [id, list] (id)}
      {#if list.length}
        <section>
          {#if sections[id]}<h3>{t(sections[id])}</h3>{/if}
          <div class="cells">
            {#each list as [emoji, name]}
              <button title={name} aria-label={name} onclick={() => pick(emoji)}>{emoji}</button>
            {/each}
          </div>
        </section>
      {:else}
        <p role="status">{t('No emoji found')}</p>
      {/if}
    {/each}
  </div>
</div>

<style>
  .picker { position: fixed; z-index: 63; display: flex; flex-direction: column; padding: 10px 10px 0;
    border-radius: 18px; background: var(--surface); border: 1px solid var(--stroke); box-shadow: 0 18px 48px #0006; }
  @media (prefers-reduced-motion: no-preference) {
    .picker { animation: appear .15s ease; }
  }
  @keyframes appear { from { opacity: 0; transform: translateY(4px); } }
  .tabs { display: flex; gap: 2px; padding-bottom: 8px; border-bottom: 1px solid var(--stroke); }
  button { display: grid; place-items: center; border-radius: 8px; min-width: 0; }
  .tabs button { flex: 1; height: 32px; font-size: 17px; color: var(--quiet); filter: grayscale(1); opacity: .7; }
  .tabs button:is([aria-pressed=true], :hover, :focus-visible) { filter: none; opacity: 1; }
  button[aria-pressed=true], button:focus-visible, .cells button:hover { background: var(--selected); }
  .search { display: flex; align-items: center; gap: 8px; padding: 0 10px; flex: none; height: 38px; margin-top: 8px;
    font-size: 13px; color: var(--dim); border-radius: 10px; background: var(--panel); border: 1px solid var(--stroke); }
  input { flex: 1; min-width: 0; color: var(--ink); }
  input::placeholder { color: var(--dim); }
  .grid { position: relative; flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; margin-top: 8px;
    scroll-padding-top: 36px; }
  h3 { position: sticky; top: 0; z-index: 1; background: var(--surface); color: var(--dim); font-size: 11.5px;
    font-weight: 700; letter-spacing: .05em; text-transform: uppercase; padding: 12px 4px 6px; }
  .cells { display: grid; grid-template-columns: repeat(9, minmax(0, 1fr)); gap: 1px; padding-bottom: 6px; }
  .cells button { width: 100%; aspect-ratio: 1; font-size: 23px; line-height: 1; }
  p { display: grid; place-items: center; height: 100%; font-size: 13px; color: var(--dim); }
</style>

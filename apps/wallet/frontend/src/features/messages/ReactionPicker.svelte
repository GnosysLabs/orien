<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import Clock from '@lucide/svelte/icons/clock';
  import Search from '@lucide/svelte/icons/search';
  import EmojiGrid from '../../components/EmojiGrid.svelte';
  import { emojiPicker, sections } from '../../components/emoji.ts';
  import { lift, popup } from '../../components/popup.ts';
  import { display } from '../../preferences.svelte.ts';
  import SuperSwitch from './SuperSwitch.svelte';

  let { trigger, quick, close, react, supers = false }: {
    trigger: HTMLButtonElement; quick?: string[]; close: () => void;
    /** `boost`: the Super switch was on, so it goes out as a super reaction. */
    react: (emoji: string, boost: boolean) => void;
    /** Offer the Super switch. */
    supers?: boolean;
  } = $props();
  // Off each time the picker opens: a super reaction spends Rays.
  let boost = $state(false);
  const { t } = display();
  const icons: Record<string, string> = {
    people: '😀', nature: '🐻', foods: '🍔', activity: '⚽', places: '✈️', objects: '💡', symbols: '❤️', flags: '🏳️',
  };
  const { groups, search, remember } = untrack(() => emojiPicker(quick?.length ? quick : ['⛏️', '🔥', '❤️', '👏', '😂']));
  let input: HTMLInputElement;
  let grid: EmojiGrid;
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
    const height = Math.min(supers ? 460 : 420, bottom - top, Math.max(200, above, below));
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
  async function jump(index: number) {
    query = '';
    await tick();
    grid.jump(index);
  }
  function pick(emoji: string) {
    remember(emoji);
    close();
    react(emoji, supers && boost);
  }
</script>

<div class="picker" class:boost={supers && boost} role="dialog" aria-live="off" aria-label={t('Choose a reaction')} use:lift use:popup={{ trigger, close, position }}>
  {#if supers}<div class="super"><SuperSwitch bind:on={boost}/></div>{/if}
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
      oninput={() => grid.jump(0)}
      onkeydown={e => {
        if (e.key === 'ArrowDown' || (e.key === 'Enter' && !e.isComposing)) {
          e.preventDefault();
          grid.focusFirst();
        }
      }}/>
  </label>
  <EmojiGrid bind:this={grid} bind:current {shown} {pick}/>
</div>

<style>
  .picker { position: fixed; z-index: 63; display: flex; flex-direction: column; padding: 10px 10px 0;
    border-radius: 18px; background: var(--surface); border: 1px solid var(--stroke); box-shadow: 0 18px 48px #0006; }
  @media (prefers-reduced-motion: no-preference) {
    .picker { animation: appear .15s ease; }
  }
  @keyframes appear { from { opacity: 0; transform: translateY(4px); } }
  .tabs { display: flex; gap: 2px; padding-bottom: 8px; border-bottom: 1px solid var(--stroke); }
  /* The Super switch is a band across the top, under the picker's rounded edge. */
  .super { display: contents; --gutter: 10px; }
  .super :global(.super-switch) { margin-top: -10px; margin-bottom: 8px; border-radius: 17px 17px 0 0; }
  /* While Super is on, the emoji you'd pick glow with the prism. */
  .boost :global(.grid button:is(:hover, :focus-visible)) { background: linear-gradient(135deg, #f4b6d466, #b8c7ff66, #a6ead666); }
  button { display: grid; place-items: center; border-radius: 8px; min-width: 0; }
  .tabs button { flex: 1; height: 32px; font-size: 17px; color: var(--quiet); filter: grayscale(1); opacity: .7; }
  .tabs button:is([aria-pressed=true], :hover, :focus-visible) { filter: none; opacity: 1; }
  button[aria-pressed=true], button:focus-visible { background: var(--selected); }
  .search { display: flex; align-items: center; gap: 8px; padding: 0 10px; flex: none; height: 38px; margin-top: 8px;
    font-size: 13px; color: var(--dim); border-radius: 10px; background: var(--panel); border: 1px solid var(--stroke); }
  input { flex: 1; min-width: 0; color: var(--ink); }
  input::placeholder { color: var(--dim); }
</style>

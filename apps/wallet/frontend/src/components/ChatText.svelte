<script lang="ts">
  // How large the words in chats are: four letters, each as large as it makes them.
  import { chatSizes, display, type ChatSize } from '../preferences.svelte.ts';
  const { settings, t } = display();
  let row = $state<HTMLDivElement>();

  function pick(size: ChatSize, focus = false) {
    settings.chatText = size;
    if (focus) row?.querySelectorAll('button')[chatSizes.indexOf(size)]?.focus();
  }
  function keyboard(event: KeyboardEvent) {
    const step = event.key === 'ArrowRight' || event.key === 'ArrowUp' ? 1 : event.key === 'ArrowLeft' || event.key === 'ArrowDown' ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    const at = chatSizes.indexOf(settings.chatText) + step;
    pick(chatSizes[Math.max(0, Math.min(chatSizes.length - 1, at))]!, true);
  }
</script>

<div bind:this={row} role="radiogroup" tabindex="-1" aria-label={t('Chat text size')} onkeydown={keyboard}>
  {#each chatSizes as size (size)}
    {@const label = Math.round(size * 100) + '%'}
    <button type="button" role="radio" aria-checked={settings.chatText === size} aria-label={label} title={label}
      tabindex={settings.chatText === size ? 0 : -1} style:font-size={14 * size + 'px'} onclick={() => pick(size)}>A</button>
  {/each}
</div>

<style>
  div { display: grid; grid-template-columns: repeat(4, minmax(44px, 1fr)); gap: 2px; min-width: 0; }
  button { display: grid; place-items: center; height: 38px; border-radius: 8px; color: var(--dim); font-weight: 560; line-height: 1; }
  button:hover { color: var(--ink); background: var(--surface); }
  button[aria-checked=true] { color: var(--ink); background: var(--selected); box-shadow: inset 0 0 0 1px var(--accent); }
</style>

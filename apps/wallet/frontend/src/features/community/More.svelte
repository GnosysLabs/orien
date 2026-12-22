<script lang="ts">
  // … opens a small menu floating by the button, like + in chats; picking a row
  // goes straight to that step instead of a dialog that only lists the rows.
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import Flag from '@lucide/svelte/icons/flag';
  import Ban from '@lucide/svelte/icons/ban';
  import { lift, popup } from '../../components/popup.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Person } from '../../services/community.ts';
  import { feed } from './feed.svelte.ts';

  /** `round`: among a page's buttons. Otherwise over a small card's banner. */
  let { person, round = false }: { person: Person; round?: boolean } = $props();
  const f = feed();
  const { t } = display();
  let menu = $state(false);
  let trigger = $state<HTMLButtonElement>();
  function moderate(action: 'report' | 'block') {
    menu = false;
    if (f.verify(false)) f.dialog = { kind:'moderate', person, action };
  }
</script>

<button bind:this={trigger} class="icon" class:corner={!round} class:round class:open={menu} aria-label={t('More')} title={t('More')}
  aria-haspopup="menu" aria-expanded={menu} onclick={() => menu = !menu}><Ellipsis size={round ? 17 : 19}/></button>
{#if menu && trigger}
  <div class="dropdown profile-more" role="menu" aria-label={person.name} use:lift use:popup={{ trigger, close: () => menu = false, align: 'end' }}>
    <button role="menuitem" onclick={() => moderate('report')}><span>{t('Report')} {person.name}</span><span class="glyph"><Flag size={16}/></span></button>
    <button role="menuitem" onclick={() => moderate('block')}><span>{t('Block')} {person.name}</span><span class="glyph"><Ban size={16}/></span></button>
  </div>
{/if}

<style>
  .round { width: 38px; height: 38px; min-width: 38px; min-height: 38px; border: 1px solid var(--stroke); border-radius: 50%; color: var(--ink); background: var(--panel); }
  .round:enabled:hover { background: var(--selected); }
  .corner { position: absolute; z-index: 2; top: 8px; right: 8px; width: 32px; height: 32px;
    border-radius: 50%; color: #fff; background: #0009; }
  .corner:enabled:hover { background: #000c; color: #fff; }
  .corner:focus-visible { outline: 2px solid white; outline-offset: 2px; }
  @media (pointer: coarse) { .corner { width: 44px; height: 44px; } }
  .icon.open { color: var(--ink); background: var(--selected); }
  .corner.open { background: #000c; color: #fff; }
  .profile-more { min-width: 210px; transform-origin: top right; animation: more-in .16s cubic-bezier(.2, .9, .3, 1.2); }
  @keyframes more-in { from { opacity: 0; transform: scale(.94); } }
  @media (prefers-reduced-motion: reduce) { .profile-more { animation: none; } }
  .profile-more > button { position: relative; justify-content: space-between; }
  .profile-more > button + button::before { content: ''; position: absolute; top: 0; left: 10px; right: 10px; height: 1px; background: var(--stroke); }
  .profile-more > button:is(:hover, :focus-visible)::before, .profile-more > button:is(:hover, :focus-visible) + button::before { opacity: 0; }
  .profile-more .glyph { display: grid; place-items: center; flex: none; width: 18px; height: 18px; color: var(--dim); }
</style>

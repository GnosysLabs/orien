<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import Mark from '../../components/Mark.svelte';

  const { t, format, settings } = display();
  let { name, color, open, small = false, fresh = 0 }: {
    name: string; color: string; open(): void; small?: boolean; fresh?: number;
  } = $props();
</script>

<button class="leather" class:small style:--leather={color} aria-label={format('Open {0}’s passport', name) + (fresh ? ', ' + (fresh === 1 ? t('New stamp') : format('{0} new stamps', fresh)) : '')} onclick={open}>
  {#if fresh}<span class="ribbon" aria-hidden="true">✦<span>{fresh}</span></span>{/if}
  <span class="edition">{t('Volume I').toLocaleUpperCase(settings.language)}</span>
  <span class="sun">
    <svg viewBox="0 0 200 200" fill="none" stroke="currentColor" aria-hidden="true">
      <circle cx="100" cy="100" r="96"/><circle cx="100" cy="100" r="92" stroke-dasharray="1 4"/>
      {#each Array(36) as _, i}
        <ellipse cx="100" cy="100" rx="86" ry="53" transform="rotate({i * 5} 100 100)" stroke-width=".65" opacity=".65"/>
      {/each}
    </svg>
    <Mark size={small ? 39 : 64}/>
  </span>
  <span class="word">{t('Passport').toLocaleUpperCase(settings.language)}</span>
  <span class="holder">{name}</span>
</button>

<style>
  .leather { background:repeating-linear-gradient(38deg,#ffffff06 0 1px,transparent 1px 3px),var(--leather); position:relative; }
  .leather::before { content:''; position:absolute; inset:5px; border:1px dashed #c7a97593; border-radius:inherit; pointer-events:none; }
  .leather { display:flex; flex-direction:column; align-items:center; justify-content:space-evenly; width:min(320px, 85%); aspect-ratio:.76;
    color:#f1d297; border-radius:6px 18px 18px 6px; box-shadow:inset 10px 0 14px #0004, inset 15px 0 1px -12px #ffffff38,0 8px 15px #0003; }
  .ribbon { position:absolute; right:9%; top:-3px; width:12%; min-width:24px; padding:5px 0 12px; display:grid; gap:2px;
    background:linear-gradient(90deg,#b58a45,#f8d996 35%,#ebc67e); color:#362814; font:700 12px/1 ui-monospace,monospace;
    clip-path:polygon(0 0,100% 0,100% 100%,50% 85%,0 100%); }
  .sun { display:grid; place-items:center; width:56%; }
  .sun > *,.sun > :global(span) { grid-area:1/1; }
  .sun svg { width:100%; }
  .edition,.holder { font:12px ui-monospace,monospace; letter-spacing:.16em; max-width:85%; overflow-wrap:anywhere; }
  .word { font:24px Georgia,serif; letter-spacing:.2em; }
  .leather.small { width:min(184px, 86%); margin:0 auto; border-radius:5px 12px 12px 5px; --accent:#f1d297; }
  .small .word { font-size:16px; }
  .small .holder,.small .edition { font-size:10px; letter-spacing:.1em; }
  .leather:focus-visible { outline:2px solid var(--accent); outline-offset:4px; }
  @media (hover:hover) and (prefers-reduced-motion:no-preference) {
    .leather { transition:transform .2s; }
    .leather:hover { transform:translateY(-3px) rotate(-1deg); }
  }
</style>

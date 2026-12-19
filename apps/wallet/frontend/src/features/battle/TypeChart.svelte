<script lang="ts">
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import { display } from '../../preferences.svelte.ts';
  import { CLASS_COLOURS, GROUPS } from './battle.ts';
  import ClassTag from './ClassTag.svelte';

  // The type chart: Bright beats Wild, Wild beats Tempest, Tempest beats Bright. A triangle with each group's
  // two classes, and what a Strong or Weak hit means.
  const { t } = display();
</script>

<div class="chart">
  <div class="triangle" role="img" aria-label={t('Bright beats Wild, Wild beats Tempest, Tempest beats Bright.')}>
    <svg viewBox="0 0 320 250" aria-hidden="true">
      <defs><marker id="beats-arrow" viewBox="0 0 10 10" refX="7" refY="5" markerWidth="5" markerHeight="5" orient="auto">
        <path d="M1 1L9 5L1 9z" fill="currentColor"/></marker></defs>
      <g fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round">
        <path d="M198 106L240 146" marker-end="url(#beats-arrow)"/>
        <path d="M192 200H128" marker-end="url(#beats-arrow)"/>
        <path d="M80 146L122 106" marker-end="url(#beats-arrow)"/>
      </g>
    </svg>
    {#each GROUPS as group, n (group.name)}
      <div class="group g{n}">
        <b>{t(group.name)}</b>
        <span class="classes">{#each group.classes as cls (cls)}<span class="chip" style:--c={CLASS_COLOURS[cls]}><ClassTag of={cls} size={14}/></span>{/each}</span>
      </div>
    {/each}
  </div>
  <p class="rule"><b>{t('Bright beats Wild, Wild beats Tempest, Tempest beats Bright.')}</b></p>
  <ul>
    <li><span class="edge up"><ArrowUp size={12} strokeWidth={2.8}/>{t('Strong hit')}</span><span>{t('Deals 50% more damage.')}</span></li>
    <li><span class="edge down"><ArrowDown size={12} strokeWidth={2.8}/>{t('Weak hit')}</span><span>{t('Deals 35% less damage.')}</span></li>
    <li><span class="edge same">=</span><span>{t('A move of the Orien’s own class deals 20% more.')}</span></li>
  </ul>
  <p class="note">{t('A move’s class is compared with the class of the Orien it hits.')}</p>
</div>

<style>
  .chart { display: grid; gap: 14px; }
  /* Bright on top, Wild bottom right, Tempest bottom left; the arrows point at what each one beats. */
  .triangle { position: relative; width: min(100%, 340px); aspect-ratio: 320 / 250; margin-inline: auto; color: var(--dim); }
  .triangle svg { position: absolute; inset: 0; width: 100%; height: 100%; }
  .group { position: absolute; width: 37.5%; height: 39%; box-sizing: border-box; display: grid; align-content: center; justify-items: center; gap: 5px; padding: 6px 4px; border: 1px solid var(--stroke); border-radius: 10px;
    background: var(--panel); color: var(--ink); }
  .group b { font-size: 14px; letter-spacing: -.01em; }
  .classes { display: grid; gap: 4px; justify-items: center; }
  .chip { padding: 2px 8px; border-radius: 99px; font-size: 12px; background: color-mix(in srgb, var(--c) 16%, transparent);
    border: 1px solid color-mix(in srgb, var(--c) 40%, transparent); }
  .g0 { left: 31.25%; top: 0; }
  .g1 { right: 0; bottom: 0; }
  .g2 { left: 0; bottom: 0; }
  .rule { margin: 0; text-align: center; font-size: 13.5px; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; font-size: 13.5px; }
  li { display: flex; align-items: center; gap: 10px; }
  .edge { flex: none; min-width: 92px; display: inline-flex; align-items: center; justify-content: center; gap: 3px; padding: 2px 8px; border-radius: 99px; font-size: 12px; font-weight: 700; }
  .edge.up { background: #8fdc7a; color: #10220c; }
  .edge.down { background: #ff8f8f; color: #2a0d0d; }
  .edge.same { background: color-mix(in srgb, var(--ink) 12%, transparent); }
  .note { margin: 0; color: var(--dim); font-size: 12.5px; line-height: 1.45; }
</style>

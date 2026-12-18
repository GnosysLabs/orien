<script lang="ts">
  // The Super switch at the top of a reaction picker: while it is on, the
  // emoji picked goes out as a super reaction (its price in Rays, or Free
  // for the free accounts), with a burst everyone sees.
  import { display } from '../../preferences.svelte.ts';
  import { needRays, superPrice, superRays } from '../looks/supers.svelte.ts';

  let { on = $bindable(false) }: { on: boolean } = $props();
  const { t, format } = display();
  needRays();
  const about = $derived(superRays.free ? t('Super reaction')
    : format('A super reaction uses {0} Rays and plays a burst everyone sees.', superRays.price));
</script>

<button class="super-switch" class:on role="switch" aria-checked={on} aria-label={t('Super reaction')} title={about}
  onclick={() => on = !on}>
  <span class="super-mark" aria-hidden="true"></span>
  <b>{t('Super')}</b>
  <small>{superPrice(t, format)}</small>
  <i aria-hidden="true"></i>
</button>

<style>
  /* A band across the whole picker, hairline below: it reaches the edges
     through --gutter (the picker's own side padding). */
  .super-switch { display: flex; align-items: center; gap: 8px; width: auto; min-height: 40px; flex: none;
    margin-inline: calc(var(--gutter, 0px) * -1); padding: 0 var(--gutter, 12px); border-radius: 0;
    border-bottom: 1px solid var(--stroke); color: var(--quiet); font-size: 13px; text-align: left; }
  .super-switch:hover { color: var(--ink); }
  .super-switch:focus-visible { background: var(--selected); outline: none; }
  .super-mark { font-size: 15px; opacity: .55; filter: saturate(.6); transition: opacity .15s, filter .15s; }
  b { font-weight: 600; letter-spacing: -.01em; }
  small { margin-left: auto; color: var(--dim); font-size: 12px; font-variant-numeric: tabular-nums; }
  /* The switch itself: a short track and knob, prismatic when on. */
  i { position: relative; width: 28px; height: 16px; flex: none; border-radius: 8px;
    background: color-mix(in srgb, var(--ink) 16%, transparent); transition: background .15s; }
  i::after { content: ''; position: absolute; top: 2px; left: 2px; width: 12px; height: 12px; border-radius: 50%;
    background: var(--ink); opacity: .75; transition: transform .15s, opacity .15s; }
  .on { color: var(--ink);
    background: linear-gradient(90deg, #f4b6d414, #b8c7ff14 45%, #a6ead614); }
  .on .super-mark { opacity: 1; filter: none; }
  .on small { color: var(--quiet); }
  .on i { background: var(--prism); }
  .on i::after { transform: translateX(12px); opacity: 1; background: #fff; }
  @media (prefers-reduced-motion: reduce) {
    i, i::after, .super-mark { transition: none; }
  }
</style>

<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { listingText, listingTime, type Listing } from './listing.ts';

  // An order on its way to the public order book: a quiet turning mark, what is happening, and how long it takes.
  let { listing }: { listing: Listing } = $props();
  const { t } = display();
</script>

<span class="going"><i aria-hidden="true"></i><span><b>{t(listingText(listing))}</b><small>{t(listingTime(listing))}</small></span></span>

<style>
  .going { display: flex; align-items: flex-start; gap: 9px; min-width: 0; }
  .going > span { min-width: 0; }
  b { color: var(--ink); font-weight: 490; }
  small { display: block; font-size: 11.5px; line-height: 1.3; color: var(--dim); }
  i { flex: none; box-sizing: border-box; width: 11px; height: 11px; margin-top: .22em; border: 1.5px solid var(--stroke); border-top-color: var(--accent); border-right-color: var(--quiet); border-radius: 50%; }
  @media (prefers-reduced-motion: no-preference) { i { animation: turn 1.1s linear infinite; } }
  @keyframes turn { to { transform: rotate(360deg); } }
</style>

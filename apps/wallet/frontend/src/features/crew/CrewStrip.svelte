<script lang="ts">
  import { onMount } from 'svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Flag from '@lucide/svelte/icons/flag';
  import { display } from '../../preferences.svelte.ts';
  import type { CrewPage } from '../../services/community.ts';
  import Emblem from './Emblem.svelte';

  // A line on Mining: how your crew is doing this week, or an invitation to find one.
  let { load, open }: { load: () => Promise<CrewPage>; open: () => void } = $props();
  const { t, format } = display();
  let page = $state<CrewPage | null>(null);
  const done = $derived(page?.goals?.filter(g => g.met).length ?? 0);

  onMount(() => { load().then(p => page = p).catch(() => {}); });
</script>

{#if page}
  <button class="strip" onclick={open}>
    {#if page.crew}
      <Emblem emblem={page.crew.emblem} colour={page.crew.colour} size={26}/>
      <b>{page.crew.name}</b>
      <span class="goals" aria-hidden="true">{#each page.goals ?? [] as g (g.goal)}<i class:on={!!g.met}></i>{/each}</span>
      <small>{format('Your crew this week · {0} of {1} goals done', done, page.goals?.length ?? 7)}</small>
      <span class="go">{t('Open crew')}<ChevronRight size={14}/></span>
    {:else}
      <span class="flag"><Flag size={15}/></span>
      <small>{t('Mine or stake with friends. Weekly crew goals earn Rays.')}</small>
      <span class="go">{t('Find a crew')}<ChevronRight size={14}/></span>
    {/if}
  </button>
{/if}

<style>
  .strip { display: flex; align-items: center; gap: 12px; width: calc(100% + 2 * var(--gutter, 0px)); box-sizing: border-box; text-align: left; padding: 14px var(--gutter, 0px); margin-inline: calc(var(--gutter, 0px) * -1);
    border-bottom: 1px solid var(--stroke); color: var(--ink); font: inherit; }
  .strip:hover { background: color-mix(in srgb, var(--ink) 3%, transparent); }
  b { font-size: 14px; font-weight: 600; }
  small { flex: 1; min-width: 0; color: var(--dim); font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .goals { display: flex; gap: 4px; }
  .goals i { width: 16px; height: 4px; border-radius: 2px; background: var(--stroke); }
  .goals i.on { background: linear-gradient(90deg, #c9a7ff, #ff9ec7); }
  .flag { display: grid; place-items: center; width: 26px; height: 26px; border-radius: 7px; border: 1px solid var(--stroke); color: var(--dim); }
  .go { display: flex; align-items: center; gap: 4px; color: var(--ink); font-size: 13px; white-space: nowrap; }
</style>

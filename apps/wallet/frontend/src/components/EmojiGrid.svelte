<script lang="ts">
  import { tick } from 'svelte';
  import { display } from '../preferences.svelte.ts';
  import { sections, type Category } from './emoji.ts';

  let { shown, pick, current = $bindable(0), community = false }: {
    shown: Category[]; pick: (emoji: string) => void; current?: number; community?: boolean;
  } = $props();
  const { t } = display();
  let grid: HTMLDivElement;
  let width = $state(388);
  let row = $state(0);
  const step = 36;
  const columns = $derived(community ? Math.max(1, Math.floor(width / 33)) : 9);

  // Each heading takes one row. Keep the sections at their full height so
  // scrolling and category jumps work without mounting the entire catalogue.
  const layout = $derived.by(() => {
    let next = 0;
    return shown.map(([id, list]) => {
      const heading = sections[id];
      const top = next;
      const start = top + (heading ? 1 : 0);
      const rows = Math.ceil(list.length / columns);
      next = start + rows;
      return { id, list, heading, top, start, rows };
    });
  });
  const overscan = 3;
  // The popup gets positioned after mount. Measuring height before then
  // would count the entire catalogue as visible. Both viewports fit at most 330px.
  const visibleRows = Math.ceil(330 / step) + 1;
  const last = $derived(row + visibleRows + overscan);

  function scroll() {
    // A scroll still on its way when an emoji is picked arrives after it closed.
    if (!grid) return;
    const y = Math.max(0, grid.scrollTop);
    row = Math.floor(y / step);
    let index = 0;
    while (index + 1 < layout.length && layout[index + 1]!.top * step <= y + 4) index++;
    current = index;
  }
  export function jump(index: number) {
    grid.scrollTop = (layout[index]?.top ?? 0) * step;
    scroll();
  }
  export async function focusFirst() {
    jump(0);
    await tick();
    grid.querySelector('button')?.focus();
  }
</script>

<div class="grid" class:feed={community} bind:this={grid} bind:clientWidth={width}
  style:--step={step + 'px'} style:--columns={columns} onscroll={scroll}>
  {#each layout as { id, list, heading, start, rows } (id)}
    {#if list.length}
      {@const skip = Math.min(rows, Math.max(0, row - overscan - start))}
      {@const end = Math.min(rows, Math.max(0, last - start))}
      <section>
        {#if heading}<h3 data-sticky-header={community ? 'rail' : 'surface'}>{t(heading)}</h3>{/if}
        <div class="cells" style:height={rows * step + 'px'} style:padding-top={skip * step + 'px'}>
          {#each list.slice(skip * columns, end * columns) as [emoji, name], i (skip * columns + i)}
            <button title={name} aria-label={name} onclick={() => pick(emoji)}>{emoji}</button>
          {/each}
        </div>
      </section>
    {:else}
      <p role="status">{t('No emoji found')}</p>
    {/if}
  {/each}
</div>

<style>
  .grid { position: relative; flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; margin-top: 8px;
    scroll-padding-top: var(--step); overflow-anchor: none; }
  h3 { display: flex; align-items: center; height: var(--step); padding: 0 4px;
    color: var(--dim); font-size: 11.5px; font-weight: 700; letter-spacing: .05em; text-transform: uppercase; }
  .cells { display: grid; grid-template-columns: repeat(var(--columns), minmax(0, 1fr)); grid-auto-rows: var(--step); }
  button { display: grid; place-items: center; border-radius: 8px; min-width: 0; font-size: 23px; line-height: 1; }
  button:is(:focus-visible, :hover) { background: var(--selected); }
  p { display: grid; place-items: center; height: 100%; font-size: 13px; color: var(--dim); }
  .grid.feed { height: min(45vh, 330px); margin-top: 10px; }
  .feed h3 { text-transform: none; letter-spacing: inherit; font-size: 13px; }
  .feed button { font-size: 21px; border-radius: 5px; }
  .feed button:hover { background: var(--surface); }
</style>

<script lang="ts">
  import { onDestroy } from 'svelte';
  import { flip } from 'svelte/animate';
  import Info from '@lucide/svelte/icons/info';
  import Trash from '@lucide/svelte/icons/trash-2';
  import { display } from '../../preferences.svelte.ts';
  import type { Installed } from '../../services/apps.ts';

  let { apps, editing = $bindable(), busy, launch, inspect, remove, move }: {
    apps: Installed[]; editing: boolean; busy: boolean;
    launch: (id: string) => void; inspect: (id: string) => void; remove: (app: Installed) => void;
    move: (from: string, to: string) => void;
  } = $props();
  const { t } = display();
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)');
  let grid: HTMLDivElement;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let press: { pointer: number; x: number; y: number; index: number; slots: DOMRect[]; scroll: number } | undefined;
  let lifted = $state<{ index: number; target: number; left: number; top: number }>();
  const ordered = $derived.by(() => {
    if (!lifted || lifted.target === lifted.index) return apps;
    const result = apps.slice();
    result.splice(lifted.target, 0, ...result.splice(lifted.index, 1));
    return result;
  });

  function cancel() {
    clearTimeout(timer);
    press = undefined;
    lifted = undefined;
  }
  onDestroy(cancel);
  $effect(() => { if (!editing || busy) cancel(); });

  function start(event: PointerEvent, index: number) {
    if (busy || event.button !== 0 || !event.isPrimary) return;
    cancel();
    const slots = Array.from(grid.children, item => item.getBoundingClientRect());
    press = { index, pointer: event.pointerId, x: event.clientX, y: event.clientY, slots, scroll: grid.parentElement!.scrollTop };
    if (!editing) {
      timer = setTimeout(() => { editing = true; press = undefined; }, 550);
    } else {
      event.preventDefault();
      grid.setPointerCapture(event.pointerId);
    }
  }

  function drag(event: PointerEvent) {
    if (!press || event.pointerId !== press.pointer) return;
    const { x, y, index, slots, scroll } = press;
    if (!lifted && Math.hypot(event.clientX - x, event.clientY - y) < 5) return;
    if (!editing) return cancel();
    const container = grid.parentElement!;
    const box = container.getBoundingClientRect();
    if (event.clientY < box.top + 32) container.scrollTop -= 12;
    if (event.clientY > box.bottom - 32) container.scrollTop += 12;
    const top = event.clientY + container.scrollTop - scroll;
    let best = Infinity;
    let target = index;
    slots.forEach((slot, i) => {
      const distance = Math.hypot(event.clientX - slot.left - slot.width / 2, top - slot.top - slot.height / 2);
      if (distance < best) { best = distance; target = i; }
    });
    lifted = { index, target, left: slots[index]!.left + event.clientX - x, top: slots[index]!.top + event.clientY - y };
  }

  function drop(event: PointerEvent) {
    if (!press || event.pointerId !== press.pointer) return;
    const from = lifted && apps[lifted.index];
    const to = lifted && apps[lifted.target];
    cancel();
    if (editing && from && to && from !== to) move(from.id, to.id);
  }

  function keyboard(event: KeyboardEvent, app: Installed) {
    if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
      event.preventDefault();
      editing = true;
    } else if (editing && !busy) {
      if (event.key === 'Delete' || event.key === 'Backspace') {
        event.preventDefault();
        remove(app);
        return;
      }
      const columns = getComputedStyle(grid).gridTemplateColumns.split(' ').length;
      const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -columns, ArrowDown: columns }[event.key];
      if (!step) return;
      event.preventDefault();
      const to = apps[apps.indexOf(app) + step];
      if (to) move(app.id, to.id);
    }
  }
</script>

<svelte:window onpointermove={drag} onpointerup={drop} onpointercancel={cancel} onblur={cancel}
  onpointerdown={event => {
    if (editing && !busy && event.target instanceof Element && grid.parentElement?.contains(event.target)
      && !event.target.closest('[data-app]')) editing = false;
  }}/>

{#snippet tile(app: Installed)}
  <span class="art">
    {#if app.icon_data}<img src={app.icon_data} alt="" draggable="false"/>{:else}{app.name.slice(0, 1)}{/if}
  </span>
  <span class="name">{app.name}</span>
{/snippet}

<div class="library" class:editing bind:this={grid}>
  {#each ordered as app, i (app.id)}
    <div data-app={app.id} class:placeholder={lifted && i === lifted.target} animate:flip={{ duration: reduced.matches ? 0 : 155 }}>
      <button class="launch" aria-label={app.name} aria-disabled={busy} title={app.name}
        oncontextmenu={event => { event.preventDefault(); if (!busy) { cancel(); editing = true; } }}
        onpointerdown={event => start(event, i)} onkeydown={event => keyboard(event, app)}
        onclick={() => { if (!editing && !busy) launch(app.id); }}>
        {@render tile(app)}
      </button>
      {#if editing}
        <button class="trash" disabled={busy} aria-label={t('Remove') + ' ' + app.name} onclick={() => remove(app)}><Trash size={14}/></button>
      {:else}
        <button class="info" aria-label={t('About') + ' ' + app.name} onclick={() => inspect(app.id)}><Info size={14}/></button>
      {/if}
    </div>
  {/each}
</div>
{#if lifted && apps[lifted.index]}
  <div class="ghost" aria-hidden="true" style:left={lifted.left + 'px'} style:top={lifted.top + 'px'}>
    {@render tile(apps[lifted.index]!)}
  </div>
{/if}

<style>
  .library { display: grid; grid-template-columns: repeat(auto-fill, 104px); gap: 26px 18px; padding: 28px 2px; align-items: start; }
  [data-app] { position: relative; }
  .launch, .ghost { display: grid; width: 104px; justify-items: center; gap: 10px; border-radius: 12px; user-select: none; -webkit-user-select: none; }
  .art { display: grid; place-items: center; height: 76px; width: 76px; background: var(--surface); border-radius: 22px; overflow: hidden; font-size: 30px; font-weight: 600; transition: transform .15s, filter .15s; }
  img { width: 100%; height: 100%; object-fit: cover; -webkit-user-drag: none; }
  .name { font-size: 12.5px; line-height: 1.3; text-align: center; overflow-wrap: anywhere; max-width: 104px; }
  .library:not(.editing) .launch:hover .art { transform: translateY(-2px); filter: brightness(1.07); }
  .library:not(.editing) .launch:active .art { transform: scale(.97); }
  .trash, .info { position: absolute; right: 4px; top: -7px; display: grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; box-shadow: 0 0 0 2px var(--background); }
  .info { background: var(--selected); opacity: 0; transition: opacity .12s; }
  [data-app]:hover .info, [data-app]:focus-within .info { opacity: 1; }
  .trash { background: #df4849; color: white; }
  .trash:hover { background: #ec5b5b; }
  .editing .launch { cursor: grab; touch-action: none; }
  .editing .art { animation: wiggle .28s ease-in-out infinite alternate; }
  .editing [data-app]:nth-child(2n) .art { animation-delay: -.12s; animation-duration: .31s; }
  .placeholder { opacity: 0; }
  .ghost { position: fixed; pointer-events: none; z-index: 5; }
  .ghost .art { transform: scale(1.08); box-shadow: 0 14px 30px #0007; }
  @keyframes wiggle { from { transform: rotate(-2deg); } to { transform: rotate(2deg); } }
  @media (prefers-reduced-motion: reduce) { .editing .art { animation: none; } .art, .info { transition: none; } }
</style>

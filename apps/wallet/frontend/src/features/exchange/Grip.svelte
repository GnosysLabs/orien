<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import type { ExchangeSession } from './session.svelte.ts';
  import { shareAt, type Line } from './sizes.ts';

  // The line between two panels: dragging it, or the arrow keys, resizes them, and a double-click
  // or Enter puts it back. It lies in the grid beside the panel it sizes: after the form, before the others.
  let { line, session }: { line: Line; session: ExchangeSession } = $props();
  const { t } = display();
  const upright = $derived(line === 'side' || line === 'book');
  // The form lies before its line, so it grows as the line moves on. The others lie after theirs.
  const way = $derived(line === 'ticket' ? 1 : -1);
  const usual: Record<Line, number> = { side: 27, book: 25, orders: 31, ticket: 55 };
  let grip = $state<HTMLDivElement>();
  let from = $state.raw<{ at: number; size: number }>();

  const length = (element: Element | null | undefined) => {
    const box = element?.getBoundingClientRect();
    return box ? upright ? box.width : box.height : 0;
  };
  const panel = () => length(line === 'ticket' ? grip?.previousElementSibling : grip?.nextElementSibling);
  const at = (event: PointerEvent) => upright ? event.clientX : event.clientY;
  function resize(size: number) {
    const room = length(grip?.parentElement), page = line === 'book' ? length(grip?.closest('.ex')) : room;
    if (room && page) session.resize(line, shareAt(line, size, room, page));
  }
  function down(event: PointerEvent) {
    if (event.button || !event.isPrimary) return;
    grip!.setPointerCapture(event.pointerId);
    from = { at: at(event), size: panel() };
  }
  function move(event: PointerEvent) {
    // A click that slips by a pixel is still a click.
    if (!from || (session.sizes[line] === undefined && Math.abs(at(event) - from.at) < 3)) return;
    resize(from.size + (at(event) - from.at) * way);
  }
  function up() {
    if (!from) return;
    from = undefined;
    session.keepSizes();
  }
  function reset() { session.resize(line, undefined); session.keepSizes(); }
  function key(event: KeyboardEvent) {
    const step = { [upright ? 'ArrowLeft' : 'ArrowUp']: -1, [upright ? 'ArrowRight' : 'ArrowDown']: 1 }[event.key];
    if (step) { resize(panel() + step * way * (event.shiftKey ? 64 : 16)); session.keepSizes(); }
    else if (event.key === 'Enter') reset();
    else return;
    event.preventDefault();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div class="grip {line}" class:upright class:held={from} bind:this={grip} role="separator" tabindex="0"
  aria-orientation={upright ? 'vertical' : 'horizontal'} aria-valuenow={Math.round((session.sizes[line] ?? usual[line] / 100) * 100)}
  title={t('Drag to resize. Double-click to reset.')} aria-label={t('Drag to resize. Double-click to reset.')}
  onmousedown={event => event.preventDefault()} onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up} onlostpointercapture={up}
  ondblclick={reset} onkeydown={key}></div>

<style>
  /* Placed over the line without taking a cell of the grid, mostly on the side after it: the
     order book's scrollbar ends at the line. */
  .grip { display: none; position: absolute; z-index: 2; grid-area: 2 / 1; inset: -3px 0 auto; height: 10px; cursor: row-resize; touch-action: none; outline: none; }
  .grip.upright { grid-area: 1 / 2; inset: 0 auto 0 -3px; width: 10px; height: auto; cursor: col-resize; }
  .grip::after { content: ''; position: absolute; inset: 1px 0 auto; height: 3px; background: var(--dim); opacity: 0; transition: opacity .12s; }
  .grip.upright::after { inset: 0 auto 0 1px; width: 3px; height: auto; }
  .grip:hover::after { opacity: .55; transition-delay: .08s; }
  .grip:focus-visible::after, .grip.held::after { opacity: 1; }
  /* While it is held nothing under the pointer lights up, and the pointer keeps its shape. */
  .grip.held::before { content: ''; position: fixed; inset: 0; }
  /* Narrower, the panels are stacked (Exchange.svelte) and there is nothing to share out. */
  @container (min-width: 760.02px) { .grip { display: block; } }
</style>

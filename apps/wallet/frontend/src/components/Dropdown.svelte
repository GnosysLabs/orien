<script lang="ts" generics="T extends string | boolean | number">
  import { tick } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { popup } from './popup.ts';

  let { label, options, value, onchange, text, icon: Icon, disabled = false, filtered = false, variant = 'field', bare = false }: {
    label: string;
    options: readonly { value: T; label: string; lang?: string }[];
    value: T; onchange: (value: T) => void;
    text?: string; icon?: typeof ChevronDown; disabled?: boolean; filtered?: boolean;
    variant?: 'compact' | 'field' | 'plain';
    /** Only the icon shows; the label stays for screen readers. */
    bare?: boolean;
  } = $props();

  const id = $props.id();
  const selected = $derived(options.findIndex(option => option.value === value));
  let trigger = $state<HTMLButtonElement>();
  let list = $state<HTMLDivElement>();
  let open = $state(false);
  let active = $state(0);
  let search = '';
  let typed = 0;

  function close() {
    open = false;
    search = '';
  }

  // Focus stays on the combobox. Only scroll the option list, never the page.
  async function highlight(index: number) {
    active = index;
    await tick();
    const row = list?.children[index] as HTMLElement | undefined;
    if (!list || !row) return;
    const top = row.offsetTop - 5;
    const bottom = row.offsetTop + row.offsetHeight + 5;
    if (top < list.scrollTop) list.scrollTop = top;
    else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight;
  }

  function show() {
    trigger?.focus({ preventScroll: true });
    open = true;
    void highlight(Math.max(0, selected));
  }

  function choose(index: number) {
    const option = options[index];
    close();
    trigger?.focus({ preventScroll: true });
    if (option && option.value !== value) onchange(option.value);
  }

  function keyboard(event: KeyboardEvent) {
    if (event.isComposing || event.metaKey || event.ctrlKey || event.altKey) return;
    const { key } = event;
    if (key === 'Tab') { close(); return; }
    const last = options.length - 1;
    if (key === 'Enter' || key === ' ') {
      if (!event.repeat) open ? choose(active) : show();
    } else if (key === 'ArrowDown' || key === 'ArrowUp') {
      if (!open) show();
      else void highlight(key === 'ArrowDown' ? Math.min(last, active + 1) : Math.max(0, active - 1));
    } else if (key === 'Home' || key === 'End') {
      if (!open) show();
      void highlight(key === 'Home' ? 0 : last);
    } else if (key.length === 1) {
      if (!open) show();
      const now = performance.now();
      search = (now - typed > 700 ? '' : search) + key.toLocaleLowerCase();
      typed = now;
      const match = options.findIndex(option => option.label.toLocaleLowerCase().startsWith(search));
      if (match >= 0) void highlight(match);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  $effect(() => {
    if (disabled || !options.length || active >= options.length) close();
  });
</script>

<button type="button" class="select" class:action={variant !== 'plain'} class:ui-chip={variant === 'compact'} class:compact={variant === 'compact'}
  class:full={variant === 'field'} class:plain={variant === 'plain'} class:bare={bare && !!Icon} class:filtered
  bind:this={trigger} disabled={disabled || !options.length} role="combobox" aria-label={label}
  aria-expanded={open} aria-controls={open ? id : undefined} aria-activedescendant={open ? id + '-' + active : undefined}
  onclick={() => open ? close() : show()} onkeydown={keyboard}>
  {#if Icon}<Icon size={14}/>{/if}
  <span lang={options[selected]?.lang}>{text ?? options[selected]?.label ?? label}</span>
  {#if !bare || !Icon}<ChevronDown size={variant === 'compact' ? 12 : 14}/>{/if}
</button>

{#if open && trigger}
  <div {id} class="dropdown" role="listbox" aria-label={label} bind:this={list} use:popup={{ trigger, close }}>
    {#each options as option, i (option.value)}
      <button type="button" role="option" id={id + '-' + i} tabindex="-1" aria-selected={selected === i}
        lang={option.lang} class:highlight={active === i} onpointermove={() => active = i}
        onmousedown={event => event.preventDefault()} onclick={() => choose(i)}>
        <span>{option.label}</span>
        {#if selected === i}<Check size={15}/>{/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .select { max-width: 100%; }
  .select span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .compact { padding: 0 8px; gap: 6px; font-size: 12px; font-weight: 460; color: var(--quiet); }
  .full { width: 100%; min-width: 0; justify-content: space-between; padding: 0 10px; min-height: 38px; color: var(--ink); font-size: 13px; font-weight: 440; }
  .plain { font-size: 12px; gap: 6px; }
  .bare { padding: 0; justify-content: center; }
  .bare span { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .select:not(.bare) :global(svg:last-child) { color: var(--dim); }
  .select:not(.bare)[aria-expanded="true"] :global(svg:last-child) { transform: rotate(180deg); }
  .filtered, .select[aria-expanded="true"] { color: var(--ink); background: var(--selected); }
  .select:focus-visible { border-color: var(--accent); }
  .dropdown { min-width: min(max(168px, var(--trigger-width)), calc(100vw - 16px)); }
  .dropdown button { justify-content: space-between; }
  .dropdown button :global(svg) { color: var(--accent); stroke-width: 2.2; }
  .dropdown button[aria-selected="false"] { padding-right: 37px; }
  @media (max-width: 740px) {
    .compact { min-height: 36px; }
    .plain span { display: none; }
  }
</style>

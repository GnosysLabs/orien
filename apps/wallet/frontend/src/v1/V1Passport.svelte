<script lang="ts">
  import { getAllContexts, mount, onDestroy, unmount, untrack } from 'svelte';
  import { Display, setDisplay, packs } from '../preferences.svelte.ts';
  import type { Person } from '../services/community.ts';
  import { StampActivity } from '../features/passport/activity.svelte.ts';
  import { providePassport } from '../features/passport/context.ts';
  import Passport from '../features/passport/Passport.svelte';
  import StampAlerts from '../features/passport/StampAlerts.svelte';
  import V1PassportEntry from './V1PassportEntry.svelte';
  import type { Invoke } from './crew-client.ts';
  import { passportClient } from './passport-client.ts';

  let { viewer, current, name, invoke, viewProfile, badge }: {
    viewer?: number; current(): boolean; name(): string; invoke: Invoke; viewProfile(name: string): void; badge(unread: boolean): void;
  } = $props();
  const display = new Display({ language: document.documentElement.lang || 'en' });
  setDisplay(display);
  const language = new MutationObserver(() => {
    const code = document.documentElement.lang;
    display.settings.language = Object.prototype.hasOwnProperty.call(packs, code) ? code : 'en';
  });
  language.observe(document.documentElement, { attributes: true, attributeFilter: ['lang'] });
  let alive = true;
  const client = untrack(() => passportClient(viewer, invoke, () => alive && current()));
  let book = $state.raw<{ member?: Person; exchange?: boolean; stamp?: string }>();
  const activity = new StampActivity();
  $effect(() => {
    if (viewer && current()) badge(!!(activity.requests || activity.forViewer(viewer).length));
  });
  providePassport((member, exchange, stamp) => {
    if (alive && current()) book = { member, exchange, stamp };
  }, activity);

  // Svelte owns each entry, even when its containing phone screen is repainted.
  const context = getAllContexts();
  const entries = new Map<string, ReturnType<typeof mount>>();
  export function entry(slot: string, target: HTMLElement | null, kind: 'menu' | 'notices' | 'cover' | 'swap', member?: Person, dismiss?: () => void) {
    const old = entries.get(slot);
    if (old) { void unmount(old); entries.delete(slot); }
    if (!target) return;
    entries.set(slot, mount(V1PassportEntry, { target, context, props: { kind, member, viewer, dismiss } }));
  }
  export function active() { return !!book; }
  onDestroy(() => {
    alive = false;
    language.disconnect();
    for (const entry of entries.values()) void unmount(entry);
  });
</script>

<div class="v1-shop phone-passport">
  {#if viewer}
    <StampAlerts {viewer} {client} paused={!!book}/>
  {/if}
  {#if book}
    <Passport phone {viewer} {client} name={name()} {...book} viewProfile={member => { book = undefined; viewProfile(member); }} close={() => book = undefined}/>
  {/if}
</div>

<style>
  .phone-passport {
    --background: var(--ground); --panel: var(--surface); --stroke: var(--line); --divider: var(--line);
    --quiet: var(--dim); --muted: var(--faint); --selected: var(--surface-hover); --danger: var(--bad);
  }
  .phone-passport :global(.seal.empty) { min-height: 0; }
  .phone-passport :global(.action.primary) { width: auto; height: auto; margin: 0; background: var(--ink); color: var(--ground); }
  .phone-passport :global(.toast-place.bottom) { bottom: calc(var(--safe-bottom, 0px) + 16px); }
  .phone-passport :global(.layer) { top: var(--v1-top, 0px); }
  .phone-passport :global(.frame.bare) { max-height: 100%; }
  /* Bottom-aligned sheets would otherwise move the book when the description changes. */
  @media (max-width: 690px) {
    .phone-passport :global(.layer:has(.reading)) { grid-template-rows: minmax(0, 1fr); }
    .phone-passport :global(.frame.bare:has(.reading)) { height: 100%; }
    .phone-passport :global(.frame.bare > .body:has(.reading)) { flex: 1; }
  }
</style>

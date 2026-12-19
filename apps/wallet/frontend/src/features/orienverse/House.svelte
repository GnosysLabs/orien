<script lang="ts">
  // Your house in the Orienverse: up to three Oriens live in it. The one in
  // Messages chats with you; the others stay home until you bring one in.
  // Feed all from the one pantry, and adopt another egg while there's room
  // (it hatches in Messages, and the one there moves home).
  import { onMount } from 'svelte';
  import House from '@lucide/svelte/icons/house';
  import Close from '@lucide/svelte/icons/x';
  import Chat from '@lucide/svelte/icons/message-circle';
  import { display } from '../../preferences.svelte.ts';
  import { marketMessage } from '../pets/copy.ts';
  import type { Label } from '../../labels.ts';
  import type { Act } from '../../services/messages.ts';
  import { zone, type PetState } from '../../services/pets.ts';
  import { problem } from '../messages/model.ts';
  import Orien from '../pets/Orien.svelte';
  import PetPay from '../pets/PetPay.svelte';
  import { market } from './market.ts';
  import { level, type Mood, type Stage } from '../pets/orien.ts';

  let { act, close, chat, changed, touch = false }: {
    act: Act;
    /** On a phone: laid out for a thumb, over the whole village. */
    touch?: boolean;
    close: () => void;
    /** Opens the chat with the Orien in Messages (to hatch a new egg, too). */
    chat: () => void;
    /** Who lives where changed: the village redraws. */
    changed: () => void;
  } = $props();
  const { t, tr, format, settings } = display();
  // The app's door to Orien Network for an extra house; in the phone app, the one its village goes through.
  const door = market();
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));

  let view = $state.raw<PetState>();
  let busy = $state(false);
  let issue = $state('');
  let paying = $state(false);
  let moved = $state<string | null>();
  let selectedHouse = $state(0);
  let confirmingHouse = $state(false);
  let addedHouse = $state<number | null>(null);
  let disposed = false;

  const pet = $derived(view?.pet ?? null);
  const home = $derived(view?.home ?? []);
  const size = $derived(view?.house?.size ?? 3);
  const used = $derived(view?.house?.used ?? (pet ? 1 : 0) + home.length);
  const egg = $derived(view?.prices.rays?.egg);
  const hungry = $derived((pet?.can_feed ? 1 : 0) + home.filter(h => h.can_feed).length);
  const moods: Record<Mood, Label> = {
    fed: 'Fed today', hungry: 'Hungry', missed: 'Hungry', sleepy: 'Sleepy without food', asleep: 'Asleep until fed',
  };
  const levelName = (stage: Stage) => t(level(stage) as Label);
  const price = (rays: number) => rays === 1 ? t('1 Ray') : format('{0} Rays', numbers.format(rays));
  const say = (e: unknown) => typeof e === 'string' && /\s/.test(e) ? e : problem(e);

  async function load() {
    try {
      const next = await act({ kind: 'pet', tz: zone(), open: false, lang: settings.language });
      if (!disposed) view = next;
    } catch (e) { if (!disposed) issue = say(e); }
  }

  async function bring(id: number) {
    if (busy) return;
    const coming = home.find(h => h.id === id);
    busy = true;
    issue = '';
    try {
      view = (await act({ kind: 'petactive', id })).state;
      moved = coming?.name ?? null;
      changed();
    } catch (e) { issue = say(e); }
    finally { busy = false; }
  }

  async function feedAll() {
    if (busy || !hungry) return;
    busy = true;
    issue = '';
    try { view = (await act({ kind: 'petfeed', all: true, tz: zone(), lang: settings.language })).state; }
    catch (e) { issue = say(e); void load(); }
    finally { busy = false; }
  }

  function adopted(next: PetState) {
    paying = false;
    view = next;
    changed();
    // The egg hatches in Messages.
    chat();
  }

  onMount(() => {
    void load();
    const key = (event: KeyboardEvent) => { if (event.key === 'Escape' && !paying) { event.stopPropagation(); close(); } };
    addEventListener('keydown', key, true);
    return () => { disposed = true; removeEventListener('keydown', key, true); };
  });
</script>

{#if touch}<button class="veil" tabindex="-1" aria-label={t('Close')} onclick={close}></button>{/if}
<div class="house" class:touch role="dialog" aria-modal="false" aria-labelledby="house-title">
  <header>
    <House size={17}/>
    <h2 id="house-title">{t('Your house')}</h2>
    {#if view}<span class="count">{format('{0}/{1} houses', view.house?.count ?? 1, view.house?.max ?? 4)} · {format('{0} of {1}', used, size)}</span>{/if}
    <button class="icon" aria-label={t('Close')} title={t('Close')} onclick={close}><Close size={16}/></button>
  </header>

  {#if !view}
    <p class="note" role="status">{issue ? tr(issue) : t('Loading…')}</p>
  {:else if !pet}
    <p class="note">{t('Adopt an Orien and it moves in here.')}</p>
  {:else}
    {@const houseCount = view.house?.count ?? 1}
    {@const allOriens = [{ active: true as const, pet }, ...home.map(mate => ({ active: false as const, mate }))]}
    {@const houseIdx = Math.min(selectedHouse, houseCount - 1)}
    {@const slice = allOriens.slice(houseIdx * 3, houseIdx * 3 + 3)}
    {#if houseCount > 1}
      <div class="htabs" role="tablist" aria-label={t('Your Houses')}>
        {#each Array(houseCount) as _, i}
          {@const occ = Math.max(0, Math.min(3, allOriens.length - i * 3))}
          <button type="button" role="tab" aria-selected={houseIdx === i} class:on={houseIdx === i} onclick={() => selectedHouse = i} aria-label={`${format('House {0}', i + 1)} · ${occ}/3`} title={format('House {0}', i + 1)}>
            <House size={12} aria-hidden="true"/>{i + 1} · {occ}/3
          </button>
        {/each}
      </div>
    {/if}
    <ul>
      {#each slice as entry (entry.active ? 'active' : entry.mate.id)}
        {#if entry.active}
          <li class="here">
            <span class="face"><Orien seed={pet.seed} stage={pet.stage} evo={pet.evo} mood={pet.mood} outfit={pet.outfit} size={46} portrait label={pet.name ?? undefined}/></span>
            <span class="who">
              <b>{pet.name ?? t('An Orien egg')}</b>
              <small><span>{levelName(pet.stage)} ·</span> <span>{t(moods[pet.mood] ?? 'Hungry')}</span></small>
            </span>
            <span class="tag"><Chat size={13}/>{t('With you in Messages')}</span>
          </li>
        {:else}
          {@const mate = entry.mate}
          <li>
            <span class="face"><Orien seed={mate.seed} stage={mate.stage} evo={mate.evo} mood={mate.mood} size={46} portrait label={mate.name ?? undefined}/></span>
            <span class="who">
              <b>{mate.name ?? t('Orien')}</b>
              <small><span>{levelName(mate.stage)} ·</span> <span>{t(moods[mate.mood] ?? 'Hungry')}</span></small>
            </span>
            <button class="action" disabled={busy || !pet.name} onclick={() => bring(mate.id)}>{t('Bring to Messages')}</button>
          </li>
        {/if}
      {/each}
      {#each Array(Math.max(0, 3 - slice.length)) as _}
        <li class="spot empty-spot"><span class="who"><small>{format('Empty spot in House {0}', houseIdx + 1)}</small></span></li>
      {/each}
      {#if egg != null && used < size}
        <li class="spot">
          <span class="face"><Orien size={30} egg="still"/></span>
          <span class="who">
            <b>{t('Adopt another Orien')}</b>
            <small><span>{view.free ? t('Free') : price(egg)} ·</span> <span>{t('Hatches in Messages')}</span></small>
          </span>
          <button class="action" disabled={busy || !pet.name} onclick={() => paying = true}>{t('Adopt')}</button>
        </li>
      {:else if used >= size}
        <li class="spot full"><span class="who"><small>{t('Your house is full. Three Oriens live in a house.')}</small></span></li>
      {:else if view.prices.rays?.egg_waiting}
        <li class="spot full"><span class="who"><small>{t('This spot is kept for your waiting egg. It moves in when it hatches.')}</small></span></li>
      {/if}
      {#if view.house?.price != null && houseCount < (view.house.max ?? 4)}
        <li class="spot">
          <span class="face">🏠</span>
          <span class="who">
            <b>{confirmingHouse ? format('Buy House {0}?', houseCount + 1) : t('Add a house')}</b>
            <small>{view.free ? t('Free') : price(view.house.price)} · {format('+{0} spots', 3)} ({format('{0}/{1} owned', houseCount, view.house.max ?? 4)})</small>
          </span>
          {#if confirmingHouse}
            <div class="confirm-row">
              <button class="action primary" disabled={busy} onclick={async () => {
                busy = true; issue = ''; addedHouse = null;
                try {
                  const res = await door('POST', '/pets/house') as { count?: number };
                  if (disposed) return;
                  confirmingHouse = false;
                  await load();
                  if (disposed) return;
                  changed?.();
                  const nextCount = res?.count ?? houseCount + 1;
                  selectedHouse = nextCount - 1;
                  addedHouse = nextCount;
                } catch (e: any) {
                  if (disposed) return;
                  issue = e === 'unavailable' ? 'Extra houses require the Orien Wallet app.' : String(e?.message ?? e);
                  confirmingHouse = false;
                } finally { if (!disposed) busy = false; }
              }}>{busy ? t('Adding…') : t('Confirm')}</button>
              <button class="action" disabled={busy} onclick={() => confirmingHouse = false}>{t('Cancel')}</button>
            </div>
          {:else}
            <button class="action" disabled={busy} onclick={() => { addedHouse = null; confirmingHouse = true; }}>{t('Add a house')}</button>
          {/if}
        </li>
      {/if}
    </ul>
    {#if addedHouse != null}<p class="done" role="status">{format('House {0} added! You now have {1} of {2} houses ({3} spots).', addedHouse, addedHouse, view.house?.max ?? 4, addedHouse * 3)}</p>{/if}
    {#if issue}<p class="alert" role="alert">{marketMessage(issue, t, format)}</p>
    {:else if moved !== undefined}
      <p class="done" role="status">{format('{0} is with you in Messages now.', moved ?? t('Orien'))}
        <button class="action" onclick={chat}>{t('Open chat')}</button></p>
    {/if}
    <footer>
      <span class="pantry">{t('Pantry')}<b>{pet.meals === 1 ? t('1 day of food') : format('{0} days of food', pet.meals)}</b></span>
      <button class="action primary" disabled={busy || !hungry || pet.meals < 1} onclick={feedAll}>
        {hungry ? format('Feed all · {0}', hungry) : t('Everyone ate today')}
      </button>
    </footer>
  {/if}
</div>

{#if paying && view}
  <PetPay item="adopt" meals={0} offer={view} {act} close={() => paying = false} done={adopted}/>
{/if}

<style>
  .house {
    position: absolute; z-index: 4; right: 18px; top: 18px; width: min(400px, calc(100% - 36px));
    max-height: calc(100% - 100px); overflow: auto; display: flex; flex-direction: column;
    background: var(--panel); color: var(--ink); border: 1px solid var(--stroke); border-radius: 14px;
    box-shadow: 0 10px 30px #20112344; font-size: 13px;
  }
  header { display: flex; align-items: center; gap: 8px; padding: 10px 10px 10px 18px; border-bottom: 1px solid var(--divider); }
  h2 { font-size: 14px; font-weight: 600; letter-spacing: -.015em; margin: 0; }
  .count { color: var(--dim); font-size: 12px; margin-inline-end: auto; padding-inline-start: 2px; }
  /* One hairline row per spot, edge to edge; text keeps the gutter. */
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: center; gap: 12px; padding: 10px 14px 10px 18px; border-bottom: 1px solid var(--divider); }
  .face { width: 46px; height: 46px; display: grid; place-items: center; flex: none; }
  .who { flex: 1; min-width: 0; display: grid; gap: 1px; }
  /* Names are never cut: a long one wraps instead. */
  .who b { font-weight: 580; font-size: 13.5px; overflow-wrap: anywhere; }
  .who small { color: var(--dim); font-size: 12px; }
  .tag { display: inline-flex; align-items: center; gap: 5px; flex: none; font-size: 11.5px; color: var(--ink);
    padding: 3px 9px; border-radius: 99px; background: var(--selected); }
  .action { flex: none; }
  .spot .who b { font-weight: 560; }
  .spot.full .who small { padding: 4px 0; }
  .note, .alert, .done { margin: 0; padding: 14px 18px; color: var(--dim); line-height: 1.5; }
  .alert { color: var(--ink); }
  .done { display: flex; align-items: center; justify-content: space-between; gap: 10px; color: var(--ink); border-bottom: 1px solid var(--divider); }
  footer { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 12px 14px 12px 18px; }
  .pantry { display: grid; color: var(--dim); font-size: 11.5px; }
  .pantry b { color: var(--ink); font-size: 13px; font-weight: 560; }

  /* On a phone: a bottom sheet over the village, full width, above the home
     bar. Hairlines run edge to edge; text keeps the gutter. Every target is
     at least 44 pt, and nothing is ever cut: text wraps instead. */
  .veil { display: block; position: absolute; inset: 0; z-index: 4; width: 100%; height: 100%; cursor: default;
    background: color-mix(in srgb, #000 46%, transparent); }
  .house.touch {
    --gutter: 16px; inset: auto 0 0; width: min(100%, 560px); margin-inline: auto; max-height: calc(100% - 12px); padding-inline: var(--gutter);
    container: house / inline-size;
    overscroll-behavior: contain; border: 0; border-radius: 22px 22px 0 0; font-size: 15px; line-height: 1.3;
    box-shadow: 0 -1px 0 var(--stroke), 0 -12px 40px #0006;
  }
  /* Every line reaches the sheet's edges; its text keeps the gutter. */
  .touch :where(header, .htabs, footer, li, .note, .alert, .done) {
    margin: 0 calc(var(--gutter) * -1); padding-inline: var(--gutter);
  }
  /* The header and footer stay put while a long list scrolls between them.
     The 1.x page sizes every header and .note for its own screens. */
  .touch header {
    position: sticky; top: 0; z-index: 1; height: auto; min-height: 58px; justify-content: flex-start; gap: 10px;
    padding-block: 7px; padding-inline-end: 6px; background: var(--panel);
  }
  .touch header > :global(svg) { color: var(--dim); }
  .touch h2 { font-size: 17px; font-weight: 600; letter-spacing: -.02em; }
  .touch .count { font-size: 14px; }
  .touch header .icon { min-width: 44px; min-height: 44px; border-radius: 50%; }
  /* A row: the face; the name beside its action; level and mood below,
     the whole width of the row, so a long language never squeezes them. */
  .touch li {
    display: grid; grid-template-columns: 46px minmax(5em, 1fr) auto; grid-template-rows: auto auto;
    gap: 2px 12px; min-height: 76px; padding-block: 12px;
  }
  .touch .face { grid-area: 1 / 1 / 3 / 2; }
  .touch .who { display: contents; }
  .touch .who b { grid-area: 1 / 2; font-size: 16px; font-weight: 600; line-height: 1.25; }
  .touch .who small { grid-area: 2 / 2 / 3 / 4; align-self: start; font-size: 13.5px; line-height: 1.35; }
  .touch .who small span { display: inline-block; }
  .touch li > :is(.action, .tag) { grid-area: 1 / 3; }
  /* Only a narrow phone in a long language wraps a button's label; it is never cut. */
  .touch li .action { min-height: 44px; padding: 6px 15px; border-radius: 12px; font-size: 14.5px; font-weight: 560;
    white-space: normal; text-align: center; line-height: 1.2; }
  .touch .tag { gap: 6px; padding: 7px 11px; border-radius: 13px; font-size: 13px; line-height: 1.2; text-align: start; }
  .touch .tag > :global(svg) { flex: none; }
  /* A phone narrower than 362 pt (the sheet's text box under 330): the action
     takes its own line under level and mood. */
  @container house (max-width: 330px) {
    .touch .who b { grid-column: 2 / 4; }
    .touch li > :is(.action, .tag) { grid-area: 3 / 2 / 4 / 4; justify-self: start; margin-top: 8px; }
  }
  .touch .spot.full { display: block; min-height: 0; padding-block: 14px; }
  .touch .spot.full .who small { display: block; padding: 0; font-size: 14px; line-height: 1.4; }
  .touch :is(.note, .alert, .done) { padding-block: 14px; border: 0; border-radius: 0; background: none; font-size: 14.5px; text-align: start; }
  .touch .alert { border-bottom: 1px solid var(--divider); }
  .touch .done { border-bottom: 1px solid var(--divider); }
  .touch .done .action { min-height: 44px; padding: 0 16px; border-radius: 12px; font-size: 14.5px; font-weight: 560; }
  /* The pantry, and Feed all as the sheet's main button under the thumb,
     above the home bar. On a narrow screen in a long language the button
     takes its own line. */
  .touch footer {
    position: sticky; bottom: 0; z-index: 1; flex-wrap: wrap; gap: 12px 16px; background: var(--panel);
    margin-top: -1px; border-top: 1px solid var(--divider);
    padding-block: 14px calc(14px + var(--safe-bottom, env(safe-area-inset-bottom, 0px)));
  }
  .touch .pantry { flex: 0 0 auto; gap: 1px; font-size: 13px; }
  .touch .pantry b { font-size: 16px; font-weight: 600; }
  /* 2.0's primary button: ink on the sheet, where the 1.x page's own .primary
     would stretch it across the row and leave it transparent. */
  .touch footer .action.primary {
    flex: 1 0 auto; width: auto; height: auto; min-height: 48px; padding: 0 20px; margin: 0; border: 0; border-radius: 13px;
    background: var(--ink); color: var(--background, var(--ground)); box-shadow: none; font-size: 15px; font-weight: 600;
  }
  .touch footer .action.primary:disabled { opacity: .4; }
  @media (prefers-reduced-motion: no-preference) {
    .veil { animation: fade .2s ease-out both; }
    .house.touch { animation: sheet .28s cubic-bezier(.2, .8, .2, 1) both; }
  }
  @keyframes fade { from { opacity: 0; } }
  @keyframes sheet { from { transform: translateY(40px); opacity: 0; } }
  .htabs { display: flex; gap: 6px; padding: 8px 14px 6px; flex-wrap: nowrap; overflow-x: auto; scrollbar-width: none; border-bottom: 1px solid var(--divider, var(--stroke)); }
  .htabs::-webkit-scrollbar { display: none; }
  .htabs button { flex: 0 0 auto; display: inline-flex; align-items: center; gap: 3px; white-space: nowrap; padding: 4px 8px; border-radius: 999px; font-size: 11.5px; font-weight: 600; background: var(--surface); border: 1px solid var(--stroke); color: var(--dim); }
  .htabs button.on { background: var(--ink); color: var(--background); border-color: transparent; }
  .touch .htabs button { min-height: 44px; padding: 0 12px; font-size: 13px; }
  .empty-spot { opacity: .65; }
  .confirm-row { display: flex; gap: 6px; flex: none; }
  .confirm-row .action.primary {
    width: auto; height: auto; margin: 0; box-shadow: none;
    background: var(--ink); color: var(--background, var(--ground)); border-color: transparent;
  }
  .confirm-row .action.primary:disabled { opacity: .4; }
  .touch li:has(.confirm-row) .who b { grid-column: 2 / 4; }
  .touch li > .confirm-row {
    grid-area: 3 / 2 / 4 / 4; justify-self: start; flex-wrap: wrap; margin-top: 8px;
  }
</style>

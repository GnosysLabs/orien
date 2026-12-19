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
  import type { Label } from '../../labels.ts';
  import type { Act } from '../../services/messages.ts';
  import { zone, type PetState } from '../../services/pets.ts';
  import { problem } from '../messages/model.ts';
  import Orien from '../pets/Orien.svelte';
  import PetPay from '../pets/PetPay.svelte';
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
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));

  let view = $state.raw<PetState>();
  let busy = $state(false);
  let issue = $state('');
  let paying = $state(false);
  let moved = $state<string | null>();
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

<div class="house" role="dialog" aria-modal="false" aria-labelledby="house-title">
  <header>
    <House size={17}/>
    <h2 id="house-title">{t('Your house')}</h2>
    {#if view}<span class="count">{format('{0} of {1}', used, size)}</span>{/if}
    <button class="icon" aria-label={t('Close')} title={t('Close')} onclick={close}><Close size={16}/></button>
  </header>

  {#if !view}
    <p class="note" role="status">{issue ? tr(issue) : t('Loading…')}</p>
  {:else if !pet}
    <p class="note">{t('Adopt an Orien and it moves in here.')}</p>
  {:else}
    <ul>
      <li class="here">
        <span class="face"><Orien seed={pet.seed} stage={pet.stage} mood={pet.mood} outfit={pet.outfit} size={46} portrait label={pet.name ?? undefined}/></span>
        <span class="who">
          <b>{pet.name ?? t('An Orien egg')}</b>
          <small>{levelName(pet.stage)} · {t(moods[pet.mood] ?? 'Hungry')}</small>
        </span>
        <span class="tag"><Chat size={13}/>{t('With you in Messages')}</span>
      </li>
      {#each home as mate (mate.id)}
        <li>
          <span class="face"><Orien seed={mate.seed} stage={mate.stage} mood={mate.mood} size={46} portrait label={mate.name ?? undefined}/></span>
          <span class="who">
            <b>{mate.name ?? 'Orien'}</b>
            <small>{levelName(mate.stage)} · {t(moods[mate.mood] ?? 'Hungry')}</small>
          </span>
          <button class="action" disabled={busy || !pet.name} onclick={() => bring(mate.id)}>{t('Bring to Messages')}</button>
        </li>
      {/each}
      {#if egg != null && used < size}
        <li class="spot">
          <span class="face"><Orien size={30} egg="still"/></span>
          <span class="who">
            <b>{t('Adopt another Orien')}</b>
            <small>{view.free ? t('Free') : price(egg)} · {t('Hatches in Messages')}</small>
          </span>
          <button class="action" disabled={busy || !pet.name} onclick={() => paying = true}>{t('Adopt')}</button>
        </li>
      {:else if used >= size}
        <li class="spot full"><span class="who"><small>{t('Your house is full. Three Oriens live in a house.')}</small></span></li>
      {/if}
    </ul>
    {#if issue}<p class="alert" role="alert">{tr(issue)}</p>
    {:else if moved !== undefined}
      <p class="done" role="status">{format('{0} is with you in Messages now.', moved ?? 'Orien')}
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
</style>

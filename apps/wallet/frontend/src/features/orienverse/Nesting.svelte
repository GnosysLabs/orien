<script lang="ts">
  // Nesting, a page over the Orienverse like the adventure: the same glass
  // sheet, hairlines edge to edge and words on the gutter. Pair two of your
  // Oriens for an egg, hatch the ones that are ready, answer twin-egg
  // requests and choose who may send you one.
  import { onMount } from 'svelte';
  import Egg from '@lucide/svelte/icons/egg';
  import X from '@lucide/svelte/icons/x';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import Check from '@lucide/svelte/icons/check';
  import { display } from '../../preferences.svelte.ts';
  import type { Act } from '../../services/messages.ts';
  import { zone, type PetState } from '../../services/pets.ts';
  import Orien from '../pets/Orien.svelte';
  import { level, type Stage } from '../pets/orien.ts';
  import type { Outfit } from '../pets/outfits.ts';

  type Parent = { id: number; name: string | null; seed: number; stage: Stage; evo?: 0 | 1 | 2; outfit?: Outfit | null };
  type EggRow = { id: number; seed: number; parent_a: number; parent_b: number; created: number; hatch_at: number; ready: boolean };
  type Request = { id: number; direction: 'sent' | 'received'; from_owner: number; from_orien: number; to_owner: number; to_orien: number; status: string; expires: number };
  type Info = {
    eggs: EggRow[]; requests: Request[]; setting: 'anyone' | 'following' | 'nobody';
    houses: { count: number; max: number; size: number; used: number; price: number | null };
    costs: number[]; per_house: number;
  };

  let { act, close, touch = false }: { act: Act; close: () => void; touch?: boolean } = $props();
  const { t, tr, format, settings } = display();

  let info = $state.raw<Info>();
  let oriens = $state.raw<Parent[]>([]);
  let a = $state(0);
  let b = $state(0);
  let busy = $state(false);
  let notice = $state('');
  let problem = $state('');
  let loaded = $state(false);
  let disposed = false;

  const call = async (method: 'GET' | 'POST', path: string, body?: unknown) => {
    const invoke = (window as any).__TAURI__?.core?.invoke;
    if (!invoke) throw new Error('Nesting requires the Orien Wallet app.');
    return await invoke('market_call', { method, path, body: body ?? null });
  };
  const say = (e: any) => typeof e === 'string' ? e : e?.message || 'Something went wrong. Try again.';
  const named = (id: number) => oriens.find(o => o.id === id)?.name ?? t('Orien');

  async function load() {
    try {
      const [state, nest] = await Promise.all([
        act({ kind: 'pet', tz: zone(), open: false, lang: settings.language }) as Promise<PetState>,
        call('GET', '/pets/nest') as Promise<Info>,
      ]);
      if (disposed) return;
      const pet = state.pet;
      oriens = [
        ...(pet?.account != null ? [{ id: pet.account, name: pet.name, seed: pet.seed, stage: pet.stage, evo: pet.evo, outfit: pet.outfit } as Parent] : []),
        ...(state.home ?? []) as Parent[],
      ];
      info = nest;
      if (!oriens.some(o => o.id === a)) a = oriens[0]?.id ?? 0;
      if (!oriens.some(o => o.id === b) || b === a) b = oriens.find(o => o.id !== a)?.id ?? 0;
      problem = '';
    } catch (e) { if (!disposed) problem = say(e); }
    finally { if (!disposed) loaded = true; }
  }

  async function run(work: () => Promise<string | void>) {
    if (busy) return;
    busy = true; notice = '';
    try { const done = await work(); if (done) notice = done; await load(); }
    catch (e) { notice = say(e); }
    finally { busy = false; }
  }
  const pair = () => run(async () => { await call('POST', '/pets/nest', { a, b }); return 'Egg started! It hatches in 24 hours.'; });
  const hatch = (id: number) => run(async () => { await call('POST', `/pets/eggs/${id}/hatch`, {}); return 'Your new Orien hatched and moved into your house!'; });
  const respond = (id: number, action: 'accept' | 'decline') => run(async () => {
    await call('POST', `/pets/nest/requests/${id}/${action}`, {});
    return action === 'accept' ? 'Twin eggs started! Each hatches in 24 hours.' : 'Request declined.';
  });
  const setting = (value: Info['setting']) => run(async () => { await call('POST', '/pets/nest/setting', { setting: value }); });

  const left = (hatchAt: number) => {
    const secs = Math.max(0, hatchAt - Math.floor(Date.now() / 1000));
    if (!secs) return t('Ready!');
    const h = Math.floor(secs / 3600), m = Math.floor((secs % 3600) / 60);
    return h > 0 ? format('{0}h {1}m left', h, m) : format('{0}m left', m);
  };
  const choices: { value: Info['setting']; label: string }[] = [
    { value: 'anyone', label: 'Anyone' }, { value: 'following', label: 'People you follow' }, { value: 'nobody', label: 'Nobody' },
  ];

  function keys(event: KeyboardEvent) {
    if (event.key !== 'Escape' || event.defaultPrevented) return;
    event.preventDefault(); close();
  }
  onMount(() => {
    void load();
    addEventListener('keydown', keys);
    return () => { disposed = true; removeEventListener('keydown', keys); };
  });
</script>

{#snippet parent(label: string, chosen: number, other: number, pick: (id: number) => void)}
  <section class="side" aria-label={label}>
    <h4>{label}</h4>
    <ul>
      {#each oriens as o (o.id)}
        <li>
          <button class="row" class:on={chosen === o.id} disabled={other === o.id} aria-pressed={chosen === o.id} onclick={() => pick(o.id)}>
            <Orien seed={o.seed} stage={o.stage} evo={o.evo} outfit={o.outfit} size={44} portrait/>
            <span class="who"><b>{o.name ?? t('Orien')}</b><small>{t(level(o.stage))}</small></span>
            {#if chosen === o.id}<Check size={16}/>{/if}
          </button>
        </li>
      {/each}
    </ul>
  </section>
{/snippet}

<section class="nest" class:touch aria-label={t('Nesting')}>
  <div class="veil"></div>
  <div class="sheet">
    {#if touch}
      <div class="navbar">
        <button class="icon leave" aria-label={t('Back')} onclick={close}><ChevronLeft size={26}/></button>
        <h2>{t('Nesting')}</h2>
      </div>
    {:else}
      <header>
        <span class="crest"><Egg size={20}/></span>
        <div class="title">
          <h2>{t('Nesting')}</h2>
          <p>{t('Pair two of your Oriens and a new egg starts to grow. It hatches in 24 hours and the little one moves into your house.')}</p>
        </div>
        <button class="icon close" aria-label={t('Close')} title={t('Close')} onclick={close}><X size={18}/></button>
      </header>
    {/if}
    {#if touch}<p class="intro">{t('Pair two of your Oriens and a new egg starts to grow. It hatches in 24 hours and the little one moves into your house.')}</p>{/if}

    {#if !loaded || problem}
      <div class="empty" role="status">
        {#if problem}<p>{tr(problem)}</p><button class="action" onclick={() => { problem = ''; loaded = false; void load(); }}>{t('Try again')}</button>
        {:else}{t('Loading…')}{/if}
      </div>
    {:else}
      <div class="today">
        <span class="figure">{format('{0} of {1} spots', info?.houses.used ?? 0, info?.houses.size ?? 3)}</span>
        <span class="caption">{format('{0} of {1} houses', info?.houses.count ?? 1, info?.houses.max ?? 4)}</span>
        {#if notice}<span class="notice" role="status">{tr(notice)}</span>{/if}
      </div>
      <div class="body">
        <div class="main">
          {#if oriens.length >= 2}
            <div class="pairing">
              {@render parent(t('First parent'), a, b, id => a = id)}
              {@render parent(t('Second parent'), b, a, id => b = id)}
            </div>
            <div class="go">
              <p>{t('Both parents need Local level (7 fed days) and today’s meal. Each nest costs more than the last.')}
                {#if info?.costs?.length}<b>{info.costs.map(c => c).join(' → ')} {t('Rays')}</b>{/if}</p>
              <button class="action primary" disabled={busy || !a || !b || a === b} onclick={pair}>
                <Egg size={17}/>{t('Nest')} · {named(a)} + {named(b)}
              </button>
            </div>
          {:else}
            <div class="empty"><p>{t('Adopt or hatch at least two Oriens to nest them together.')}</p></div>
          {/if}
        </div>
        <aside class="side-col">
          <section>
            <h4>{t('Eggs')}</h4>
            {#if info?.eggs.length}
              <ul>
                {#each info.eggs as egg (egg.id)}
                  <li class="egg">
                    <Orien size={40} egg={egg.ready ? 'w2' : 'idle'}/>
                    <span class="who"><b>{t('Nested egg')}</b><small>{left(egg.hatch_at)}</small></span>
                    {#if egg.ready}<button class="action primary" disabled={busy} onclick={() => hatch(egg.id)}>{t('Hatch')}</button>{/if}
                  </li>
                {/each}
              </ul>
            {:else}<p class="none">{t('No eggs growing right now.')}</p>{/if}
          </section>
          {#if info?.requests.length}
            <section>
              <h4>{t('Twin-egg requests')}</h4>
              <ul>
                {#each info.requests as r (r.id)}
                  <li class="egg">
                    <span class="who">
                      <b>{r.direction === 'received' ? t('Incoming twin-egg request') : t('Sent twin-egg request')}</b>
                      <small>{named(r.direction === 'received' ? r.to_orien : r.from_orien)}</small>
                    </span>
                    {#if r.direction === 'received'}
                      <button class="action primary" disabled={busy} onclick={() => respond(r.id, 'accept')}>{t('Accept')}</button>
                      <button class="action" disabled={busy} onclick={() => respond(r.id, 'decline')}>{t('Decline')}</button>
                    {/if}
                  </li>
                {/each}
              </ul>
            </section>
          {/if}
          {#if info}
            <section>
              <h4>{t('Who can send you twin-egg requests')}</h4>
              <div class="seg" role="radiogroup" aria-label={t('Twin-egg requests')}>
                {#each choices as c}
                  <button role="radio" aria-checked={info.setting === c.value} class:on={info.setting === c.value} disabled={busy} onclick={() => setting(c.value)}>{t(c.label as any)}</button>
                {/each}
              </div>
            </section>
          {/if}
        </aside>
      </div>
    {/if}
  </div>
</section>

<style>
  .nest { grid-row: 2; grid-column: 1; position: relative; z-index: 4; min-height: 0; margin-left: var(--inset, 0px);
    display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); }
  .veil { position: absolute; inset: 0; background: color-mix(in srgb, var(--background) 76%, transparent);
    -webkit-backdrop-filter: blur(9px) saturate(1.05); backdrop-filter: blur(9px) saturate(1.05); }
  .sheet { --gutter: clamp(18px, 2.4vw, 34px); position: relative; min-height: 0; display: grid; grid-template-rows: auto auto minmax(0, 1fr); overflow: hidden; }
  header { display: flex; align-items: flex-start; gap: 14px; padding: 18px var(--gutter) 16px; border-bottom: 1px solid var(--stroke); }
  .crest { flex: none; width: 38px; height: 38px; display: grid; place-items: center; border-radius: 11px; color: #3b2a14;
    background: linear-gradient(150deg, #fff0cd, #ffcf8a); }
  .title { flex: 1; min-width: 0; display: grid; gap: 4px; }
  h2 { font-size: 21px; line-height: 1.2; font-weight: 680; letter-spacing: -.028em; }
  .title p { color: var(--dim); font-size: 13.5px; line-height: 1.45; max-width: 78ch; }
  .close { flex: none; width: 34px; height: 34px; border-radius: 50%; background: var(--surface); }
  .empty { display: grid; place-content: center; justify-items: center; gap: 12px; padding: 40px var(--gutter); color: var(--dim); text-align: center; }
  .today { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 26px; padding: 12px var(--gutter); border-bottom: 1px solid var(--stroke); font-size: 13px; }
  .figure { font-weight: 640; font-variant-numeric: tabular-nums; }
  .caption { color: var(--dim); }
  .notice { color: color-mix(in srgb, #ffb35c 70%, var(--ink)); }
  .body { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(320px, 1fr); min-height: 0; }
  .main { overflow-y: auto; min-height: 0; }
  .pairing { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .pairing .side + .side { border-inline-start: 1px solid var(--stroke); }
  h4 { font-size: 12.5px; font-weight: 600; color: var(--dim); margin: 0; padding: 14px var(--gutter) 10px; }
  ul { list-style: none; margin: 0; padding: 0; }
  .row { width: 100%; display: flex; align-items: center; gap: 12px; padding: 9px var(--gutter); border: 0; border-top: 1px solid var(--stroke);
    background: none; color: var(--ink); text-align: start; font: inherit; cursor: pointer; }
  .row:hover:enabled { background: color-mix(in srgb, var(--ink) 5%, transparent); }
  .row.on { background: color-mix(in srgb, #ffcf6a 13%, transparent); box-shadow: inset 3px 0 0 #ffcf6a; }
  .row:disabled { opacity: .4; cursor: default; }
  .who { flex: 1; min-width: 0; display: grid; gap: 2px; }
  .who b { font-size: 13.5px; font-weight: 640; overflow-wrap: anywhere; }
  .who small { font-size: 12px; color: var(--dim); }
  .go { display: grid; gap: 12px; justify-items: start; padding: 16px var(--gutter) 22px; border-top: 1px solid var(--stroke); }
  .go p { color: var(--dim); font-size: 13px; line-height: 1.45; }
  .go p b { display: block; margin-top: 4px; color: var(--ink); font-weight: 640; font-variant-numeric: tabular-nums; }
  .go .action { display: inline-flex; align-items: center; gap: 8px; }
  .side-col { border-inline-start: 1px solid var(--stroke); overflow-y: auto; min-height: 0; }
  .side-col section + section { border-top: 1px solid var(--stroke); margin-top: 6px; }
  .egg { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; padding: 9px var(--gutter); border-top: 1px solid var(--stroke); }
  .none { padding: 0 var(--gutter) 14px; color: var(--dim); font-size: 13px; }
  .seg { display: grid; border-top: 1px solid var(--stroke); }
  .seg button { display: flex; align-items: center; padding: 10px var(--gutter); border: 0; border-bottom: 1px solid var(--stroke); background: none; color: var(--dim);
    font: inherit; font-size: 13px; text-align: start; cursor: pointer; }
  .seg button.on { color: var(--ink); font-weight: 620; background: color-mix(in srgb, #ffcf6a 13%, transparent); box-shadow: inset 3px 0 0 #ffcf6a; }

  /* ---- On a phone: the whole screen, one column, lines edge to edge ---- */
  .touch { position: fixed; inset: 0; z-index: 4; margin: 0; }
  .touch .veil { background: color-mix(in srgb, var(--background) 84%, transparent); }
  .touch .sheet { --gutter: 18px; height: 100%; display: flex; flex-direction: column; overflow: hidden auto; overscroll-behavior: contain; }
  .touch .sheet > * { flex-shrink: 0; }
  .navbar { position: sticky; top: 0; z-index: 2; display: flex; align-items: center; gap: 2px; min-height: calc(var(--safe-top, 0px) + 52px);
    padding: var(--safe-top, 0px) var(--gutter) 0 4px; border-bottom: 1px solid var(--stroke);
    background: color-mix(in srgb, var(--background) 92%, transparent); -webkit-backdrop-filter: blur(20px) saturate(1.3); backdrop-filter: blur(20px) saturate(1.3); }
  .navbar h2 { flex: 1; min-width: 0; padding: 9px 0; font-size: 17px; line-height: 1.25; font-weight: 640; letter-spacing: -.024em; }
  .leave { flex: none; color: var(--ink); }
  .intro { padding: 14px var(--gutter); color: var(--dim); font-size: 14px; line-height: 1.45; border-bottom: 1px solid var(--stroke); }
  .touch .body { display: block; }
  .touch .side-col { border-inline-start: 0; border-top: 1px solid var(--stroke); padding-bottom: var(--safe-bottom, 0px); }
  .touch .pairing { grid-template-columns: 1fr; }
  .touch .pairing .side + .side { border-inline-start: 0; border-top: 1px solid var(--stroke); }
  .touch .row { min-height: 52px; }
  .touch .go .action { width: 100%; justify-content: center; min-height: 44px; }
  @media (max-width: 760px) {
    .body { display: block; overflow-y: auto; }
    .side-col { border-inline-start: 0; border-top: 1px solid var(--stroke); }
    .pairing { grid-template-columns: 1fr; }
    .pairing .side + .side { border-inline-start: 0; border-top: 1px solid var(--stroke); }
  }
</style>

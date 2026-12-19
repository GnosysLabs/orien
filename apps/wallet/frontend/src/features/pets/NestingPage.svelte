<script lang="ts">
  import { onMount } from 'svelte';
  import X from '@lucide/svelte/icons/x';
  import ChevronLeft from '@lucide/svelte/icons/chevron-left';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Plus from '@lucide/svelte/icons/plus';
  import Check from '@lucide/svelte/icons/check';
  import Heart from '@lucide/svelte/icons/heart';
  import Orien from '../pets/Orien.svelte';
  import type { Evo, Stage } from '../pets/orien.ts';
  import type { Outfit } from '../pets/outfits.ts';
  import { zone, type PetState } from '../../services/pets.ts';
  import { display } from '../../preferences.svelte.ts';
  import type { Act } from '../../services/messages.ts';
  import Ray from '../../components/Ray.svelte';

  type Egg = { id: number; seed: number; parent_a: number; parent_b: number; created: number; hatch_at: number; ready: boolean };
  type NestRequest = { id: number; direction: 'sent' | 'received'; from_owner: number; from_orien: number; to_owner: number; to_orien: number; status: string; expires: number };
  type NestInfo = {
    eggs: Egg[];
    requests: NestRequest[];
    setting: 'anyone' | 'following' | 'nobody';
    houses: { count: number; max: number; size: number; used: number; price: number | null };
    costs: number[];
    per_house: number;
  };
  type SimpleOrien = { id: number; name: string | null; seed: number; stage: Stage; evo?: Evo; outfit?: Outfit | null; fed_days?: number; fed_today?: boolean };

  const NEST_COSTS = [30, 45, 70, 100, 150];

  let { act, close, changed, touch = false }: {
    act: Act;
    close: () => void;
    changed?: () => void;
    touch?: boolean;
  } = $props();

  const { settings } = display();
  let info = $state<NestInfo | null>(null);
  let petView = $state<PetState | null>(null);
  let a = $state<number>(0);
  let b = $state<number>(0);
  let busy = $state(false);
  let ok = $state(false);
  let notice = $state('');

  const oriens = $derived.by<SimpleOrien[]>(() => {
    if (!petView) return [];
    const list: SimpleOrien[] = [];
    if (petView.pet?.account != null) {
      list.push({
        id: petView.pet.account,
        name: petView.pet.name,
        seed: petView.pet.seed,
        stage: petView.pet.stage,
        evo: petView.pet.evo,
        outfit: petView.pet.outfit,
        fed_days: petView.pet.fed_days,
        fed_today: petView.pet.fed_today,
      });
    }
    for (const h of petView.home ?? []) {
      list.push({
        id: h.id, name: h.name, seed: h.seed, stage: h.stage, evo: h.evo,
        outfit: h.outfit, fed_days: h.fed_days, fed_today: h.fed_today,
      });
    }
    return list;
  });

  const parentA = $derived(oriens.find(o => o.id === a) ?? null);
  const parentB = $derived(oriens.find(o => o.id === b) ?? null);

  async function invokeMarket(method: 'GET' | 'POST', path: string, body?: unknown) {
    const invoke = (window as any).__TAURI__?.core?.invoke;
    if (!invoke) throw new Error('Nesting requires the Orien Wallet app.');
    return await invoke('market_call', { method, path, body: body ?? null });
  }

  async function load() {
    try {
      const [pv, ni] = await Promise.all([
        act({ kind: 'pet', tz: zone(), open: false, lang: settings.language }),
        invokeMarket('GET', '/pets/nest') as Promise<NestInfo>,
      ]);
      petView = pv;
      info = ni;
      if (!a && oriens[0]) a = oriens[0].id;
      if (!b && oriens[1]) b = oriens[1].id;
    } catch (e: any) {
      ok = false;
      notice = String(e?.message ?? e);
    }
  }

  onMount(() => {
    void load();
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') close(); };
    addEventListener('keydown', key);
    return () => removeEventListener('keydown', key);
  });

  async function pair() {
    if (!a || !b || a === b || busy) return;
    busy = true; notice = ''; ok = false;
    try {
      await invokeMarket('POST', '/pets/nest', { a, b });
      ok = true;
      notice = 'Egg started! It will hatch in 24 hours into a free spot in your houses.';
      await load();
      changed?.();
    } catch (e: any) {
      notice = String(e?.message ?? e);
    } finally { busy = false; }
  }

  async function hatch(id: number) {
    if (busy) return;
    busy = true; notice = ''; ok = false;
    try {
      await invokeMarket('POST', `/pets/eggs/${id}/hatch`, {});
      ok = true;
      notice = 'Your new Orien hatched and moved into your houses!';
      await load();
      changed?.();
    } catch (e: any) {
      notice = String(e?.message ?? e);
    } finally { busy = false; }
  }

  async function respond(id: number, action: 'accept' | 'decline') {
    if (busy) return;
    busy = true; notice = ''; ok = false;
    try {
      await invokeMarket('POST', `/pets/nest/requests/${id}/${action}`, {});
      ok = true;
      notice = action === 'accept' ? 'Twin eggs started! Each hatches in 24 hours.' : 'Request declined.';
      await load();
      changed?.();
    } catch (e: any) {
      notice = String(e?.message ?? e);
    } finally { busy = false; }
  }

  async function setSetting(setting: 'anyone' | 'following' | 'nobody') {
    if (busy) return;
    busy = true; notice = ''; ok = false;
    try {
      await invokeMarket('POST', '/pets/nest/setting', { setting });
      if (info) info = { ...info, setting };
      ok = true;
      notice = 'Privacy setting saved.';
    } catch (e: any) {
      notice = String(e?.message ?? e);
    } finally { busy = false; }
  }

  const timeLeft = (hatchAt: number) => {
    const secs = Math.max(0, hatchAt - Math.floor(Date.now() / 1000));
    if (secs === 0) return 'Ready to hatch!';
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    return h > 0 ? `${h}h ${m}m left` : `${m}m left`;
  };
</script>

<section class="nest-page" class:touch aria-label="Nesting">
  <div class="veil"></div>
  <div class="sheet">
    {#if touch}
      <!-- A phone's own top bar, as the adventure has: back to the village. -->
      <div class="navbar">
        <button class="icon leave" aria-label="Back" onclick={close}><ChevronLeft size={26}/></button>
        <h2>Nesting</h2>
      </div>
      <p class="intro">Pair two Local-level Oriens for an egg — hidden genes carry through, with a 1% Starborn mutation chance per part.</p>
    {:else}
      <header>
        <span class="crest"><Heart size={20}/></span>
        <div class="title">
          <h2>Nesting</h2>
          <p>Pair two Local-level Oriens for an egg — hidden genes carry through, with a 1% Starborn mutation chance per part.</p>
        </div>
        <button class="icon close" aria-label="Close" title="Close" onclick={close}><X size={18}/></button>
      </header>
    {/if}

    <div class="today">
      {#if info}
        <span class="figure">{info.houses.used} / {info.houses.size} spots</span>
        <span class="caption">{info.houses.count}/{info.houses.max} houses</span>
      {/if}
      <span class="rules">
        <span class="rchip">Local+ (7 fed days)</span>
        <span class="rchip">Fed today</span>
        <span class="rchip">3-day rest</span>
        <span class="rchip">24h hatch</span>
        <span class="rchip"><Sparkles size={13}/>1% Starborn</span>
      </span>
      {#if notice}
        <p class="banner-note" class:ok role="status">{#if ok}<Check size={15}/>{/if}{notice}</p>
      {/if}
    </div>

    <div class="body">
      <!-- Parent pairing stage -->
      <section class="stage-card">
        <h3>Pair two of your Oriens</h3>
        {#if oriens.length >= 2}
          <div class="stage">
            <div class="parent-box">
              {#if parentA}
                <Orien seed={parentA.seed} stage={parentA.stage} evo={parentA.evo ?? 0} outfit={parentA.outfit} size={96} portrait/>
              {/if}
              <select bind:value={a} aria-label="First parent">
                {#each oriens as o (o.id)}
                  <option value={o.id}>{o.name ?? 'Orien'} · {o.stage}</option>
                {/each}
              </select>
            </div>
            <div class="bridge">
              <span class="plus"><Plus size={18}/></span>
              <Orien size={52} egg="idle"/>
            </div>
            <div class="parent-box">
              {#if parentB}
                <Orien seed={parentB.seed} stage={parentB.stage} evo={parentB.evo ?? 0} outfit={parentB.outfit} size={96} portrait/>
              {/if}
              <select bind:value={b} aria-label="Second parent">
                {#each oriens as o (o.id)}
                  <option value={o.id}>{o.name ?? 'Orien'} · {o.stage}</option>
                {/each}
              </select>
            </div>
          </div>
          <div class="stage-foot">
            <div class="ladder-mini">
              {#each NEST_COSTS as cost, i}
                <span>#{i + 1}: <Ray size={12}/>{cost}</span>
              {/each}
            </div>
            <button class="action primary big-nest" disabled={busy || !a || !b || a === b} onclick={pair}>
              <Heart size={15}/>{busy ? 'Starting…' : 'Start nesting'}
            </button>
          </div>
        {:else}
          <div class="empty-box">
            <Orien size={64} egg="idle"/>
            <b>Adopt or hatch at least two Oriens</b>
            <p>Once you have two Oriens in your houses (at Local level and fed today), you can pair them right here.</p>
          </div>
        {/if}
      </section>

      <div class="side-col">
        <!-- Waiting eggs -->
        <section class="card">
          <h3>Waiting eggs</h3>
          {#if info?.eggs.length}
            <ul class="list">
              {#each info.eggs as egg (egg.id)}
                <li>
                  <Orien size={42} egg={egg.ready ? 'w2' : 'idle'}/>
                  <span class="grow">
                    <b>Nested egg #{egg.id}</b>
                    <small>{timeLeft(egg.hatch_at)}</small>
                  </span>
                  {#if egg.ready}
                    <button class="action primary tiny" disabled={busy} onclick={() => hatch(egg.id)}>Hatch</button>
                  {/if}
                </li>
              {/each}
            </ul>
          {:else}
            <p class="muted">No eggs waiting right now.</p>
          {/if}
        </section>

        <!-- Twin-egg requests + Privacy -->
        <section class="card">
          <div class="card-head">
            <h3>Twin-egg requests</h3>
            {#if info}
              <select class="privacy" aria-label="Twin-egg privacy" value={info.setting}
                onchange={e => setSetting((e.currentTarget as HTMLSelectElement).value as any)} disabled={busy}>
                <option value="anyone">Anyone can ask</option>
                <option value="following">Following only</option>
                <option value="nobody">Nobody</option>
              </select>
            {/if}
          </div>
          {#if info?.requests.length}
            <ul class="list">
              {#each info.requests as r (r.id)}
                <li>
                  <span class="grow">
                    <b>{r.direction === 'received' ? 'Incoming twin-egg request' : 'Sent request'}</b>
                    <small>Orien #{r.from_orien} + #{r.to_orien}</small>
                  </span>
                  {#if r.direction === 'received'}
                    <button class="action primary tiny" disabled={busy} onclick={() => respond(r.id, 'accept')}>Accept</button>
                    <button class="action tiny" disabled={busy} onclick={() => respond(r.id, 'decline')}>Decline</button>
                  {/if}
                </li>
              {/each}
            </ul>
          {:else}
            <p class="muted">No pending twin-egg requests. Each owner pays only their own Orien’s step — no Rays move between people.</p>
          {/if}
        </section>
      </div>
    </div>
  </div>
</section>

<style>
  /* A page of the Orienverse, as the adventure is: it takes the village's room and sits on the same glass,
     the village softened behind it. Nothing is boxed; sections are parted by hairlines. */
  .nest-page { grid-row: 2; grid-column: 1; position: relative; z-index: 4; min-height: 0; margin-left: var(--inset, 0px);
    display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); }
  .veil { position: absolute; inset: 0; background: color-mix(in srgb, var(--background) 76%, transparent);
    -webkit-backdrop-filter: blur(9px) saturate(1.05); backdrop-filter: blur(9px) saturate(1.05); }
  .sheet { --gutter: clamp(18px, 2.4vw, 34px); position: relative; min-height: 0; display: grid; grid-template-rows: auto auto minmax(0, 1fr); overflow: hidden; }
  header { display: flex; align-items: flex-start; gap: 14px; padding: 18px var(--gutter) 16px; border-bottom: 1px solid var(--stroke); }
  .crest { flex: none; width: 38px; height: 38px; display: grid; place-items: center; border-radius: 11px; color: #4a2030;
    background: linear-gradient(150deg, #fff0f4, #ffc6d6); }
  .title { flex: 1; min-width: 0; display: grid; gap: 4px; }
  h2 { margin: 0; font-size: 21px; line-height: 1.2; font-weight: 680; letter-spacing: -.028em; }
  .title p { margin: 0; color: var(--dim); font-size: 13.5px; line-height: 1.45; max-width: 78ch; }
  .close { flex: none; width: 34px; height: 34px; border-radius: 50%; background: var(--surface); }

  .today { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 22px; padding: 12px var(--gutter); border-bottom: 1px solid var(--stroke); font-size: 13px; }
  .figure { font-weight: 640; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .caption { color: var(--dim); white-space: nowrap; }
  .rules { display: flex; flex-wrap: wrap; gap: 6px; }
  .rchip { display: inline-flex; align-items: center; gap: 5px; padding: 3px 9px; border-radius: 999px; font-size: 11.5px; font-weight: 600;
    border: 1px solid var(--stroke); color: var(--dim); }
  .banner-note { flex-basis: 100%; display: flex; align-items: center; gap: 7px; margin: 0; font-size: 13px; line-height: 1.4;
    color: color-mix(in srgb, #ffb35c 70%, var(--ink)); }
  .banner-note.ok { color: color-mix(in srgb, #4fd8b8 70%, var(--ink)); }

  .body { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(320px, 1fr); min-height: 0; overflow-y: auto; }
  .stage-card { display: grid; align-content: start; gap: 16px; padding: 18px var(--gutter) 22px; }
  .side-col { border-inline-start: 1px solid var(--stroke); min-height: 0; }
  .card { display: grid; gap: 12px; padding: 18px var(--gutter); }
  .card + .card { border-top: 1px solid var(--stroke); }
  h3 { margin: 0; font-size: 14.5px; font-weight: 680; }
  .stage { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); align-items: center; gap: 14px; }
  .parent-box { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 6px 0; }
  .parent-box select, .privacy { padding: 6px 10px; border-radius: 9px; background: transparent; border: 1px solid var(--stroke); color: var(--ink); font-size: 12.5px; }
  .parent-box select { width: 100%; max-width: 240px; }
  .bridge { display: flex; flex-direction: column; align-items: center; gap: 6px; }
  .plus { width: 32px; height: 32px; border-radius: 50%; display: grid; place-items: center; background: #ffe0e8; color: #4a2030; }
  .stage-foot { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px; padding-top: 14px; border-top: 1px solid var(--stroke); }
  .ladder-mini { display: flex; flex-wrap: wrap; gap: 6px; font-size: 11.5px; color: var(--dim); }
  .ladder-mini span { display: inline-flex; align-items: center; gap: 3px; padding: 3px 8px; border-radius: 999px; border: 1px solid var(--stroke); }
  .big-nest { display: inline-flex; align-items: center; gap: 6px; padding: 9px 18px; border-radius: 11px; background: #ffe0e8; color: #4a2030; font-weight: 700; border: 1px solid #4a203033; }
  .big-nest:disabled { opacity: .45; }

  .empty-box { display: flex; flex-direction: column; align-items: center; text-align: center; gap: 6px; padding: 18px 0; }
  .empty-box b { font-size: 14.5px; }
  .empty-box p { margin: 0; font-size: 12.5px; color: var(--dim); max-width: 44ch; line-height: 1.5; }

  .card-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap; }
  .list { list-style: none; margin: 0 calc(var(--gutter) * -1); padding: 0; }
  .list li { display: flex; align-items: center; gap: 10px; padding: 9px var(--gutter); border-top: 1px solid var(--stroke); }
  .list li:last-child { border-bottom: 1px solid var(--stroke); }
  .grow { flex: 1; min-width: 0; display: grid; }
  .grow b { font-size: 13px; }
  .grow small { font-size: 12px; color: var(--dim); }
  .muted { margin: 0; font-size: 12.5px; color: var(--dim); line-height: 1.5; }

  @media (max-width: 760px) {
    .body { display: block; }
    .side-col { border-inline-start: 0; border-top: 1px solid var(--stroke); }
  }

  /* ---- On a phone: the whole screen, one column, lines edge to edge, as the adventure ---- */
  .touch { position: fixed; inset: 0; z-index: 4; margin: 0; }
  .touch .veil { background: color-mix(in srgb, var(--background) 84%, transparent); }
  .touch .sheet { --gutter: 18px; height: 100%; display: flex; flex-direction: column; overflow: hidden auto; overscroll-behavior: contain; }
  .touch .sheet > * { flex-shrink: 0; }
  .navbar { position: sticky; top: 0; z-index: 2; display: flex; align-items: center; gap: 2px; min-height: calc(var(--safe-top, 0px) + 52px);
    padding: var(--safe-top, 0px) var(--gutter) 0 4px; border-bottom: 1px solid var(--stroke);
    background: color-mix(in srgb, var(--background) 92%, transparent); -webkit-backdrop-filter: blur(20px) saturate(1.3); backdrop-filter: blur(20px) saturate(1.3); }
  .navbar h2 { flex: 1; min-width: 0; padding: 9px 0; font-size: 17px; line-height: 1.25; font-weight: 640; letter-spacing: -.024em; }
  .leave { flex: none; color: var(--ink); }
  .intro { margin: 0; padding: 14px var(--gutter); color: var(--dim); font-size: 14px; line-height: 1.45; border-bottom: 1px solid var(--stroke); }
  .touch .body { display: block; overflow: visible; }
  .touch .stage { grid-template-columns: 1fr auto 1fr; gap: 8px; }
  .touch .side-col { border-inline-start: 0; border-top: 1px solid var(--stroke); padding-bottom: var(--safe-bottom, 0px); }
  .touch .big-nest { width: 100%; justify-content: center; min-height: 44px; }
</style>

<script lang="ts">
  import { onMount } from 'svelte';
  import Orien from './Orien.svelte';
  import type { Stage } from './orien.ts';
  import type { Outfit } from './outfits.ts';

  type SimpleOrien = { id: number; name: string | null; seed: number; stage: Stage; evo?: 0 | 1 | 2; outfit?: Outfit | null };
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

  let { oriens = [], call, onChange }: {
    oriens: SimpleOrien[];
    call: (method: 'GET' | 'POST', path: string, body?: unknown) => Promise<any>;
    onChange?: () => void;
  } = $props();

  let info = $state<NestInfo | null>(null);
  let a = $state<number>(0);
  let b = $state<number>(0);
  let busy = $state(false);
  let notice = $state('');

  async function load() {
    try {
      info = await call('GET', '/pets/nest') as NestInfo;
      if (!a && oriens[0]) a = oriens[0].id;
      if (!b && oriens[1]) b = oriens[1].id;
    } catch (e: any) {
      notice = e?.message || 'Could not load nesting.';
    }
  }

  onMount(() => { void load(); });

  async function pair() {
    if (!a || !b || a === b || busy) return;
    busy = true;
    notice = '';
    try {
      await call('POST', '/pets/nest', { a, b });
      notice = 'Egg started! It hatches in 24 hours.';
      await load();
      onChange?.();
    } catch (e: any) {
      notice = e?.message || 'Could not start nesting.';
    } finally { busy = false; }
  }

  async function hatch(id: number) {
    if (busy) return;
    busy = true;
    notice = '';
    try {
      await call('POST', `/pets/eggs/${id}/hatch`, {});
      notice = 'Your new Orien hatched and moved into your house!';
      await load();
      onChange?.();
    } catch (e: any) {
      notice = e?.message || 'Could not hatch egg.';
    } finally { busy = false; }
  }

  async function respond(id: number, action: 'accept' | 'decline') {
    if (busy) return;
    busy = true;
    notice = '';
    try {
      await call('POST', `/pets/nest/requests/${id}/${action}`, {});
      notice = action === 'accept' ? 'Twin eggs started! Each hatches in 24 hours.' : 'Request declined.';
      await load();
      onChange?.();
    } catch (e: any) {
      notice = e?.message || 'Action failed.';
    } finally { busy = false; }
  }

  async function setSetting(setting: 'anyone' | 'following' | 'nobody') {
    if (busy) return;
    busy = true;
    notice = '';
    try {
      await call('POST', '/pets/nest/setting', { setting });
      if (info) info = { ...info, setting };
    } catch (e: any) {
      notice = e?.message || 'Could not update setting.';
    } finally { busy = false; }
  }

  const timeLeft = (hatchAt: number) => {
    const secs = Math.max(0, hatchAt - Math.floor(Date.now() / 1000));
    if (secs === 0) return 'Ready!';
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    return h > 0 ? `${h}h ${m}m left` : `${m}m left`;
  };
</script>

<section class="nesting" aria-label="Nesting">
  <div class="head">
    <h3>Nesting</h3>
    {#if info}
      <small>{info.houses.used} / {info.houses.size} spots · {info.houses.count} / {info.houses.max} houses</small>
    {/if}
  </div>

  {#if notice}<p class="note" role="status">{notice}</p>{/if}

  {#if oriens.length >= 2}
    <div class="pair">
      <select bind:value={a} aria-label="First parent">
        {#each oriens as o (o.id)}<option value={o.id}>{o.name ?? 'Orien'}</option>{/each}
      </select>
      <span>+</span>
      <select bind:value={b} aria-label="Second parent">
        {#each oriens as o (o.id)}<option value={o.id}>{o.name ?? 'Orien'}</option>{/each}
      </select>
      <button class="action primary tiny" disabled={busy || !a || !b || a === b} onclick={pair}>Nest</button>
    </div>
    <small class="hint">Both parents need Local level (7 fed days) and today’s meal. Cost rises per nest: 30 → 45 → 70 → 100 → 150 Rays each.</small>
  {:else}
    <p class="hint">Adopt or hatch at least two Oriens to nest them together.</p>
  {/if}

  {#if info?.eggs.length}
    <ul class="eggs">
      {#each info.eggs as egg (egg.id)}
        <li>
          <Orien size={32} egg={egg.ready ? 'w2' : 'idle'}/>
          <span class="grow"><b>Nested egg</b><small>{timeLeft(egg.hatch_at)}</small></span>
          {#if egg.ready}
            <button class="action primary tiny" disabled={busy} onclick={() => hatch(egg.id)}>Hatch</button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if info?.requests.length}
    <ul class="reqs">
      {#each info.requests as r (r.id)}
        <li>
          <span class="grow">
            <b>{r.direction === 'received' ? 'Incoming twin-egg request' : 'Sent twin-egg request'}</b>
            <small>Orien #{r.from_orien} + #{r.to_orien}</small>
          </span>
          {#if r.direction === 'received'}
            <button class="action primary tiny" disabled={busy} onclick={() => respond(r.id, 'accept')}>Accept</button>
            <button class="action tiny" disabled={busy} onclick={() => respond(r.id, 'decline')}>Decline</button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if info}
    <label class="privacy">
      <span>Twin-egg requests</span>
      <select value={info.setting} onchange={e => setSetting((e.currentTarget as HTMLSelectElement).value as any)} disabled={busy}>
        <option value="anyone">Anyone</option>
        <option value="following">People you follow</option>
        <option value="nobody">Nobody</option>
      </select>
    </label>
  {/if}
</section>

<style>
  .nesting { display: grid; gap: 10px; padding: 14px var(--gutter, 18px); border-top: 1px solid var(--divider, var(--stroke)); }
  .head { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; }
  h3 { font-size: 13.5px; font-weight: 650; margin: 0; }
  small, .hint { font-size: 12px; color: var(--dim); line-height: 1.4; }
  .note { font-size: 12.5px; color: var(--ink); margin: 0; padding: 6px 10px; border-radius: 8px; background: var(--surface); border: 1px solid var(--stroke); }
  .pair { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
  select { flex: 1; min-width: 96px; padding: 5px 8px; border-radius: 8px; background: var(--surface); border: 1px solid var(--stroke); color: var(--ink); font-size: 12.5px; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
  li { display: flex; align-items: center; gap: 10px; padding: 8px 10px; border-radius: 10px; background: var(--surface); border: 1px solid var(--stroke); }
  .grow { flex: 1; min-width: 0; display: grid; }
  .grow b { font-size: 13px; }
  .privacy { display: flex; align-items: center; justify-content: space-between; gap: 10px; font-size: 12.5px; color: var(--dim); }
  .privacy select { flex: 0 0 auto; }
</style>

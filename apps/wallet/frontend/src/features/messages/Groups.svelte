<script lang="ts">
  import UserLabel from './UserLabel.svelte';
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sign from '../looks/Sign.svelte';
  import type { Act, Messenger, Person, Thread, ThreadRow } from '../../services/messages.ts';
  import Avatar from './Avatar.svelte';

  let { page, viewer, client, picture, act, create, busy, run, close, changed, profile }: {
    page?: Thread; viewer: number; client: Messenger; picture: Messenger['picture']; act: Act;
    create: boolean; busy: boolean; run: (fn: () => Promise<void>) => void;
    close: () => void; changed: (remove?: boolean, created?: ThreadRow) => Promise<void>;
    profile: (person: Person) => void;
  } = $props();
  const { t } = display();
  const group = $derived(create ? undefined : page?.group);
  const members = $derived(create ? [] : page?.members ?? []);
  let name = $state(untrack(() => group?.name ?? ''));
  const title = $derived(name.trim().replace(/\s+/g, ' '));
  const valid = $derived(!!title && Array.from(title).length <= 40);
  let term = $state('');
  let results = $state.raw<Person[]>([]);
  let picked = $state.raw<Person[]>([]);
  let finding = $state(false);
  let failed = $state(false);
  let armed = $state<number>();
  const available = $derived(results.filter(p => p.id !== viewer && ![...picked, ...members].some(m => m.id === p.id)));
  const canAdd = $derived((create || group?.admin) && picked.length + members.length < (create ? 49 : group?.max ?? 50));

  $effect(() => {
    const query = term.trim().replace(/^@/, '');
    results = [];
    failed = finding = false;
    if (!canAdd || !/^[a-zA-Z0-9_]{0,20}$/.test(query)) return;
    let stopped = false;
    finding = true;
    const timer = setTimeout(async () => {
      try {
        const response = await client.people(viewer, query);
        if (!stopped) results = response.people;
      } catch { if (!stopped) failed = true; }
      finally { if (!stopped) finding = false; }
    }, 220);
    return () => { stopped = true; clearTimeout(timer); };
  });

  function add(person: Person) {
    armed = undefined;
    if (create) { picked = [...picked, person]; term = ''; return; }
    run(async () => {
      await act({ kind: 'add', id: group!.id, name: person.name });
      term = '';
      await changed();
    });
  }
  function save() {
    if (!valid || busy) return;
    run(async () => {
      if (create) {
        if (!picked.length) return;
        const { id } = await act({ kind: 'create', name: title, members: picked.map(p => p.name) });
        if (!id) throw 'unconfirmed';
        close();
        await changed(false, { chat: { kind: 'group', id }, name: title, count: picked.length + 1, faces: picked.slice(0, 3) });
      } else {
        await act({ kind: 'rename', id: group!.id, name: title });
        await changed();
      }
    });
  }
  function remove(member: number) {
    if (armed !== member) { armed = member; return; }
    run(async () => {
      await act({ kind: 'kick', id: group!.id, member });
      armed = undefined;
      if (member === viewer) close();
      await changed(member === viewer);
    });
  }
</script>

{#if create || group?.admin}
  <div class="line">
    <input aria-label={t('Group name')} placeholder={t('Group name')} bind:value={name} disabled={busy}
      onkeydown={e => { if (e.key === 'Enter' && !e.isComposing) save(); }}/>
    {#if !create}
      <button class="action" disabled={busy || !valid || group?.name === title} onclick={save}>{t('Rename')}</button>
    {/if}
  </div>
  {#if title && !valid}<small>Use up to 40 characters.</small>{/if}
  {#if picked.length}
    <div class="chips">{#each picked as p}
      <button class="action" disabled={busy} onclick={() => picked = picked.filter(m => m !== p)}><UserLabel person={p} load={picture} size={20}/> ×</button>
    {/each}</div>
  {/if}
  {#if canAdd}
    <input aria-label={t('Add people by name')} placeholder={t('Add people by name')} bind:value={term} autocomplete="off"/>
    <div class="results">
      {#each available as p}
        <button class="person" disabled={busy} onclick={() => add(p)}><Avatar name={p.name} id={p.id} file={p.picture} size={24} load={picture}/> <span class="who"><b class="name" use:named={lookOf(p)}>{p.name}</b><Sign look={lookOf(p)} size={14}/></span> <span>＋</span></button>
      {:else}<small>{t(finding ? 'Loading…' : failed ? 'Not available' : term ? 'No results' : 'Find members')}</small>{/each}
    </div>
  {/if}
{/if}
{#if create}
  <button class="action primary" onclick={save} disabled={!valid || !picked.length || busy}>{t('Create group')} · {picked.length + 1}/50</button>
{:else if group}
  <small>{group.count} {t('Members')}</small>
  {#each members as p (p.id)}
    <div class="line">
      <button class="person" onclick={() => profile(p)}>
        <Avatar name={p.name} id={p.id} file={p.picture} size={26} load={picture}/><span class="who"><b class="name" use:named={lookOf(p)}>{p.name}</b><Sign look={lookOf(p)} size={14}/></span> {p.admin ? '· ' + t('Admin') : ''}
      </button>
      {#if group.admin && p.id !== viewer}
        <button class="action" disabled={busy} onclick={() => run(async () => {
          await act({ kind: 'admin', id: group!.id, member: p.id, on: !p.admin });
          await changed();
        })}>{t(p.admin ? 'Remove admin' : 'Make admin')}</button>
        <button class="action" disabled={busy} onclick={() => remove(p.id)}>{armed === p.id ? 'Confirm removal' : t('Remove')}</button>
      {/if}
    </div>
  {/each}
  <button class="action" disabled={busy} onclick={() => remove(viewer)}>{armed === viewer ? 'Confirm leaving this group' : t('Leave group')}</button>
{/if}

<style>
  .results { max-height: 152px; overflow-y: auto; }
  .chips { display: flex; gap: 4px; flex-wrap: wrap; }
  .person span { margin-left: auto; }
  .who { display: inline-flex; align-items: center; min-width: 0; }
  .name { font-weight: inherit; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>

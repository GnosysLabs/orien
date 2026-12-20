<script lang="ts">
  import { onMount } from 'svelte';
  import Modal from '../../components/Modal.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem, type CommunityClient, type Person } from '../../services/community.ts';
  import UserLabel from '../messages/UserLabel.svelte';

  let { client, viewer, close }: { client: CommunityClient; viewer: number; close: () => void } = $props();
  const { t, tr } = display();
  let people = $state<Person[]>();
  let busy = $state(false);
  let error = $state('');

  async function load() {
    error = '';
    try {
      people = (await client.request(viewer, { kind: 'blocked' })).blocked;
    } catch (e) { error = problem(e); }
  }
  onMount(() => { void load(); });

  async function unblock(id: number) {
    if (busy || !people) return;
    busy = true;
    error = '';
    try {
      await client.request(viewer, { kind: 'block', id, block: false });
      people = people.filter(p => p.id !== id);
    } catch (e) { error = problem(e); }
    finally { busy = false; }
  }
</script>

<Modal title={t('Manage blocks')} {close} {busy}>
  {#if error}
    <p role="alert">{tr(error)}</p>
    {#if !people}<button class="action" onclick={load}>{t('Try again')}</button>{/if}
  {:else if !people}
    <p role="status">{t('Loading…')}</p>
  {:else if !people.length}
    <p role="status">{t('Nothing here yet.')}</p>
  {/if}
  {#each people ?? [] as person (person.id)}
    <div class="blocked-person">
      <span><UserLabel {person} load={client.picture} size={30}/></span>
      <button class="action" disabled={busy} aria-label={t('Unblock') + ' ' + person.name}
        onclick={() => unblock(person.id)}>{t('Unblock')}</button>
    </div>
  {/each}
</Modal>

<style>
  .blocked-person { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 10px 0; }
  .blocked-person + .blocked-person { border-top: 1px solid var(--stroke); }
  .blocked-person span { min-width: 0; }
  p { color: var(--dim); }
  [role="alert"] { color: var(--danger); }
</style>

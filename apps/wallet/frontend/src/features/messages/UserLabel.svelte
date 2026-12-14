<script lang="ts">
  import type { Messenger, Person } from '../../services/messages.ts';
  import Avatar from './Avatar.svelte';

  let { person, load, size = 18, label }: {
    person: Pick<Person, 'name' | 'picture' | 'bot'>; load?: Messenger['picture']; size?: number; label?: string;
  } = $props();
</script>

<span class="user">
  <Avatar name={person.name} file={person.picture} kind={person.bot ? 'room' : 'direct'} {size} {load}/>
  <bdi>{label ?? person.name}</bdi>
</span>

<style>
  .user { display: inline-flex; vertical-align: middle; align-items: center; gap: 5px; max-width: 100%; }
  bdi { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
</style>

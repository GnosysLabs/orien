<script lang="ts">
  import type { Messenger, Person } from '../../services/messages.ts';
  import { named } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import Sign from '../looks/Sign.svelte';
  import Avatar from './Avatar.svelte';

  // A person's face and name, in what they wear from the Rays shop (their star
  // sign too, where the label is big enough for it). OrienBot wears the Orien
  // mark and an Orien (pet) its own face.
  let { person, load, size = 18, label }: {
    person: Pick<Person, 'name' | 'picture' | 'bot' | 'look' | 'pet'> & { id?: number }; load?: Messenger['picture']; size?: number; label?: string;
  } = $props();
  const look = $derived(person.bot || person.pet ? null : lookOf(person));
</script>

<span class="user">
  <Avatar name={person.name} file={person.picture} kind={person.bot ? 'room' : 'direct'} {size} {load} {look} pet={person.pet}/>
  <bdi use:named={look}>{label ?? person.name}</bdi>{#if size >= 20}<Sign {look} size={Math.round(size * .62)}/>{/if}
</span>

<style>
  .user { display: inline-flex; vertical-align: middle; align-items: center; gap: 5px; max-width: 100%; }
  bdi { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .user :global(.sign) { margin-inline-start: 0; }
</style>

<script lang="ts">
  import Avatar from './Avatar.svelte';
  import type { Messenger } from '../../services/messages.ts';
  import type { PetFace } from '../../services/pets.ts';

  // Someone named with @, in a chat or a Community post: a pill with their face and name.
  // It is made of the text colour around it, so it reads on every theme and bubble skin.
  // OrienBot and Oriens have no profile to open, so without `open` it is no button.
  let { person, me = false, picture, open }: {
    person: { name: string; id?: number | null; picture?: string | null; bot?: boolean; pet?: PetFace | null };
    me?: boolean; picture?: Messenger['picture']; open?: () => void;
  } = $props();
</script>

<svelte:element this={open ? 'button' : 'span'} class="mention" class:me title={open ? '@' + person.name : undefined} role={open ? 'button' : undefined}
  onclick={open}><Avatar name={person.name} id={person.id} file={person.picture} kind={person.bot ? 'room' : 'direct'} look={null} load={picture} size={18} pet={person.pet}/><bdi>{person.name}</bdi></svelte:element>

<style>
  .mention { display: inline-flex; align-items: center; gap: 5px; vertical-align: bottom; max-width: 100%; margin: 0 1px -1px; padding: 1px 8px 1px 2px; border: 0; border-radius: 999px;
    background: color-mix(in srgb, currentColor 15%, transparent); color: inherit; font: inherit; font-size: .93em; font-weight: 600; line-height: 1.35; text-align: left; white-space: nowrap; }
  .mention bdi { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .mention.me { background: color-mix(in srgb, currentColor 32%, transparent); }
  /* The skins that are dark on every theme (looks.css): OrienBot's mark stays dark on its light face. */
  :global(:is(.look-stars, .look-twinkle, .look-deepsky, .look-goldleaf, .look-rain)) .mention { --background: #14121f; --accent: var(--ink); }
  button.mention { cursor: pointer; }
  button.mention:hover { background: color-mix(in srgb, currentColor 23%, transparent); }
  button.mention.me:hover { background: color-mix(in srgb, currentColor 40%, transparent); }
  button.mention:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
</style>

<script lang="ts">
  import Users from '@lucide/svelte/icons/users-round';
  import Megaphone from '@lucide/svelte/icons/megaphone';
  import { isOrienBot, type Messenger, type Person } from '../../services/messages.ts';
  import { useRobot } from '../../services/robots.ts';
  import Mark from '../../components/Mark.svelte';
  import { frameOf } from '../looks/looks.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import type { Look } from '../../services/community.ts';
  import Picture from './Picture.svelte';
  import Orien from '../pets/Orien.svelte';
  import PetAvatar from '../pets/PetAvatar.svelte';
  import type { PetFace } from '../../services/pets.ts';
  import type { CrewEmblem } from '../../services/messages.ts';
  import Emblem from '../crew/Emblem.svelte';
  import GroupFaces from './GroupFaces.svelte';

  // A frame from the Rays shop is drawn inside the same size, so it never moves the layout.
  // Without a `look`, the one last seen for this account (by `id`, else by name) is
  // worn; `look={null}` when `name` is only a label, not an Orien account.
  // An Orien (pet) shows its own face, drawn from its seed, in what it has
  // on; the Orien row shows the egg until one is adopted. Both stand free at full size, with
  // no circle behind them.
  let { name, file, kind = 'direct', load, size = 34, look, id, pet, crew, faces }: {
    name: string; file?: string | null; kind?: string; load?: Messenger['picture']; size?: number; look?: Look | null; id?: number | null;
    pet?: (PetFace & { mood?: import('../pets/orien.ts').Mood }) | null;
    /** A crew's chat: the crew's hexagon instead of the group icon. */
    crew?: CrewEmblem | null;
    /** A group's members, front one first: their pictures instead of the group icon. */
    faces?: Person[];
  } = $props();
  const robot = useRobot();
  // OrienBot wears the Orien mark everywhere, never a robot drawn from its name.
  const official = $derived((kind === 'direct' || kind === 'room') && !pet && isOrienBot(name));
  const frame = $derived(kind === 'direct' && !pet && !official ? frameOf(look !== undefined ? look : lookOf({ id, name })) : undefined);
</script>

{#snippet bot()}<img src={robot(name)} alt=""/>{/snippet}
{#snippet face()}
  <span class="face" aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'} class:room={kind === 'room' || kind === 'announcements' || official} class:official
    class:pet={kind === 'pet' || !!pet}>
    {#if kind === 'room' || official}<Mark size={size * 0.58}/>
    {:else if kind === 'announcements'}<Megaphone size={size * 0.5}/>
    {:else if pet}<PetAvatar {pet} {size} {name}/>
    {:else if kind === 'pet'}<Orien size={size * 120 / 150} egg="still"/>
    {:else if kind === 'group'}<Users size={size * 0.49}/>
    {:else if file && load}<Picture {file} {load} fallback={bot}/>
    {:else}{@render bot()}
    {/if}
  </span>
{/snippet}

{#if crew}
  <span class="crew" aria-hidden="true" style:width={size + 'px'} style:height={size + 'px'}><Emblem emblem={crew.emblem} colour={crew.colour} {size} animated={crew.animated}/></span>
{:else if kind === 'group' && faces?.length}
  <GroupFaces {faces} {load} {size}/>
{:else if frame}
  <span class="look-frame look-{frame.art}" class:look-shaped={frame.shaped} aria-hidden="true" style:--s="{size}px" style:--look-tone={frame.tone}
    style:width={size + 'px'} style:height={size + 'px'}>{@render face()}</span>
{:else}
  {@render face()}
{/if}

<style>
  .face { flex: none; display: grid; grid-template: 100% / 100%; place-items: center; background: var(--selected);
    color: var(--quiet); border-radius: 50%; overflow: hidden; }
  .room { color: var(--background); background: var(--ink); }
  .official { background: var(--accent); }
  .crew { flex: none; display: grid; place-items: center; }
  .pet { background: none; border-radius: 0; overflow: visible; }
  img { display: block; width: 100%; height: 100%; }
</style>

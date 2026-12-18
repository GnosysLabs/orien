<script lang="ts" module>
  import type { Person } from '../services/messages.ts';
  /** What the 1.x sheets show on the envelope. `got`: the amount is what the
   *  person opened ("ORN for you"). `group`: sending to the group chat. */
  export type V1EnvelopeView = {
    amount?: string; unit?: string; got?: boolean; sender?: Person | null; caption?: string; group?: boolean; fresh?: boolean; skin?: string | null;
  };
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import { setupRobots } from '../services/robots.ts';
  import EnvelopeArt from '../features/messages/EnvelopeArt.svelte';
  import type { Messenger } from '../services/messages.ts';

  // Desktop's red envelope (the same 3:2 envelope, seal and celebration) on
  // top of the 1.x send and open sheets. The page repaints it with set().
  let { language, picture, view: first }: { language: string; picture?: Messenger['picture']; view: V1EnvelopeView } = $props();
  const { t, format } = setDisplay(new Display({ language: untrack(() => language) }));
  // A sender without a picture gets their robot, as everywhere else.
  onDestroy(setupRobots());
  let view = $state(untrack(() => first));
  export function set(next: V1EnvelopeView) { view = next; }
  const caption = $derived(view.sender ? format('From {0}', view.sender.name) : view.group ? t('Orien Group Chat') : view.caption);
</script>

<EnvelopeArt amount={view.amount} unit={view.unit ?? 'ORN'} label={view.got ? t('ORN for you') : undefined} from={view.sender ?? undefined}
  {caption} {picture} fresh={!!view.fresh} skin={view.skin ?? null}/>

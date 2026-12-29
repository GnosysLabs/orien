<script lang="ts">
  import { lift } from '../../components/popup.ts';
  import type { Listing } from '../../services/apps.ts';
  import ShareDialog from '../collectables/ShareDialog.svelte';
  import { sharing } from '../collectables/share.ts';
  import AppCard from './AppCard.svelte';
  import { appLine, appLink } from './share.ts';

  // The sheet that shares an app to the group chat, Community or a direct message.
  let { app, close }: { app: Listing; close: () => void } = $props();
  const scope = sharing();
</script>

{#if scope?.viewer}
  <!-- Over the whole window, not just the panel it was opened from. -->
  <div><div use:lift><ShareDialog viewer={scope.viewer} url={appLink(app.id)} line={appLine(app.name)} {close}>
    {#snippet preview()}<div class="card"><AppCard id={app.id} sample={app}/></div>{/snippet}
  </ShareDialog></div></div>
{/if}

<style>
  .card { display: grid; justify-items: center; padding: 26px 22px; }
</style>

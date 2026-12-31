<script lang="ts">
  import Stamp from '@lucide/svelte/icons/stamp';
  import type { CommunityClient } from '../../services/community.ts';

  let { client, viewer, open }: { client: CommunityClient; viewer: number; open(): void } = $props();
  let count = $state(0);
  $effect(() => {
    const account = viewer;
    let gone = false;
    let busy = false;
    count = 0;
    async function refresh() {
      if (busy || document.hidden) return;
      busy = true;
      try {
        const inbox = await client.request(account, { kind: 'stamp_inbox' });
        if (!gone && inbox.viewer === account) count = inbox.count;
      } catch { /* The full inbox has an explicit retry on connection loss. */ }
      finally { busy = false; }
    }
    void refresh();
    const timer = setInterval(refresh, 60000);
    window.addEventListener('focus', refresh);
    return () => {
      gone = true;
      clearInterval(timer);
      window.removeEventListener('focus', refresh);
    };
  });
</script>

{#if count}
  <button class="icon" title="Stamp requests" aria-label="{count} pending stamp requests" onclick={open}>
    <Stamp size={16}/><span>{count}</span>
  </button>
{/if}

<style>
  button { position:relative; }
  span { position:absolute; right:-5px; top:-4px; background:#f2d59c; color:#182e36; padding:1px 4px; border-radius:9px; font:600 10px/14px system-ui; }
</style>

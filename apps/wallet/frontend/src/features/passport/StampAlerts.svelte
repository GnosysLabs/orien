<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import { onMount } from 'svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import X from '@lucide/svelte/icons/x';
  import Toast from '../../components/Toast.svelte';
  import AchievementSeal from './AchievementSeal.svelte';
  import { passport, stampActivity } from './context.ts';
  import type { CommunityClient } from '../../services/community.ts';

  const { t, format, tr } = display();

  let { viewer, client, paused }: { viewer: number; client: CommunityClient; paused: boolean } = $props();
  const activity = stampActivity()!;
  const open = passport()!;
  const unread = $derived(activity.forViewer(viewer));
  // A banner is announced once per account on this device. The bell follows
  // the server's unread list until each stamp has actually been viewed.
  const shown = new Set<string>();
  let banner = $state.raw<string[]>([]);
  let hovering = $state(false);
  let focused = $state(false);
  let hidden = $state(document.hidden);
  const batch = $derived(unread.filter(s => banner.includes(s.key)));
  const first = $derived(batch[0]);

  function dismiss() { banner = []; }

  onMount(() => {
    const id = viewer;
    activity.start(id);
    let gone = false;
    let busy = false;
    async function refresh() {
      hidden = document.hidden;
      if (hidden || gone || busy) return;
      const generation = activity.generation;
      busy = true;
      try {
        const inbox = await client.request(id, { kind: 'stamp_inbox' });
        if (!gone && activity.generation === generation) activity.receive(inbox);
      } catch { /* Keep the last confirmed count until the next check. */ }
      finally { busy = false; }
    }
    void refresh();
    const timer = setInterval(refresh, 30000);
    window.addEventListener('focus', refresh);
    document.addEventListener('visibilitychange', refresh);
    return () => {
      gone = true;
      activity.start();
      clearInterval(timer);
      window.removeEventListener('focus', refresh);
      document.removeEventListener('visibilitychange', refresh);
    };
  });

  $effect(() => {
    if (paused || hidden || !unread.length) { dismiss(); return; }
    if (unread.every(s => shown.has(s.key))) return;
    const key = 'passport:announced:v1:' + viewer;
    try {
      const saved: unknown = JSON.parse(localStorage.getItem(key) ?? '[]');
      if (Array.isArray(saved)) for (const id of saved) if (typeof id === 'string') shown.add(id);
    } catch { /* Keep session-only deduplication when storage is unavailable. */ }
    const next = unread.filter(s => !shown.has(s.key)).map(s => s.key);
    if (!next.length) return;
    banner = next;
    for (const id of next) shown.add(id);
    try { localStorage.setItem(key, JSON.stringify([...shown])); }
    catch { /* The in-memory set still covers this session. */ }
  });
  $effect(() => {
    if (!banner.length) { hovering = focused = false; return; }
    if (hovering || focused) return;
    const timer = setTimeout(dismiss, 8000);
    return () => clearTimeout(timer);
  });
</script>

{#if first && !paused && !hidden}
  <Toast edge="bottom">
    <div class="award" role="status" onmouseenter={() => hovering = true} onmouseleave={() => hovering = false}
      onfocusin={() => focused = true} onfocusout={() => focused = false}>
      <button class="visit" onclick={() => { open(undefined, false, first?.key); dismiss(); }}>
        {#key first.key}<span class="paper" aria-hidden="true"><AchievementSeal stamp={first}/></span>{/key}
        <span class="copy">
          <small>{batch.length === 1 ? t('Passport stamp earned') : format('{0} new passport stamps', batch.length)}</small>
          <strong>{tr(first.title)}{batch.length > 1 ? ' + ' + (batch.length - 1) : ''}</strong>
        </span>
        <ChevronRight size={17}/>
      </button>
      <button class="icon" aria-label={t('Dismiss stamp notification')} onclick={dismiss}><X size={15}/></button>
    </div>
  </Toast>
{/if}

<style>
  .award, .visit { display:flex; align-items:center; }
  .award { background:var(--surface); color:var(--ink); border:1px solid var(--stroke); padding:5px 9px 5px 5px;
    border-radius:17px; box-shadow:0 8px 28px #0004; max-width:calc(100vw - 32px); }
  .visit { gap:13px; text-align:left; border-radius:12px; padding:5px 12px 5px 5px; min-width:0; }
  .visit:hover { background:var(--selected); }
  .paper { flex:none; width:56px; height:56px; padding:3px; border-radius:9px; background:#fcf5df; transform:rotate(-7deg); }
  .paper :global(svg) { display:block; width:100%; }
  .copy { display:grid; gap:3px; min-width:0; }
  small { font-size:12px; color:var(--dim); }
  strong { font:600 15px/1.25 system-ui; overflow-wrap:anywhere; }
  @media (prefers-reduced-motion:no-preference) {
    .award { animation:arrive .24s ease-out; }
    .paper :global(svg) { animation:imprint .52s .12s both; }
    @keyframes arrive { from { opacity:0; transform:translateY(10px); } }
    @keyframes imprint {
      0% { opacity:0; transform:scale(1.6) rotate(9deg); }
      45% { opacity:1; transform:scale(.93); filter:brightness(.5); }
      65% { transform:scale(1.04); }
    }
  }
  :global(.phone) .award button { min-width:44px; min-height:44px; }
</style>

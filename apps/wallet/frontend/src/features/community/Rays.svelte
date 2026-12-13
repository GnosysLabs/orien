<script lang="ts">
  import Ray from '../../components/Ray.svelte';
  import { feed } from './feed.svelte.ts';
  import { chime } from './rewards.ts';
  const f = feed();
  const labels: Record<string,string> = {
    got_reaction:'reacted to your post', got_reply:'replied to your post', got_repost:'reposted your post',
    got_follow:'followed you', chat_reply:'replied to you in chat', chat_reaction:'reacted to your message',
    post:'You posted', reply:'You replied', streak:'7-day streak',
  };
  const rows = $derived(f.rays ? [...f.rays.events, ...f.rays.payouts].sort((a,b) => b.at - a.at) : []);
</script>

{#if f.rays}
  {@const r = f.rays}
  <div class="line">
    <Ray size={22}/>
    <h2 class="grow">{(r.balance+r.pending).toLocaleString()} Rays</h2>
    <button class="action tiny" aria-pressed={f.sound} onclick={() => {
      f.sound = !f.sound;
      try { localStorage.setItem('rays-chime', f.sound ? 'on' : 'off'); } catch { /* Optional */ }
      chime(f.sound);
    }}>Chime {f.sound ? 'on' : 'off'}</button>
  </div>
  <p class="muted">{r.reason || (r.estimate + ' ORN estimated for Sunday')}</p>
  <details>
    <summary>How Rays work</summary>
    <p>Earn 3 Rays for a repost, 2 for a reply and 0.5 for a reaction on your posts. Group chat replies earn 0.5 and reactions earn 0.25.</p>
    <p>Posting earns 1 Ray, replying earns 0.5, a new follower earns 1 and a seven-day streak earns 5.</p>
  </details>
  <details>
    <summary>Limits and payouts</summary>
    <p>Earn up to {r.daily_cap} Rays daily, including up to 5 from chat and 3 per person. Up to 3 posts and 10 replies count. Deleted activity doesn’t count.</p>
    <p>Sunday at 00:00 UTC · {r.rate} Rays per ORN · minimum {r.payout_min} Rays</p>
  </details>
  {#each rows as row}
    <div class="row">
      <div class="grow">
        {#if 'kind' in row}
          {row.from?.name || ''} {labels[row.kind] || row.kind}
          {#if row.reason}<small>{row.reason}</small>{/if}
        {:else}{row.status === 'paid' ? 'Paid' : 'Paying'} {row.orn} ORN{/if}
        <div class="muted">{new Date(row.at * 1000).toLocaleString()}</div>
      </div>
      <strong class:sun={row.status !== 'dropped'}>{row.status === 'dropped' ? 'Dropped' : ('kind' in row ? '+' : '−') + row.rays}</strong>
    </div>
  {/each}
{/if}

<style>
  details { margin: 12px 0; padding: 10px; border-radius: 6px; background: var(--surface); font-size: 13px; }
  summary { cursor: pointer; }
  p { margin-top: 8px; color: var(--quiet); }
  .row { border-top: 1px solid var(--divider); }
</style>

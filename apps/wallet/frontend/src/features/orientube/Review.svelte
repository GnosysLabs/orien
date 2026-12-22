<script lang="ts">
  // For moderators: videos the automatic check held back, and whatever members reported.
  import Play from '@lucide/svelte/icons/play';
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import { display } from '../../preferences.svelte.ts';
  import { age, duration } from './share.ts';
  import type { Decide, ReviewItem } from './review.ts';

  let { items, busy, play, decide }: {
    items: ReviewItem[]; busy: boolean; play: (item: ReviewItem) => void; decide: Decide;
  } = $props();
  const say = display();
  const { t, tr, format } = say;
</script>

{#if !items.length}
  <div class="empty"><ShieldCheck size={36}/><h2>{t('Nothing to review right now.')}</h2>
    <p>{t('Videos the automatic check held back, and anything members report, show here.')}</p></div>
{:else}
  <ul>
    {#each items as item (item.video.id + (item.comment?.id ?? ''))}
      {@const video = item.video}
      <li>
        <button class="thumb" aria-label={t('Watch now') + ': ' + video.title} disabled={busy} onclick={() => play(item)}>
          <Play size={22}/>
          {#if video.poster}<img src={video.poster} alt="" loading="lazy" onerror={e => (e.currentTarget as HTMLImageElement).hidden = true}/>{/if}
          {#if video.seconds}<small>{duration(video.seconds)}</small>{/if}
        </button>
        <div class="about">
          <strong dir="auto">{video.title}</strong>
          <span>{video.creator} · {age(video.created, say)}</span>
          {#if item.comment}<blockquote dir="auto"><b>{item.comment.name}</b>{item.comment.body}</blockquote>{/if}
          {#if item.takenDown}<p>{t('Taken down by a moderator')}{item.held ? ': ' + item.held : ''}</p>
          {:else if item.held && !item.comment}<p class="held">{t('Held by the automatic check')}: {item.held.split('; ').map(tr).join('; ')}</p>{/if}
          {#each item.reports as report}
            <p class="held">{format('Reported by {0}', report.by ?? '?')}: <span dir="auto">{report.reason}</span></p>
          {/each}
          <div class="actions">
            <button class="pill" disabled={busy} onclick={() => decide(item, 'keep')}>{t('Allow')}</button>
            {#if !item.comment && !item.takenDown}<button class="pill" disabled={busy} onclick={() => decide(item, 'hide')}>{t('Take down')}</button>{/if}
            <button class="pill gone" disabled={busy} onclick={() => decide(item, 'delete')}>{t('Delete')}</button>
          </div>
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  button { font:inherit; color:inherit; border:0; background:transparent; padding:0; cursor:pointer; }
  button:disabled { cursor:default; }
  .pill { min-height:34px; padding:0 14px; border:1px solid var(--stroke); border-radius:18px; font-size:13px; font-weight:550; }
  .pill:enabled:hover { background:var(--selected); }
  .empty { display:flex; flex-direction:column; align-items:center; justify-content:center; text-align:center; min-height:clamp(260px,40cqi,440px); padding:24px; gap:12px; border-radius:18px; background:var(--screen-art); }
  h2 { margin:0; font-size:19px; font-weight:620; }
  ul { list-style:none; margin:0; padding:0; display:grid; gap:14px; }
  li { display:grid; grid-template-columns:minmax(0,260px) minmax(0,1fr); gap:18px; padding:14px; border:1px solid var(--stroke); border-radius:16px; background:var(--panel); }
  .thumb { position:relative; display:grid; place-items:center; overflow:hidden; align-self:start; aspect-ratio:16 / 9; border-radius:10px; color:var(--ink); background:var(--screen-art); }
  .thumb img { position:absolute; inset:0; width:100%; height:100%; object-fit:cover; }
  .thumb small { position:absolute; right:8px; bottom:8px; border-radius:5px; background:rgba(9,8,16,.78); padding:3px 6px; color:white; font-size:12px; }
  .about { display:grid; gap:7px; align-content:start; min-width:0; overflow-wrap:anywhere; }
  strong { font-size:15px; font-weight:590; }
  .about > span { color:var(--quiet); font-size:13px; }
  p, blockquote { margin:0; line-height:1.5; font-size:13.5px; }
  .held { color:var(--warning, var(--ink)); }
  blockquote { padding:9px 12px; border-radius:10px; background:var(--selected); }
  blockquote b { display:block; font-weight:590; }
  .actions { display:flex; flex-wrap:wrap; gap:8px; margin-top:5px; }
  .gone { color:var(--danger) !important; }
  @container tube (max-width:560px) { li { grid-template-columns:1fr; } }
</style>

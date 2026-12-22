<script lang="ts">
  import { languages, reader, type Lang } from './reader.svelte.ts';
  // Only on the sample page: read the feed as members in other countries do.
</script>

<div class="as">
  <span>Mockup switch: read the memes as someone who speaks</span>
  <div class="chip-row">
    {#each Object.entries(languages) as [code, name]}
      <button class="ui-chip" lang={code} aria-pressed={reader.lang === code} onclick={() => reader.lang = code as Lang}>{name}</button>
    {/each}
  </div>
</div>

<style>
  .as { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; margin-inline: calc(var(--gutter, 0px) * -1); padding: 10px var(--gutter, 0px);
    border-bottom: 1px solid var(--stroke); background: var(--panel); color: var(--quiet); font-size: 12.5px; }
</style>

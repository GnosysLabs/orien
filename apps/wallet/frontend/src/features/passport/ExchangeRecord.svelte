<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import PersonalSeal from './PersonalSeal.svelte';
  import { regionNames } from './personal.ts';
  import { region, type Encounter } from './exchange.ts';

  const { t, settings } = display();
  const regions = $derived(regionNames(settings.language));
  let { encounter, date, inspect }: { encounter: Encounter; date: string; inspect?(button: HTMLButtonElement): void } = $props();
</script>

<div class="record">
  <div class="date">{date}</div>
  {#each [encounter.theirs, encounter.mine] as impression, i}
    <div class="entry">
      <div class="author">
        {#if !i && inspect}
          <button class="stamp" aria-label={impression.name} aria-haspopup="dialog" onclick={event => inspect?.(event.currentTarget)}>
            <PersonalSeal name={impression.name} design={impression.design}/>
          </button>
        {:else}
          <div class="stamp"><PersonalSeal name={impression.name} design={impression.design}/></div>
        {/if}
        <div class="label">
          <span>{i ? t('Sent by') : t('Received from')}</span>
          <strong>{impression.name}</strong>
          {#if region(impression, regions)}<span>{region(impression, regions)}</span>{/if}
        </div>
      </div>
      {#if impression.note}
        <p dir="auto" class:long={impression.note.length > 54}>{impression.note}</p>
      {:else}
        <div class="blank">{t('No dedication')}</div>
      {/if}
    </div>
  {/each}
</div>

<style>
  .record { position:absolute; inset:10% 7% 8%; container-type:inline-size; display:grid; grid-template-rows:6% 47% 47%; color:#273e51; }
  .date,.label span,.blank { font:600 3.3cqw/1.3 ui-monospace,monospace; color:#446270; text-transform:uppercase; letter-spacing:.1em; }
  .date { color:#8c4436; }
  .entry { padding:1cqw 0; display:flex; flex-direction:column; justify-content:space-evenly; gap:1cqw; }
  .entry + .entry { border-top:1px dashed #58748399; }
  .author { display:flex; gap:4cqw; align-items:center; }
  .stamp { width:27%; flex:none; transform:rotate(-9deg); mix-blend-mode:multiply; }
  button.stamp { background:none; padding:0; min-width:44px; min-height:44px; }
  .entry:last-child .stamp { transform:rotate(7deg); }
  .label { display:grid; gap:.5cqw; overflow-wrap:anywhere; }
  .label strong { font:normal 6.3cqw/1.1 Georgia,serif; }
  p { margin:0; color:#283d64; font:500 6.6cqw/1.05 'Orien Caveat',cursive; overflow-wrap:anywhere; }
  p.long { font-size:5cqw; }
  .blank { font-weight:400; letter-spacing:.04em; }
</style>

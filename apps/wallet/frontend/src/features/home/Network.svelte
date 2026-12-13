<script lang="ts">
  import Globe from '@lucide/svelte/icons/globe';
  import type { Overview } from '../../services/wallet.ts';
  import { display } from '../../preferences.svelte.ts';

  let { overview }: { overview: Overview } = $props();
  const { t } = display();
  const status = $derived(overview.quorum ? 'Connected' : overview.balance === null ? 'Catching up' : 'Connecting');
</script>

<section aria-label={t('Network')}>
  <header>
    <span class="icon"><Globe size={18} /></span>
    <h2>{t('Network')}</h2>
    <span class="status" class:online={overview.quorum} role="status">{t(status)}</span>
  </header>
  <dl>
    <div>
      <dt>{t('Validators')}</dt>
      <dd>{overview.answered} <span>/ {overview.validators}</span></dd>
    </div>
    <div>
      <dt>{t('Checkpoint')}</dt>
      <dd>#{overview.epoch}</dd>
    </div>
  </dl>
  {#if overview.validators > 0 && overview.validators <= 64}
    <div class="meter" aria-hidden="true">
      {#each Array(overview.validators) as _, index}
        <i class:answered={index < overview.answered}></i>
      {/each}
    </div>
  {/if}
</section>

<style>
  section { border-radius: 18px; background: var(--surface); padding: 19px 21px; border: 1px solid var(--line); }
  header, .status { display: flex; align-items: center; gap: 8px; }
  header { flex-wrap: wrap; gap: 10px; }
  .icon { display: grid; place-items: center; width: 32px; height: 32px; background: var(--pearl); color: var(--pearl-ink); border-radius: 50%; }
  h2 { font-size: 16px; font-weight: 600; margin: 0; }
  .status { font-size: 13px; margin-left: auto; color: var(--dim); }
  .status.online { color: var(--good); }
  .status::before { content: ''; width: 7px; height: 7px; background: currentColor; border-radius: 50%; }
  dl { display: flex; gap: 12px; flex-wrap: wrap; margin: 18px 0 0; padding-top: 16px; border-top: 1px solid var(--line); }
  dl div { flex: 1 1 auto; }
  dd { font-size: 21px; font-weight: 550; margin: 4px 0 0; line-height: 1.2; }
  dt, dd span { font-size: 13px; color: var(--dim); font-weight: 450; }
  .meter { display: flex; gap: 4px; margin-top: 20px; }
  i { flex: 1; border-radius: 6px; height: 5px; background: var(--line); }
  i.answered { background: var(--good); opacity: 0.78; }
  @media (max-width: 740px) {
    section { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; padding: 12px 15px; border-radius: 15px; }
    .meter, .icon, h2 { display: none; }
    dl { margin: 0; border: 0; padding: 0; }
    dl div { display: flex; align-items: baseline; gap: 5px; flex-wrap: wrap; }
    dt, dd span, dd { margin: 0; font-size: 12px; }
  }
  @media (max-width: 460px) { dl div:last-child { display: none; } }
</style>

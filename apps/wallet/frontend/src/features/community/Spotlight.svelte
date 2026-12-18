<script lang="ts">
  import { onMount } from 'svelte';
  import Sun from '@lucide/svelte/icons/sun';
  import Modal from '../../components/Modal.svelte';
  import Loading from '../../components/Loading.svelte';
  import Ray from '../../components/Ray.svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem, type Post, type SpotlightStatus } from '../../services/community.ts';
  import { feed } from './feed.svelte.ts';
  import { minutesUntil, yours } from './spotlight.ts';

  /** Pays Rays (nothing for the free accounts) to keep one of your posts on
   *  top of People for 1 to 3 hours. The Market prices it and checks it all. */
  let { post }: { post: Post } = $props();
  const f = feed();
  const { t, tr, format, settings } = display();
  let status = $state<SpotlightStatus>();
  let error = $state('');
  let hours = $state(1);
  let sending = $state(false);
  const numbers = $derived(new Intl.NumberFormat(settings.language, { maximumFractionDigits: 2 }));
  const choices = $derived(status?.hours?.length ? status.hours : [1, 2, 3]);
  const free = $derived(!!status?.free);
  const price = $derived(status && !free ? Number(status.price) * hours : 0);
  const need = $derived(status && !free ? Math.ceil(price - status.balance) : 0);
  const mine = $derived(status?.mine && status.mine.ends > f.now ? status.mine : null);
  const open = $derived(status ? Math.max(0, status.max - status.live) : 0);
  const blocked = $derived(!!status && !free && !status.eligible);
  const ready = $derived(!!status && !mine && !blocked && open > 0 && need <= 0 && choices.includes(hours));

  async function load() {
    try {
      status = await f.call({ kind: 'spotlight' });
      if (!choices.includes(hours)) hours = choices[0] ?? 1;
    } catch (e) {
      // A Market without the spotlight yet answers not-found.
      if (!status) error = e === 'not-found' ? 'Spotlight isn’t open on Orien Network yet. Try again later.' : problem(e);
    }
  }
  onMount(() => { void load(); });

  function close() { if (!sending) f.dialog = undefined; }

  async function spotlight() {
    if (!ready || sending) return;
    sending = true;
    error = '';
    try {
      await f.call({ kind: 'spotlight_buy', post: post.id, hours });
      f.dialog = undefined;
      f.toast('Your post is in the spotlight.');
      // For you or People, from the top, so it shows there now.
      const { id, query } = f.view;
      if (!id && !query.about && !query.tag && (query.only === 'people' || query.only === 'foryou')) { f.top(); void f.load(); }
      else { f.memory.filter = 'people'; f.home(); }
      void f.updateRays();
    } catch (e) {
      error = problem(e);
      // The spots or your Rays may have changed since this opened.
      if (e !== 'locked') void load();
    } finally { sending = false; }
  }
</script>

{#snippet foot()}
  {#if mine}
    <button class="action primary" onclick={close}>{t('Close')}</button>
  {:else}
    {#if status}
      <button class="action primary" disabled={!ready || sending} onclick={spotlight}>
        {free ? t('Spotlight for free') : format('Spotlight for {0} Rays', numbers.format(price))}
      </button>
    {/if}
    <button class="action" disabled={sending} onclick={close}>{t('Cancel')}</button>
  {/if}
{/snippet}

<Modal title={t('Spotlight this post')} subtitle={t('It stays on top of Latest for everyone. 3 at a time across Orien.')}
  {close} busy={sending} footer={foot}>
  {#if post.body.trim()}<blockquote>{f.text(post)}</blockquote>{/if}
  {#if status}
    {#if mine}
      <p class="on"><Sun size={16}/>{yours(mine.ends, f.now, format)}</p>
    {:else}
      <div class="hours" role="group" aria-label={t('Hours')}>
        {#each choices as choice}
          <button class="ui-chip" aria-pressed={hours === choice} disabled={sending} onclick={() => hours = choice}>{format('{0} h', choice)}</button>
        {/each}
      </div>
      <dl>
        <div><dt>{t('Price')}</dt><dd>{free ? t('Free for you') : format('{0} Rays', numbers.format(price))}</dd></div>
        <div><dt>{t('Your settled Rays')}</dt><dd><Ray size={15}/>{numbers.format(status.balance)}</dd></div>
      </dl>
    {/if}
    <p class="spots" class:full={!open}>
      <span class="dots" aria-hidden="true">{#each { length: status.max } as _, i}<i class:taken={i >= open}></i>{/each}</span>
      {#if open}{format('{0} of {1} spots open', open, status.max)}
      {:else if status.next_free}{format('All {0} spots are taken. One opens in {1} min.', status.max, minutesUntil(status.next_free, f.now))}
      {:else}{tr('All 3 spotlights are taken right now.')}{/if}
    </p>
    {#if !mine && blocked}
      <p class="alert" role="alert">{status.reason ? tr(status.reason) : t('Your account can’t shop right now.')}</p>
    {:else if !mine && need > 0}
      <p class="alert" role="alert">{format('You need {0} more Rays', numbers.format(need))}</p>
    {/if}
  {:else if !error}
    <p class="wait"><Loading/></p>
  {/if}
  {#if error}<p class="alert" role="alert">{tr(error)}</p>{/if}
</Modal>

<style>
  blockquote { margin: 0; padding: 1px 0 1px 12px; border-left: 2px solid var(--stroke); color: var(--quiet); font-size: 13px; line-height: 1.5;
    white-space: pre-wrap; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .hours { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
  .hours .ui-chip { min-height: 38px; font-size: 13.5px; }
  /* Hairline rows across the whole sheet; the words keep the gutter. */
  dl { display: grid; margin: 0 -26px; border-top: 1px solid var(--divider); }
  dl div { display: flex; align-items: center; justify-content: space-between; gap: 14px; padding: 11px 26px; border-bottom: 1px solid var(--divider); }
  dt { color: var(--dim); }
  dd { margin: 0; display: inline-flex; align-items: center; gap: 6px; font-weight: 570; font-variant-numeric: tabular-nums; text-align: right; }
  .spots { display: flex; align-items: center; gap: 10px; color: var(--quiet); font-size: 12.5px; line-height: 1.45; }
  .dots { display: inline-flex; gap: 4px; flex: none; }
  .dots i { width: 7px; height: 7px; border-radius: 50%; background: #db9a3c; }
  .dots i.taken { background: var(--stroke); }
  .on { display: flex; align-items: center; gap: 9px; font-size: 14px; line-height: 1.45; color: var(--ink); }
  .on :global(svg) { flex: none; color: #db9a3c; }
  .alert { padding: 11px 14px; border-radius: 12px; background: var(--surface); border: 1px solid var(--stroke); line-height: 1.5; color: var(--ink); }
  .wait { display: flex; justify-content: center; padding: 18px 0; }
</style>

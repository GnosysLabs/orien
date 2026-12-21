<script lang="ts">
  // Where else to find someone: X and Telegram open, a Discord name copies.
  import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
  import CopyButton from '../../components/CopyButton.svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Person } from '../../services/community.ts';
  import { feed } from './feed.svelte.ts';

  let { person }: { person: Person } = $props();
  const { t } = display();
  const f = feed();
  const links = $derived(person.contact);
  function contact(base: string, handle: string) {
    if (f.client.offline) return f.toast('Links stay offline in the preview.');
    void f.run('contact', async () => { await f.call({kind:'open',url:base + encodeURIComponent(handle.replace(/^@/,''))}); });
  }
</script>

{#if links?.telegram || links?.x || links?.discord}
  <div class="chip-row contacts">
    {#each ['telegram', 'x'] as platform}
      {@const telegram = platform === 'telegram'}
      {@const handle = (telegram ? links.telegram : links.x)?.replace(/^@/, '')}
      {#if handle}
        {@const label = (telegram ? 'Telegram' : 'X') + ' · @' + handle}
        <button class="ui-chip contact-chip" title={label} aria-label={label}
          onclick={() => contact(telegram ? 'https://t.me/' : 'https://x.com/', handle)}>
          <span class="contact-mark {platform}" aria-hidden="true"></span>
          <bdi class="chip-text" dir="ltr">@{handle}</bdi>
          <ArrowUpRight size={13}/>
        </button>
      {/if}
    {/each}
    {#if links.discord}
      {@const handle = links.discord.replace(/^@/, '')}
      <CopyButton text={handle} label={t('Copy') + ' · Discord · ' + handle}>
        <span class="contact-mark discord" aria-hidden="true"></span>
        <bdi class="chip-text" dir="ltr">{handle}</bdi>
      </CopyButton>
    {/if}
  </div>
{/if}

<style>
  .contacts { margin-top: 10px; }
</style>

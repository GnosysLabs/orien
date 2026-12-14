<script lang="ts">
  import type { Snippet } from 'svelte';
  import CopyButton from './CopyButton.svelte';
  import { display } from '../preferences.svelte.ts';
  import { shortAddress } from './format.ts';

  /** A person or wallet in a dialog: avatar, name, then a small copyable address. */
  let { role, name, address, avatar, detail, compact = false }: {
    role?: string; name: string; address?: string | null; avatar?: Snippet; detail?: string; compact?: boolean;
  } = $props();
  const { t } = display();
</script>

<div class="party" class:compact>
  {#if avatar}<div class="face">{@render avatar()}</div>{/if}
  <div class="text">
    {#if role}<small class="role">{role}</small>{/if}
    <strong>{name}</strong>
    {#if address || detail}
      <span class="meta">
        {#if address}<code dir="ltr" title={address}>{shortAddress(address)}</code>{/if}
        {#if detail}<span class="detail">{detail}</span>{/if}
      </span>
    {/if}
  </div>
  {#if address}<CopyButton text={address} label={t('Copy address')}/>{/if}
</div>

<style>
  .party { display: flex; align-items: center; gap: 13px; padding: 13px 10px 13px 14px; border-radius: 16px; background: var(--surface); border: 1px solid var(--divider); }
  .party.compact { padding: 10px 8px 10px 12px; gap: 11px; border-radius: 14px; }
  .face { flex: none; display: grid; }
  .text { flex: 1; min-width: 0; display: grid; gap: 1px; }
  .role { color: var(--dim); font-size: 11px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; }
  strong { font-size: 15.5px; font-weight: 600; letter-spacing: -.015em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .compact strong { font-size: 14px; }
  .meta { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 10px; color: var(--dim); font-size: 12px; }
  code { font: 11.5px/1.4 ui-monospace, Menlo, monospace; color: var(--dim); }
  .detail { font-variant-numeric: tabular-nums; }
</style>

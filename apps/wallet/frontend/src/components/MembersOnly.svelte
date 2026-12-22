<script lang="ts">
  import Lock from '@lucide/svelte/icons/lock';
  import { display } from '../preferences.svelte.ts';

  // What a page shows in its place while nobody is signed in: the same card on every one of them.
  let { why, signIn }: { why: string; signIn?: () => void } = $props();
  const { t } = display();
</script>

<div class="members">
  <Lock size={30}/><h2>{t('Members only')}</h2>
  <p>{why}</p>
  {#if signIn}<button onclick={signIn}>{t('Sign in')}</button>{/if}
</div>

<style>
  .members { box-sizing: border-box; position: relative; overflow: hidden; display: flex; flex-direction: column; align-items: center; justify-content: center;
    min-height: clamp(260px, 40cqi, 440px); padding: 24px; gap: 12px; border-radius: 18px; text-align: center; font-size: 14px; color: var(--ink); background: var(--screen-art); }
  h2 { margin: 0; font-size: clamp(19px, 3cqi, 26px); letter-spacing: -.025em; line-height: 1.18; font-weight: 600; }
  p { color: var(--quiet); max-width: 35ch; margin: 0 0 10px; overflow-wrap: anywhere; }
  button { min-height: 38px; padding: 0 14px; border-radius: 22px; background: var(--ink); color: var(--background); font-size: 13px; font-weight: 550; white-space: nowrap; }
  button:hover { opacity: .85; }
</style>

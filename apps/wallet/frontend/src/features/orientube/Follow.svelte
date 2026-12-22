<script lang="ts">
  // Follow is OrienTube's subscribe: the same follow as in Community. Their videos
  // join the Following tab, and new ones ring the bell.
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import UserCheck from '@lucide/svelte/icons/user-check';
  import { display } from '../../preferences.svelte.ts';
  import type { Person, Social } from '../../services/community.ts';
  import { feed } from '../community/feed.svelte.ts';

  let { person, social }: { person: Person; social: Social } = $props();
  const f = feed();
  const { t } = display();
</script>

<button class:solid={!social.you_follow} disabled={f.pending['follow' + person.id]} aria-pressed={social.you_follow}
  onclick={() => f.follow(person, !social.you_follow, social)}>
  {#if social.you_follow}<UserCheck size={16}/>{t('Following')}{:else}<UserPlus size={16}/>{t('Follow')}{/if}
</button>

<style>
  button { display:flex; align-items:center; justify-content:center; gap:7px; box-sizing:border-box; min-height:38px; padding:0 15px; cursor:pointer;
    border:1px solid var(--stroke); border-radius:22px; background:var(--panel); color:inherit; font:inherit; font-size:13px; font-weight:550; white-space:nowrap; }
  button:enabled:hover { background:var(--selected); }
  button.solid { background:var(--ink); color:var(--background); border-color:transparent; }
  button.solid.solid:enabled:hover { color:var(--background); background:var(--ink); opacity:.85; }
  button:focus-visible { outline:2px solid var(--ink); outline-offset:2px; }
  button:disabled { cursor:default; opacity:.55; }
</style>

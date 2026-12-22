<script lang="ts">
  // Who made the video being watched: their face and name open their page, with Follow beside them.
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import type { Profile, Social } from '../../services/community.ts';
  import { feed } from '../community/feed.svelte.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Follow from './Follow.svelte';

  let { name, viewer, open }: { name: string; viewer: number; open: () => void } = $props();
  const f = feed();
  const { t, settings } = display();
  let data = $state<{ profile: Profile; social: Social } | undefined>(untrack(() => f.cardNow(name)));
  let failed = $state(false);
  $effect(() => {
    const who = name;
    let live = true;
    untrack(() => { data = f.cardNow(who); failed = false; });
    f.card(who).then(read => { if (live) data = read; }, () => { if (live) failed = true; });
    return () => { live = false; };
  });
  const person = $derived(data?.profile.account);
</script>

<div class="maker">
  <button class="name" onclick={open}>
    <span class="portrait">{#if person || failed}<Avatar {name} id={person?.id} file={person?.picture} look={person?.look ?? null} size={40} load={f.picture}/>{/if}</span>
    <span class="who">{name}
      {#if data}<small>{data.social.followers.toLocaleString()} {settings.language !== 'en' ? t('Followers') : data.social.followers === 1 ? 'follower' : 'followers'}</small>{/if}
    </span>
  </button>
  {#if person && data && person.id !== viewer}<Follow {person} social={data.social}/>{/if}
</div>
{#if f.issue && !f.dialog}<p role="alert">{f.issue}</p>{/if}

<style>
  .maker { display:flex; flex-wrap:wrap; align-items:center; gap:10px 20px;
    /* Hats and ears stand well above the picture. */
    margin-top:28px; }
  .name { display:flex; align-items:center; gap:11px; min-width:0; padding:0; border:0; background:transparent; color:var(--ink); font:inherit;
    font-size:14px; font-weight:570; line-height:1.3; text-align:left; overflow-wrap:anywhere; cursor:pointer; }
  .name:hover { opacity:.8; }
  .name:focus-visible { outline:2px solid var(--ink); outline-offset:4px; border-radius:8px; }
  .portrait { flex:none; width:40px; height:40px; border-radius:50%; background:var(--selected); }
  .who { min-width:0; }
  small { display:block; min-height:1.3em; font-size:12.5px; font-weight:400; color:var(--quiet); }
  p { margin:10px 0 0; font-size:13px; color:var(--danger); }
</style>

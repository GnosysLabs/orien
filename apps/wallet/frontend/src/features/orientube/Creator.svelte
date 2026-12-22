<script lang="ts">
  // The top of a creator's page: who they are on Orien Network, from the same
  // profile Community shows. Their name is there at once; the rest fills in.
  import { untrack } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { problem, type Profile, type Social } from '../../services/community.ts';
  import { feed } from '../community/feed.svelte.ts';
  import Head from '../community/Head.svelte';
  import { words } from './words.svelte.ts';

  let { name, videos, viewer, edit }: { name: string; videos: string; viewer: number; edit?: () => void } = $props();
  const f = feed();
  const { t, settings } = display();
  let data = $state<{ profile: Profile; social: Social } | undefined>(untrack(() => f.cardNow(name)));
  let issue = $state('');
  let tries = $state(0);
  $effect(() => {
    const who = name;
    void tries;
    let live = true;
    untrack(() => { data = f.cardNow(who); issue = ''; });
    f.card(who).then(read => { if (live) data = read; }, e => { if (live) issue = problem(e); });
    return () => { live = false; };
  });
  const person = $derived(data?.profile.account);
  let asWritten = $state(false);
  const bio = $derived(words.of(settings.language, '@' + name, person?.bio));
  $effect(() => { if (words.on && person?.bio) void words.wantBio(viewer, settings.language, name, person.bio); });
</script>

<Head {name} page="orientube" profile={data?.profile} social={data?.social} {viewer} {videos} {edit}
  bio={bio && !asWritten ? bio : undefined} ready={!!person || !!issue}>
  {#snippet original()}
    {#if bio}<button class="tube-original" onclick={() => asWritten = !asWritten}>{t(asWritten ? 'Show translation' : 'Show original')}</button>{/if}
  {/snippet}
  {#if issue && !data}<p role="alert">{issue} <button class="again" onclick={() => tries++}>{t('Try again')}</button></p>
  {:else if f.issue && !f.dialog}<p role="alert">{f.issue}</p>{/if}
</Head>

<style>
  button { cursor:pointer; color:inherit; font:inherit; border:0; padding:0; background:transparent; }
  button:focus-visible { outline:2px solid var(--ink); outline-offset:2px; }
  .again { color:var(--ink); text-decoration:underline; }
  .tube-original { display:block; margin-top:6px; font-size:12.5px; color:var(--quiet); }
  .tube-original:hover { color:var(--ink); }
  .tube-original, [role=alert] { margin-inline:clamp(14px,2.2cqi,26px); }
  [role=alert] { color:var(--danger); font-size:13px; }
</style>

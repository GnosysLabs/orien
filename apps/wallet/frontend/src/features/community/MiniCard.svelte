<script lang="ts">
  import { untrack } from 'svelte';
  import { problem, type Person, type Profile as Account, type Social } from '../../services/community.ts';
  import { lookOf } from '../looks/known.svelte.ts';
  import { feed } from './feed.svelte.ts';
  import Profile from './Profile.svelte';

  // The clicked small profile card. It never waits behind a loading line: it opens at
  // once with what the face already showed (name, picture, look) and fills in the bio,
  // counts and buttons when they arrive. A face the mouse passed over is already read.
  let { name, person }: { name: string; person?: Partial<Person> } = $props();
  const f = feed();
  let data = $state<{ profile: Account; social: Social }>(untrack(() => f.cardNow(name)) as never);
  let issue = $state('');
  $effect(() => {
    const who = name, id = person?.id;
    let live = true;
    untrack(() => { data = f.cardNow(who) as never; issue = ''; });
    f.card(who, id).then(read => { if (live) data = read; }, e => { if (live) issue = problem(e); });
    return () => { live = false; };
  });
  const guess = $derived.by<Account>(() => {
    const you = f.you && f.you.name.toLowerCase() === name.toLowerCase() ? f.you : undefined;
    const base = you ?? person ?? {};
    return {
      account: { ...base, id: base.id ?? 0, name: base.name ?? name, look: base.look ?? lookOf(base.id ? base : name) },
      // Until the profile is read, Message waits for a known account.
      wallets: [], takes_messages: base.id ? undefined : false,
    };
  });
</script>

<Profile profile={data?.profile ?? guess} social={data?.social} mini/>
{#if issue && !data}<p class="issue" role="alert">{issue}</p>{/if}

<style>
  .issue { margin: 0; padding: 0 16px 16px; color: var(--dim); font-size: 13px; }
</style>

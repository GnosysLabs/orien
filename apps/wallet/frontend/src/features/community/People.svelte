<script lang="ts">
  import { display } from '../../preferences.svelte.ts';
  import type { Person, Social } from '../../services/community.ts';
  import Avatar from '../messages/Avatar.svelte';
  import Name from '../looks/Name.svelte';
  import { lookOf } from '../looks/known.svelte.ts';
  import { feed } from './feed.svelte.ts';

  let { people, person, counts, blocked }: { people?: Person[]; person?: Person; counts?: Social; blocked?: boolean } = $props();
  const { t, settings } = display();
  const f = feed();
</script>

{#if counts && person}
  <div class="chip-row counts">
    <button class="ui-chip" onclick={() => f.dialog = {kind:'list',person:person!,which:'following'}}>
      <b>{counts.following.toLocaleString()}</b> {t('Following')}
    </button>
    <button class="ui-chip" onclick={() => f.dialog = {kind:'list',person:person!,which:'followers'}}>
      <b>{counts.followers.toLocaleString()}</b> {counts.followers === 1 && settings.language === 'en' ? 'Follower' : t('Followers')}
    </button>
    {#if counts.follows_you}<span class="ui-chip">Follows you</span>{/if}
  </div>
{/if}
{#each people ?? [] as p (p.id)}
  <div class="row">
    <button aria-label={p.name} data-mp-name={p.name} data-mp-id={p.id} disabled={blocked} onclick={() => f.dialog = { kind:'card', name:p.name, person:p }}>
      <Avatar name={p.name} id={p.id} file={p.picture} look={p.look} size={30} load={f.picture}/>
    </button>
    <button class="grow name who" disabled={blocked} onclick={() => f.profile(p.name)}>
      <Name name={p.name} look={lookOf(p)}/>{#if p.bio}<small class="crop">{p.bio}</small>{/if}
    </button>
    {#if blocked}
      <button class="action tiny" disabled={f.pending['block'+p.id]} onclick={() => f.run('block'+p.id, async () => {
        await f.call({ kind:'block', id:p.id, block:false });
        f.dialog = undefined;
        f.home(); void f.loadRail(true); f.toast('Unblocked ' + p.name);
      })}>{t('Unblock')}</button>
    {:else if !p.you && p.id !== f.you?.id}
      <button class="action tiny" aria-pressed={!!p.you_follow} disabled={f.pending['follow'+p.id]}
        onclick={() => f.follow(p,!p.you_follow)}>{t(p.you_follow ? 'Following' : 'Follow')}</button>
    {/if}
  </div>
{/each}

<style>
  .counts { margin: 12px 0 6px; }
  .counts button { color: var(--dim); }
  small { display: block; font-weight: 400; }
  /* The name crops itself; cropping the whole button cut a glowing name's light. */
  .who { min-width: 0; overflow: visible; }
</style>

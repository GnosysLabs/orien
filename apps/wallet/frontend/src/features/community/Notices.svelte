<script lang="ts">
  import { onMount } from 'svelte';
  import { display } from '../../preferences.svelte.ts';
  import { headlines, units, type Notice } from '../../services/community.ts';
  import Avatar from '../messages/Avatar.svelte';
  import { feed } from './feed.svelte.ts';

  const f = feed();
  const { t } = display();
  let read = $state<Notice[]>();
  onMount(() => {
    void f.run('notices',async () => {
      const result = await f.call({kind:'notices'});
      if (f.dialog?.kind !== 'notices') return;
      read = result.notices;
      if (read.some(n => n.unseen)) await f.call({kind:'seen'});
      f.notices = result.notices.map(n => ({ ...n, unseen:false }));
    });
  });
  function label(n: Notice) {
    const names = n.people?.map(p => p.name).join(', ') || n.name || 'Someone';
    const theirs = n.post_kind && n.post_kind !== 'post' ? 'the network’s post about you' : n.reply ? 'your reply' : 'your post';
    const emoji = n.emojis?.join(' ') || '';
    const action: Record<string,string> = {
      reply:'replied to ' + theirs, also:'also replied to a post you replied to', react:'reacted ' + emoji + ' to ' + theirs,
      message:'wrote to you', room_reply:'replied to you in the group chat', room_react:'reacted ' + emoji + ' to your group message',
      room_mention:'mentioned you in the group chat', mention:'mentioned you in a ' + (n.reply ? 'reply' : 'post'),
      repost:'reposted ' + theirs, quote:'quoted your post', follow:'followed you', tip:'tipped you ' + units(n.orn) + ' ORN',
    };
    if (n.kind === 'network') return 'Orien Network · ' + (headlines[n.post_kind || ''] || 'News about you');
    return names + (n.others ? ' and ' + n.others + ' more' : '') + ' ' + (action[n.kind] || '');
  }
  function open(n: Notice) {
    if (n.kind === 'message' && n.conversation) f.actions.message({conversation:n.conversation});
    else if (n.kind.startsWith('room_')) f.actions.message({room:n.message ?? 0});
    else if (n.kind === 'follow' && n.people?.[0]) f.profile(n.people[0].name);
    else if (n.post) f.post(n.post);
  }
</script>

{#if !read && f.pending.notices}<div class="notice">{t('Loading…')}</div>
{:else}
  {#each read ?? f.notices as n}
    {@const p = n.people?.[0]}
    <button class="row" class:unseen={n.unseen} onclick={() => open(n)}>
      <Avatar name={p?.name ?? n.name ?? 'Orien'} file={p?.picture} kind={n.kind === 'network' ? 'room' : 'direct'} load={f.picture} size={29}/>
      <div class="grow">{label(n)}{#if n.text}<div class="muted crop">{n.text}</div>{/if}
        <small>{new Date(n.time * 1000).toLocaleString()}</small></div>
    </button>
  {:else}<p class="notice">{t('Nothing here yet.')}</p>{/each}
{/if}

<style>
  .row { border-bottom: 1px solid var(--divider); padding: 12px 0; }
  .unseen::after { content: ''; background: var(--accent); border-radius: 50%; width: 7px; height: 7px; }
</style>

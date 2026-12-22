<script lang="ts">
  import { lift } from '../../components/popup.ts';
  import ShareDialog from '../collectables/ShareDialog.svelte';
  import { sharing } from '../collectables/share.ts';
  import PostCard from '../messages/PostCard.svelte';
  import type { Post } from '../../services/community.ts';
  import { feed } from './feed.svelte.ts';
  import { postLine, postLink } from './postLink.ts';

  // The sheet that shares a post to the group chat or a direct message.
  let { post, close }: { post: Post; close: () => void } = $props();
  const f = feed();
  const scope = sharing();
  /** The group chat keeps which post it is, so apps from before the link draw it too. */
  async function room(body: string) {
    const sent = await f.call({ kind: 'share', id: post.id, body });
    if (!sent.id) throw 'unconfirmed';
  }
</script>

{#if scope?.viewer}
  <!-- Over the whole window, not just the panel it was opened from. -->
  <div><div use:lift><ShareDialog viewer={scope.viewer} url={postLink(post.id)} line={postLine(post)} community={false} {room} {close}>
    {#snippet preview()}<div class="card" inert><PostCard {post} picture={f.picture} open={() => {}} youtube={undefined} spoken={f.translations[post.id]} translating={f.translating}/></div>{/snippet}
  </ShareDialog></div></div>
{/if}

<style>
  .card { display: grid; grid-template-columns: min(420px, 100%); justify-content: center; max-height: min(62vh, 560px); overflow: hidden; padding: 26px 22px; }
</style>

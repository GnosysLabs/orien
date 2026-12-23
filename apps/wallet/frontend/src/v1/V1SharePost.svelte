<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { Display, setDisplay } from '../preferences.svelte.ts';
  import ShareDialog from '../features/collectables/ShareDialog.svelte';
  import { setSharing } from '../features/collectables/share.ts';
  import { postLine, postLink } from '../features/community/postLink.ts';
  import PostCard from '../features/messages/PostCard.svelte';
  import { setupRobots } from '../services/robots.ts';
  import type { Post } from '../services/community.ts';
  import { collectablesClient, findPeople, refusal, sendPiece } from './collectables-client.ts';
  import type { Invoke } from './crew-client.ts';
  import './phone-pieces.css';

  // 2.0's share sheet for a post in the 1.x Community: the group chat keeps which post it is
  // by itself, a direct message gets its link.
  let { language, post, spoken, translating, viewer, invoke, current, sent, close }: {
    language: string; post: Post;
    /** Its translation, unless its original is showing, and whether posts are translated at all. */ spoken?: string | null; translating?: boolean;
    viewer: number; invoke: Invoke; current: () => boolean;
    /** The Market's answer once it's in the group chat. */
    sent?: (receipt: unknown) => void; close: () => void;
  } = $props();
  setDisplay(new Display({ language: untrack(() => language) }));
  onDestroy(setupRobots());
  const client = untrack(() => collectablesClient({ invoke, viewer, current }));
  setSharing({ client, get viewer() { return viewer; }, send: untrack(() => sendPiece(invoke, current)), people: untrack(() => findPeople(invoke, () => viewer, current)) });

  async function room(caption: string) {
    if (!current()) throw 'account-changed';
    let receipt: { id?: number } | null;
    try { receipt = await invoke<{ id?: number } | null>('market_call', { method: 'POST', path: '/room/messages', body: { body: caption, post: post.id } }); }
    catch (e) { throw refusal(e); }
    if (!receipt?.id) throw 'unconfirmed';
    sent?.(receipt);
  }
  onMount(() => {
    // The 1.x app switched account, locked or signed out under the sheet.
    const timer = setInterval(() => { if (!current()) close(); }, 1000);
    return () => clearInterval(timer);
  });
</script>

<div class="phone-pieces">
  <ShareDialog {viewer} url={postLink(post.id)} line={postLine(post)} community={false} {room} {close}>
    {#snippet preview()}<div class="v1-share-post" inert><PostCard {post} picture={client.picture} open={() => {}} {spoken} {translating}/></div>{/snippet}
  </ShareDialog>
</div>

<style>
  .v1-share-post { display: grid; grid-template-columns: min(420px, 100%); justify-content: center; padding: 26px 22px; }
  @media (max-width: 680px) and (orientation: portrait) {
    /* Room for the sheet's own close button over it. */
    .v1-share-post { padding: 56px 16px 14px; max-height: 46vh; overflow: hidden; align-content: start; }
  }
</style>

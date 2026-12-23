import type { CommunityClient, Post } from '../../services/community.ts';
import { Poller } from '../../services/exchange.ts';
import { newest, newPost, postsEvery, postsOf, postsRequest } from '../../services/newPosts.ts';

const KEY = 'community-newest-seen';

/** The dot beside Community: on until Community is first opened on this device, then whenever someone else posts. */
export class NewPosts {
  private posts = $state.raw<Post[]>([]);
  /** The highest post number seen here. */
  private seen = $state(0);
  private watching = false;
  /** The next read counts as seen: Community is open, or was a moment ago. */
  private catchUp = $state(false);

  constructor() {
    try {
      const saved = Number(localStorage.getItem(KEY));
      if (Number.isSafeInteger(saved)) this.seen = saved;
    } catch { /* Optional */ }
  }

  get any() { return !this.catchUp && newPost(this.posts, this.seen); }

  watch(client: CommunityClient, viewer: number | null) {
    let stopped = false;
    const poller = new Poller(async () => {
      const posts = postsOf(await client.request(viewer, postsRequest));
      // An answer for the account just left would call its posts someone else's.
      if (!posts || stopped) return;
      this.posts = posts;
      if (this.catchUp) { this.see(); this.catchUp = this.watching; }
    }, postsEvery, () => document.hidden);
    this.again = () => { void poller.tick(); };
    poller.start();
    document.addEventListener('visibilitychange', this.again);
    return () => { stopped = true; this.posts = []; poller.stop(); document.removeEventListener('visibilitychange', this.again); };
  }
  private again = () => {};

  /** While Community is open every post is seen; one more read on leaving takes in the last ones it showed. */
  visit() {
    this.watching = this.catchUp = true;
    this.see();
    this.again();
    return () => { this.watching = false; this.again(); };
  }

  private see() {
    const seen = newest(this.posts, this.seen);
    if (seen === this.seen) return;
    this.seen = seen;
    try { localStorage.setItem(KEY, String(seen)); } catch { /* In-memory only. */ }
  }
}

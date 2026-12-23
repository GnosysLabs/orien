// Whether Community has a post this device hasn't shown yet: what the dot
// beside Community in the sidebar stands for.
import { visible, type Page, type Post } from './community.ts';

/** People's newest posts, and two minutes between reads of them: a page of posts is a heavy answer. */
export const postsRequest = { kind: 'feed', only: 'people' } as const;
export const postsEvery = 120_000;

/** Post numbers only go up, so the highest one seen tells old from new. A
 *  repost carries the number of the post it shares: an old post brought back
 *  up isn't new. People blocked either way are left out by the Market. */
export const newPost = (posts: Post[], seen: number) =>
  posts.some(p => visible(p) && p.kind === 'post' && !p.mine && p.id > seen);

/** The highest post number seen, with this page's added. */
export const newest = (posts: Post[], seen: number) => posts.reduce((n, p) => Math.max(n, p.id), seen);

/** The posts of an answer, or null when it isn't a page of them. */
export function postsOf(page: unknown): Post[] | null {
  const posts = (page as Partial<Page> | null)?.posts;
  return Array.isArray(posts) ? posts.filter(p => Number.isSafeInteger(p?.id)) : null;
}

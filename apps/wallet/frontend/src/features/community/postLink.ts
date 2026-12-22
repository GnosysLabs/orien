import type { Post } from '../../services/community.ts';

// A Community post sent in a direct message: a link on the last line, drawn as the post itself.
// The card shows the post as the Market has it now. Nothing it shows comes from the message,
// which anyone can type. (The group chat keeps which post a message shares by itself.)
export type LinkedPost = { post: number; url: string; caption: string;
  /** The message also says whose post it is in words, for apps that can't draw it. */ line: boolean };

const link = /(?:^|\n)(https:\/\/orien\.network\/community\/\?post=([1-9]\d{0,11}))$/;
const words = /(?:^|\n)A post on Orien(?: by [A-Za-z0-9_]{1,20})?(?:: “[^\n]*”)?$/;
export const postLink = (id: number) => 'https://orien.network/community/?post=' + id;

/** What apps from before the card show with the link, in English like the rest of what they don't know. */
export function postLine(p: Pick<Post, 'kind' | 'body' | 'author'>) {
  const author = p.kind === 'post' ? p.author?.name : undefined;
  // No links from the post itself: a chat would play or preview them under the message.
  const said = p.kind === 'post' ? [...p.body.replace(/https?:\/\/\S+/gi, ' ').replace(/\s+/g, ' ').trim()] : [];
  const short = said.length > 100 ? said.slice(0, 99).join('').trimEnd() + '…' : said.join('');
  return 'A post on Orien' + (author ? ' by ' + author : '') + (short ? ': “' + short + '”' : '');
}

/** The post a message shares: only an exact link on its last line counts. */
export function linkedPost(body?: string | null): LinkedPost | undefined {
  const match = link.exec(body ?? '');
  if (!body || !match) return;
  const said = body.slice(0, match.index).trimEnd();
  const line = words.exec(said);
  return { post: Number(match[2]), url: match[1]!, line: !!line, caption: line ? said.slice(0, line.index).trimEnd() : said };
}

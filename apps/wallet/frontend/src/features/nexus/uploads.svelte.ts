import type { CommunityClient, Results } from '../../services/community.ts';

type Channel = Results['nexus_youtube'];
type Entry = { channel?: Channel; checked: number; failed?: string };

export const updateWallet = 'This wallet version can’t load YouTube. Open the latest desktop build.';
export function channelProblem(e: unknown) {
  if (/unknown variant.*nexus_youtube|invalid args.*community_request/i.test(String(e))) return updateWallet;
  if (e === 'invalid' || e === 'not-found') return 'Channel not found. Try its YouTube channel ID.';
  return 'Couldn’t reach the YouTube feed. Try again in a moment.';
}

// Never send a user-supplied URL to the network. Native code only accepts IDs and handles.
export function channelKey(text: string) {
  let key = text.trim();
  if (/^(?:https?:\/\/)?(?:(?:www|m)\.)?youtube\.com\//i.test(key)) {
    try {
      const url = new URL(key.includes('://') ? key : 'https://' + key);
      const [, path, value] = url.pathname.split('/');
      key = decodeURIComponent(path === 'channel' ? value ?? '' : path ?? '');
    } catch { return ''; }
  }
  return /^(?:UC[a-zA-Z0-9_-]{22}|@[\p{L}\p{N}_.·-]{1,60})$/u.test(key) ? key : '';
}

export class Uploads {
  entries = $state.raw<Record<string, Entry>>({});
  private pending = new Map<string, Promise<Channel>>();

  load(client: CommunityClient, key: string) {
    const existing = this.pending.get(key);
    if (existing) return existing;
    const task = client.request(null, { kind: 'nexus_youtube', channel: key }).then(channel => {
      if (!channel || !/^UC[\w-]{22}$/.test(channel.id)) throw 'unavailable';
      this.entries = { ...this.entries, [channel.id]: { channel, checked: Date.now() } };
      return channel;
    }).finally(() => this.pending.delete(key));
    this.pending.set(key, task);
    return task;
  }

  async refresh(client: CommunityClient, ids: string[], active: () => boolean, retry = false) {
    const queue = ids.filter(id => {
      const entry = this.entries[id];
      return !entry || (entry.failed && retry) || Date.now() - entry.checked > (entry.failed ? 60000 : 600000);
    });
    // Limit concurrent reads, including after opening a large saved board.
    const worker = async () => {
      while (queue.length && active() && !document.hidden) {
        const id = queue.shift()!;
        try { await this.load(client, id); }
        catch (error) {
          this.entries = { ...this.entries, [id]: { channel: this.entries[id]?.channel, checked: Date.now(), failed: channelProblem(error) } };
        }
      }
    };
    await Promise.all([worker(), worker()]);
  }
}

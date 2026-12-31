import { awardByKey, type Achievement } from './achievements.ts';
import type { CommunityClient } from '../../services/community.ts';

// One instance for the Live wallet. The server owns outstanding awards. A
// temporary dismissal hides only the banner, never the entry in the bell.
export class StampActivity {
  viewer = $state<number>();
  requests = $state(0);
  unread = $state.raw<Achievement[]>([]);
  private acknowledged = new Set<string>();
  generation = 0;

  start(viewer?: number) {
    this.generation++;
    this.viewer = viewer;
    this.requests = 0;
    this.unread = [];
    this.acknowledged.clear();
  }

  forViewer(viewer?: number) {
    return viewer && viewer === this.viewer ? this.unread : [];
  }

  receive(data: { viewer: number; unreadStamps?: string[]; count?: number }) {
    if (this.viewer !== data.viewer) return;
    this.generation++;
    if (data.count !== undefined) this.requests = data.count;
    if (!Array.isArray(data.unreadStamps)) return;
    this.unread = data.unreadStamps.flatMap(key => {
      const stamp = awardByKey(key);
      return stamp && !this.acknowledged.has(key) ? [stamp] : [];
    });
  }

  async viewed(client: CommunityClient, viewer: number, stamp: string) {
    if (!this.forViewer(viewer).some(s => s.key === stamp)) return;
    this.generation++;
    this.acknowledged.add(stamp);
    this.unread = this.unread.filter(s => s.key !== stamp);
    try {
      const book = await client.request(viewer, { kind:'passport', change:{ action:'viewed', stamp } });
      if (book.viewer !== viewer) throw 'account-changed';
    } catch {
      // A later inbox refresh can restore the entry if the receipt failed.
      if (this.viewer === viewer) this.acknowledged.delete(stamp);
    }
  }
}

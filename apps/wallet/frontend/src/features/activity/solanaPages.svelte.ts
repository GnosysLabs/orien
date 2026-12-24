import type { ActivityEntry, Asset } from '../../services/wallet.ts';
import type { HistoryPage, PortfolioClient } from '../../services/portfolio.ts';

// The native snapshot already includes the first page. Keep older pages
// only while the open wallet, asset and first-page cursor still match.
export class SolanaPages {
  entries = $state.raw<ActivityEntry[]>([]);
  busy = $state(false);
  failed = $state(false);
  incomplete = $state(false);
  next = $state<string | null>(null);
  constructor(private owner: string, private unit: Asset['unit'], cursor?: string | null) {
    this.next = cursor ?? null;
  }

  async load(client: PortfolioClient) {
    if (!this.next || this.busy || this.unit === 'ORN') return;
    this.busy = true;
    this.failed = false;
    try {
      const page = await client.request<HistoryPage>(this.owner, {
        kind: 'history', chain: -1, unit: this.unit, cursor: this.next,
      });
      if (page.next === this.next) throw 'Repeated page';
      const previous = new Set(this.entries.map(row => row.reference));
      this.entries = [...this.entries, ...page.entries.filter(row => !previous.has(row.hash)).map((row): ActivityEntry => ({
        direction: row.sent ? 'sent' : 'received', kind: 'payment', amount: row.amount, fee: row.fee,
        counterparty: row.peer, time: row.time, reference: row.hash, finalized: row.finalized, note: row.note ?? null,
      }))];
      this.incomplete ||= page.incomplete;
      this.next = page.next;
    } catch {
      this.failed = true;
    } finally {
      this.busy = false;
    }
  }
}

import { phone } from '../../platform.ts';
import { checkFleet, checkView, lostRigs, machines, record, speed, unusedRigs, validThreads,
  type Fleet, type Miner, type MinerAction, type MinerView, type Point, type RigEdit } from '../../services/miner.ts';

/** Between two removals, in milliseconds. */
const CLEAR_GAP = 450;

// Owned by the unlocked workspace, not by a tab. Navigating away keeps
// sampling, but lock/switch retires all outstanding responses and timers.
export class MiningSession {
  readonly client: Miner;
  view = $state.raw<MinerView>();
  points = $state.raw<Point[]>([]);
  now = $state(Date.now());
  pending = $state<MinerAction['kind']>();
  stale = $state(false);
  error = $state('');
  fleet = $state.raw<Fleet | null>();
  rigError = $state('');
  editing = $state(false);
  /** How far the removal of unused rigs is. */
  clearing = $state.raw<{ done: number; of: number }>();
  listing = $state(false);
  pairing = $state(false);
  /** Since when reads of the rigs have failed. */
  private failing = $state<number>();
  rows = $derived(this.fleet ? machines(this.fleet, this.stale ? undefined : this.view?.status, this.now,
    lostRigs(this.failing, this.now)) : []);
  // Sum the deduplicated rows. Before this app's first successful report
  // (or while signed out) its local speed isn't in the list yet.
  missingLocal = $derived(!this.stale && speed(this.view?.status) > 0 &&
    !this.fleet?.rigs.some(r => r.id === this.fleet?.this));
  total = $derived(this.rows.reduce((sum, r) => r.mining ? sum + r.tries_per_second : sum,
    this.missingLocal ? speed(this.view?.status) : 0));
  // Until both this computer and the rigs have answered, the total is only part of itself.
  get ready() {
    return (phone || this.stale || !!this.view) &&
      (!this.client.list || this.fleet !== undefined || !!this.rigError);
  }
  active = $derived(!!(this.view?.status.running || this.view?.paused));
  private serial = 0;
  private rigSerial = 0;
  private disposed = false;
  private polling = false;
  private asked = 0;

  constructor(client: Miner) {
    this.client = client;
    this.points = client.history ?? [];
  }

  watch(visible: () => boolean, hidden: () => boolean) {
    void this.refresh();
    if (!hidden()) void this.loadRigs();
    let ticks = 0;
    const timer = setInterval(() => {
      this.now = Date.now();
      ++ticks;
      if (ticks % (visible() ? 2 : 10) === 0) void this.refresh();
      const remote = this.rows.some(r => r.id !== this.fleet?.this && r.mining);
      const every = this.rigsOpen ? 5 : remote || this.failing ? 15 : 60;
      // By the clock, not by ticks: a window in the background ticks slowly, and should catch up as soon as it is back.
      if (!hidden() && this.now - this.asked >= every * 1000) void this.loadRigs();
    }, 1000);
    return () => {
      this.disposed = true;
      ++this.serial;
      ++this.rigSerial;
      clearInterval(timer);
    };
  }

  private accept(result: MinerView) {
    this.view = checkView(result);
    this.stale = false;
    this.now = Date.now();
    this.points = record(this.points, result.status, this.now);
  }

  async refresh() {
    // An iPhone has no miner of its own to ask: only its rigs are shown.
    if (phone || this.disposed || this.pending || this.polling) return;
    this.polling = true;
    const id = this.serial;
    try {
      const result = await this.client.command({ kind: 'status' });
      if (id === this.serial) this.accept(result);
    } catch {
      if (id === this.serial) this.stale = true;
    } finally { this.polling = false; }
  }

  async act(action: MinerAction) {
    if (this.disposed || this.pending || !this.view || (this.stale && action.kind !== 'stop')) return;
    if ('threads' in action && !validThreads(action.threads, this.view.status.cores)) {
      this.error = 'invalid';
      return;
    }
    const id = ++this.serial;
    this.pending = action.kind;
    this.error = '';
    try {
      const result = await this.client.command(action);
      if (id === this.serial) this.accept(result);
    } catch (error) {
      if (id !== this.serial) return;
      this.error = typeof error === 'string' ? error : 'unavailable';
      this.stale = true;
    } finally {
      this.pending = undefined;
      // Reconcile ambiguous failures. Never retry a write automatically.
      if (this.stale) void this.refresh();
    }
  }

  rigsOpen = false;
  closeRigs() {
    this.rigsOpen = false;
    ++this.rigSerial;
    this.listing = false;
    this.pairing = false;
    if (this.fleet?.code) this.fleet = { ...this.fleet, code: undefined };
  }

  async loadRigs(pairing = this.pairing, force = false) {
    if (this.disposed || this.editing || !this.client.list || (this.listing && !force)) return;
    const id = ++this.rigSerial;
    this.listing = true;
    this.asked = Date.now();
    this.pairing = pairing;
    if (!pairing && this.fleet?.code) this.fleet = { ...this.fleet, code: undefined };
    try {
      const next = checkFleet(await this.client.list(pairing));
      if (id !== this.rigSerial) return;
      this.rigError = '';
      this.failing = undefined;
      if (this.fleet && this.fleet.viewer !== next.viewer) {
        this.pairing = false;
        this.fleet = { ...next, code: undefined };
      } else this.fleet = next;
    } catch (error) {
      if (id !== this.rigSerial) return;
      if (error === 'signed-out' || error === 'account-changed') {
        this.fleet = null;
        this.pairing = false;
      } else {
        this.rigError = 'unavailable';
        this.failing ??= Date.now();
        if (this.fleet) this.fleet = { ...this.fleet, code: undefined };
      }
    } finally { if (id === this.rigSerial) this.listing = false; }
  }

  async edit(change: RigEdit) {
    if (this.disposed || this.editing || !this.client.edit || !this.fleet) return false;
    this.editing = true;
    ++this.rigSerial;
    this.listing = false;
    if (change.kind === 'rotate') this.fleet = { ...this.fleet, code: undefined };
    try {
      await this.client.edit(this.fleet.viewer, change);
      return true;
    } catch (error) {
      if (error === 'account-changed' || error === 'signed-out') this.fleet = null;
      return false;
    } finally {
      this.editing = false;
      void this.loadRigs();
    }
  }

  /** Removes those of `ids` that are still unused, one by one. */
  async clear(ids: string[]) {
    const { edit, list } = this.client;
    if (this.disposed || this.editing || !edit || !list || !this.fleet) return false;
    const viewer = this.fleet.viewer;
    this.editing = true;
    ++this.rigSerial;
    this.listing = false;
    try {
      // One may have started again while the question was open.
      const fresh = checkFleet(await list.call(this.client, false));
      if (fresh.viewer !== viewer) throw 'account-changed';
      const going = unusedRigs(fresh).filter(r => ids.includes(r.id));
      for (const [done, rig] of going.entries()) {
        if (this.disposed) return false;
        this.clearing = { done, of: going.length };
        // A long batch can span multiple reports. Recheck before each removal.
        if (done) {
          await new Promise(resolve => setTimeout(resolve, CLEAR_GAP));
          const latest = checkFleet(await list.call(this.client, false));
          if (latest.viewer !== viewer) throw 'account-changed';
          if (!unusedRigs(latest).some(r => r.id === rig.id)) continue;
        }
        if (this.disposed) return false;
        try {
          await edit.call(this.client, viewer, { kind: 'remove', id: rig.id });
        } catch (error) {
          if (error !== 'not-found') throw error;
        }
        if (this.fleet) this.fleet = { ...this.fleet, rigs: this.fleet.rigs.filter(r => r.id !== rig.id) };
      }
      return true;
    } catch (error) {
      if (error === 'account-changed' || error === 'signed-out') this.fleet = null;
      return false;
    } finally {
      this.clearing = undefined;
      this.editing = false;
      void this.loadRigs();
    }
  }
}

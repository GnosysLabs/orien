import { createContext } from 'svelte';
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { official, recipientProfile, type Recipient, type RecipientProfile } from '../../services/payments.ts';
import type { Page } from '../../services/staking.ts';
import type { WalletControls } from '../../services/wallet.ts';
import { isTrade, type Row } from './activity.ts';
import { remember } from '../looks/known.svelte.ts';

// A payment to a validator's operator is still a payment to a person.
function validator(entry: Row, owner: string) {
  if (entry.direction === 'received' && entry.kind === 'fees') return entry.counterparty || owner;
  if (entry.note === 'commission') return owner;
  if (entry.kind === 'unstaked') return entry.counterparty || owner;
  if (entry.note === 'staked' || entry.note === 'unstake') return entry.counterparty;
  return null;
}

export const [useProfiles, provideProfiles] = createContext<() => ActivityProfiles>();

// Scoped to the open wallet. Load metadata in batches for the displayed page,
// and only fetch the actual photos when an avatar scrolls into view.
export class ActivityProfiles {
  private owner: string;
  private controls?: WalletControls;
  private people = new SvelteMap<string, RecipientProfile>();
  private validators = new SvelteMap<string, Page>();
  private checked = new Map<string, number>();
  private answered = new SvelteSet<string>();
  private listed = 0;
  private pictures = new Map<string, Promise<string>>();

  constructor(owner: string, controls?: WalletControls) {
    this.owner = owner;
    this.controls = controls;
  }

  lookup(entries: Row[]) {
    const { staking } = this.controls ?? {};
    const now = Date.now();
    if (staking && now >= this.listed && entries.some(e => validator(e, this.owner))) {
      this.listed = now + 60_000;
      void staking.validators().then(({ validators }) => {
        this.validators.clear();
        for (const v of validators) if (v.profile) this.validators.set(v.account, v.profile);
      }).catch(() => { this.listed = 0; });
    }
    this.lookupPeople(entries.flatMap(entry =>
      entry.counterparty && !isTrade(entry) && !validator(entry, this.owner) ? [entry.counterparty] : []));
  }

  lookupPeople(visible: string[]) {
    const payments = this.controls?.payments;
    if (!payments?.pictures) return;
    const now = Date.now();
    const addresses: string[] = [];
    for (const address of visible) {
      if (official[address] || (this.checked.get(address) ?? 0) > now) continue;
      this.checked.set(address, now + 300_000);
      addresses.push(address);
    }
    for (let i = 0; i < addresses.length; i += 100) {
      const batch = addresses.slice(i, i + 100);
      void payments.pictures(batch).then(results => {
        for (const address of batch) {
          const profile = recipientProfile(results[address]);
          if (profile) this.people.set(address, profile);
          else this.people.delete(address);
          // What they wear, for their name and frame anywhere in the app.
          if (profile?.look !== undefined) remember(profile);
          this.answered.add(address);
        }
      }).catch(() => {
        for (const address of batch) {
          this.checked.delete(address);
          this.answered.add(address);
        }
      });
    }
  }

  // Who an address belongs to on Orien Network, as last looked up.
  profile(address: string): RecipientProfile | undefined {
    return this.people.get(address);
  }

  // Whether a lookup of `address` has finished, found someone or not.
  looked(address: string) {
    return this.answered.has(address) || !this.controls?.payments?.pictures;
  }

  readonly picture = (file: string) => {
    const cached = this.pictures.get(file);
    if (cached) return cached;
    const { payments, community, messages } = this.controls ?? {};
    const load = payments?.picture ?? community?.picture ?? messages?.picture;
    if (!load) return Promise.reject();
    const request = load(file);
    if (this.pictures.size >= 48) this.pictures.delete(this.pictures.keys().next().value!);
    this.pictures.set(file, request);
    void request.catch(() => { if (this.pictures.get(file) === request) this.pictures.delete(file); });
    return request;
  };

  recipient(address: string, book: Map<string, Recipient>, selected?: Recipient): Recipient | undefined {
    const saved = book.get(address);
    const choice = selected?.address === address ? selected : undefined;
    if (saved) return choice?.picture && !saved.source ? { ...saved, picture: choice.picture } : saved;
    if (choice && choice.name !== address) return choice;
    const profile = this.people.get(address);
    if (!profile?.name) return choice;
    return { address, name: profile.wallet_name ? profile.name + ' – ' + profile.wallet_name : profile.name, source: 'network' };
  }

  avatar(address: string, label?: string, file?: string | null): NonNullable<Row['avatar']> {
    const system = official[address];
    if (system) return { name: system, kind: 'room' };
    const person = this.people.get(address);
    // Saved contacts can include the wallet suffix in their label.
    const name = person?.name || label?.split(/ [–·] /)[0] || address;
    // An Orien account wears its look from the Rays shop; a contact's own label wears none.
    return { name, file: file || person?.picture, load: this.picture, ...(person?.name ? { id: person.id ?? undefined } : { look: null }) };
  }

  identify(entry: Row): Row {
    const account = validator(entry, this.owner);
    if (account) {
      // Contacts and payment profiles identify the operator. Only the
      // validator directory can supply the identity for staking activity.
      const page = this.validators.get(account);
      if (!page?.name) return { ...entry, name: undefined, avatar: undefined };
      return { ...entry, name: page.name, avatar: { name: page.name, file: page.picture, load: this.picture, look: null } };
    }
    if (isTrade(entry)) return { ...entry, name: undefined, avatar: undefined };
    const address = entry.counterparty;
    if (!address) return entry;
    const system = official[address];
    if (system) return { ...entry, name: system, avatar: this.avatar(address) };
    const person = this.people.get(address);
    const name = entry.name || (person?.wallet_name ? person.name + ' – ' + person.wallet_name : person?.name);
    if (!name && !person?.picture) return entry;
    return { ...entry, name, avatar: this.avatar(address, name) };
  }
}

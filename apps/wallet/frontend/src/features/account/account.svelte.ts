import type { CommunityClient, Viewer } from '../../services/community.ts';
import { remember } from '../looks/known.svelte.ts';

export type Identity = Pick<Viewer, 'id' | 'name' | 'picture'> & { src?: string };

// Each page mounts its own banner. Keep one decoded photo for the unlocked workspace.
export class Account {
  you = $state.raw<Identity | null>();
  leaving = $state(false);
  loading = false;
  private client: CommunityClient;
  private revision = 0;

  constructor(client: CommunityClient) {
    this.client = client;
  }

  async refresh() {
    if (this.leaving) return;
    this.loading = true;
    const request = ++this.revision;
    try {
      const { you } = await this.client.request(null, { kind: 'board' });
      if (request !== this.revision) return;
      if (!you) { this.you = null; return; }
      remember(you);

      const { id, name, picture } = you;
      const previous = this.you?.id === id ? this.you : undefined;
      if (!picture) { this.you = { id, name }; return; }
      if (previous?.picture === picture) {
        if (previous.name !== name) this.you = { ...previous, name };
        return;
      }

      // Never show another account's photo, or clear a good one during a replacement.
      if (this.you && !previous) this.you = undefined;
      try {
        const src = await this.client.picture(picture);
        if (request !== this.revision) return;
        const image = new Image();
        image.src = src;
        await image.decode();
        if (request === this.revision) this.you = { id, name, picture, src };
      } catch {
        if (request === this.revision) this.you = { ...previous, id, name };
      }
    } catch { /* Keep the last known viewer during an outage. */ }
    finally { if (request === this.revision) this.loading = false; }
  }

  async signOut() {
    ++this.revision;
    this.loading = false;
    this.leaving = true;
    try {
      await this.client.request(null, { kind: 'sign_out' });
      this.you = null;
    } finally { this.leaving = false; }
  }
}

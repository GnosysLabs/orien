// Uploads belong to the app, not to the OrienTube page: leaving the page, or a
// hot reload of it, must not stop one. Quitting the app still does.
import { uploadVideo, type Ticket } from './upload.ts';

export class Upload {
  progress = $state(0);
  /** Why it stopped short. Empty while it runs and once it's all sent. */
  error = $state('');
  done = $state(false);
  readonly id: string;
  running: Promise<void> | undefined;
  #file: File | undefined;
  #title: string;
  #ticket: Ticket;
  #stop: AbortController | undefined;

  constructor(file: File, title: string, ticket: Ticket) {
    this.id = ticket.id;
    this.#file = file;
    this.#title = title;
    this.#ticket = ticket;
  }

  /** Sends the whole video, also after an attempt that failed. */
  send() {
    if (this.running || !this.#file) return;
    const stop = this.#stop = new AbortController();
    this.error = '';
    this.progress = 0;
    this.running = uploadVideo(this.#file, this.#title, this.#ticket, stop.signal, n => this.progress = n)
      .then(() => { this.done = true; this.#file = undefined; })
      .catch(e => { this.error = stop.signal.aborted ? 'Upload stopped.' : e instanceof Error ? e.message : String(e); })
      .finally(() => { this.running = undefined; });
  }

  stop() { this.#stop?.abort(); }
}

let list = $state.raw<Upload[]>([]);

export const uploads = {
  of: (id: string) => list.find(u => u.id === id),
  /** Whether one is being sent now. The app must not restart for an update meanwhile. */
  busy: () => list.some(u => u.running),
  start(file: File, title: string, ticket: Ticket) {
    const upload = new Upload(file, title, ticket);
    list = [...list, upload];
    upload.send();
    return upload;
  },
  drop(id: string) {
    this.of(id)?.stop();
    list = list.filter(u => u.id !== id);
  },
};

// Vite waits for this before it reloads the whole Live window.
if (import.meta.hot) import.meta.hot.on('vite:beforeFullReload', () => Promise.all(list.map(u => u.running)));

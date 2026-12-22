import { refusal } from './refusals.ts';

// The Portal is the wallet's own pages in a browser. In the app, Rust asks Orien Network for them;
// here the page asks for itself, on the same address (orien.network), with the site's own sign-in.
// The cookie is HttpOnly, so nothing in the page can read it. Errors are the same short codes.

type Body = Record<string, unknown> | null;
export type Ask = { method?: 'GET' | 'POST' | 'PUT' | 'DELETE'; body?: Body; bytes?: Blob;
  /** A change: when no clear answer comes back, whether it happened isn't known. */
  write?: boolean };
type Sent = { status: number; text: string };

// Amounts of ORN can be larger than a JavaScript number holds, so they stay text (`exact_units` in Rust).
const units = /"(price|amount|orn|mine|left_orn|got|min_orn|min_share)"(\s*:\s*)(\d+)(?=\s*[,}\]])/g;
export const parse = (text: string) => JSON.parse(text.replace(units, '"$1"$2"$3"'));

async function send(path: string, { method = 'GET', body, bytes }: Ask): Promise<Sent> {
  const stop = new AbortController();
  // A picture on a slow line needs longer than a question does.
  const timer = setTimeout(() => stop.abort(), bytes ? 120_000 : 25_000);
  try {
    const response = await fetch(path, {
      method, credentials: 'same-origin', redirect: 'error', signal: stop.signal,
      headers: body ? { 'Content-Type': 'application/json' } : {},
      body: bytes ?? (body ? JSON.stringify(body) : undefined),
    });
    return { status: response.status, text: await response.text() };
  } finally { clearTimeout(timer); }
}

function said(text: string): string {
  try { const { error } = JSON.parse(text); return typeof error === 'string' ? error : ''; }
  catch { return ''; }
}

export async function ask(path: string, options: Ask = {}): Promise<any> {
  const unknown = options.write ? 'unconfirmed' : 'unavailable';
  let answer: Sent;
  try { answer = await send('/api/market/' + path, options); }
  catch { throw unknown; }
  if (answer.status < 200 || answer.status > 299) throw refusal(answer.status, said(answer.text), unknown);
  try { return parse(answer.text); }
  catch { throw unknown; }
}
export const get = (path: string) => ask(path);
export const post = (path: string, body: Body = {}) => ask(path, { method: 'POST', body, write: true });
export const put = (path: string, body: Body) => ask(path, { method: 'PUT', body, write: true });
export const remove = (path: string) => ask(path, { method: 'DELETE', write: true });

/** A battle's refusal keeps Orien Network's own words, which the adventure shows. */
export async function battle(path: string, body?: Body) {
  const unknown = body ? 'unconfirmed' : 'unavailable';
  let answer: Sent;
  try { answer = await send('/api/market/' + path, body ? { method: 'POST', body } : {}); }
  catch { throw unknown; }
  if (answer.status >= 400 && answer.status < 500 && ![401, 404, 429].includes(answer.status)) {
    const reason = said(answer.text).trim();
    throw reason && reason.length <= 300 ? reason : 'refused';
  }
  if (answer.status < 200 || answer.status > 299) throw refusal(answer.status, said(answer.text), unknown);
  try { return parse(answer.text); }
  catch { throw unknown; }
}

/** OrienTube, nesting, houses and the Arena: the app's `market_call`, which passes on what was said. */
export async function direct(method: 'GET' | 'POST', path: string, body?: unknown): Promise<any> {
  let answer: Sent;
  try { answer = await send('/api/market' + path, { method, body: body as Body }); }
  catch { throw 'Orien Network couldn\'t do that just now. Try again in a moment.'; }
  if (answer.status === 401) throw 'sign in required';
  if (answer.status < 200 || answer.status > 299) throw said(answer.text) || 'Market returned HTTP ' + answer.status;
  try { return JSON.parse(answer.text); }
  catch { throw 'unavailable'; }
}

export async function explorer(path: string) {
  let answer: Sent;
  try { answer = await send('/api/explorer/' + path, {}); }
  catch { throw 'unavailable'; }
  if (answer.status === 404) throw 'not-found';
  if (answer.status !== 200) throw 'unavailable';
  try { return JSON.parse(answer.text); }
  catch { throw 'unavailable'; }
}

// Another tab may have signed in as someone else since this page was drawn: a change is only made for
// the account on screen. Reads that repeat every few seconds take an answer up to five minutes old.
let known: { id: number; at: number } | undefined;
export const forget = () => { known = undefined; };
export const remember = (id: number | null) => { known = id ? { id, at: Date.now() } : undefined; };
export async function same(viewer: number | null, recent = false) {
  if (!viewer) throw 'signed-out';
  if (recent && known?.id === viewer && Date.now() - known.at < 300_000) return;
  forget();
  if ((await get('me')).account?.id !== viewer) throw 'account-changed';
  remember(viewer);
}

export const query = (values: Record<string, string | number | boolean | undefined>) =>
  Object.entries(values).filter(([, value]) => value !== undefined)
    .map(([key, value]) => key + '=' + encodeURIComponent(value!)).join('&');

/** A picture as the pages hand it over (a data URL), as the file to send. */
export function picture(data: string, kinds = ['jpeg', 'png', 'gif', 'webp']): Blob {
  const match = /^data:image\/(\w+);base64,/.exec(data);
  if (!match || !kinds.includes(match[1]!)) throw 'invalid';
  let raw: string;
  try { raw = atob(data.slice(match[0].length)); } catch { throw 'invalid'; }
  if (!raw || raw.length > 8 << 20) throw 'invalid';
  return new Blob([Uint8Array.from(raw, c => c.charCodeAt(0))], { type: 'image/' + match[1] });
}

/** Where a picture is: Orien Network's own by its name, or a GIF from KLIPY. */
export async function pictureUrl(name: string) {
  if (klipy(name)) return name;
  if (!/^[A-Za-z0-9_-][A-Za-z0-9._-]{0,99}$/.test(name)) throw 'invalid';
  return '/api/market/images/' + name;
}
export const klipy = (url: unknown): url is string =>
  typeof url === 'string' && url.length <= 500 && /^https:\/\/static\d*\.klipy\.com\//.test(url);

/** Opens a website in a new tab. */
export function open(url: string) {
  let target: URL;
  try { target = new URL(url); } catch { throw 'invalid'; }
  if (!/^https?:$/.test(target.protocol) || target.username || target.password || /[\s\p{Cc}]/u.test(url)) throw 'invalid';
  window.open(target.href, '_blank', 'noopener,noreferrer');
  return null;
}

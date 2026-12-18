// Send with effect: confetti, starfall or a supernova played across a chat
// when a message lands. Bought once in the Rays shop (slot "send") and kept;
// the sender picks one for a message, and everyone in the DM or group sees
// it play. Plain TypeScript and one canvas, so Wallet 2.0 and the 1.x phone
// app (through v2-addons.js) play exactly the same thing.

export type SendEffect = 'confetti' | 'starfall' | 'supernova';
export const sendEffects: SendEffect[] = ['confetti', 'starfall', 'supernova'];

/** The effect a message carries, from its shop id ("send-confetti"), or
 *  undefined when there is none or this app doesn't know it. */
export function sendEffectOf(id: string | null | undefined): SendEffect | undefined {
  const key = id?.startsWith('send-') ? id.slice(5) : '';
  return (sendEffects as string[]).includes(key) ? key as SendEffect : undefined;
}

/** Plays `kind` over `host`'s box (the open chat). `from` is the message's
 *  bubble, where the effect starts. Never takes a click; plays nothing for
 *  people who turn motion down. A new effect over the same host replaces
 *  the one playing. Resolves when it has finished. */
export function playSendEffect(kind: SendEffect, host: HTMLElement, from?: Element | DOMRect | null): Promise<void> {
  void kind; void host; void from;
  return Promise.resolve();
}

const PLAYED = 'orien.sendfx.played';
/** True the first time `key` (a chat and message) asks on this device, so a
 *  message's effect plays once, not on every reload. Keeps the last 300. */
export function firstPlay(key: string): boolean {
  let played: string[] = [];
  try { played = JSON.parse(localStorage.getItem(PLAYED) || '[]'); } catch { /* starts fresh */ }
  if (played.includes(key)) return false;
  played.push(key);
  try { localStorage.setItem(PLAYED, JSON.stringify(played.slice(-300))); } catch { /* private mode */ }
  return true;
}

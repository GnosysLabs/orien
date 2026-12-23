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

// Orien's own colours, the ones the shop's looks are made of.
const PALETTE = ['#ffbd50', '#ff6f91', '#c6fa61', '#44e0d8', '#7cc7ff', '#a3adff', '#d9a1ff', '#ffd166', '#69efab', '#ff8170'];
const TAU = Math.PI * 2;
const rnd = (a: number, b: number) => a + Math.random() * (b - a);
const pick = <T>(list: T[]) => list[Math.floor(Math.random() * list.length)]!;
const ease = (t: number) => 1 - (1 - t) ** 3;
const clamp = (x: number, a = 0, b = 1) => Math.min(b, Math.max(a, x));

// A soft round glow drawn once per colour and stamped wherever light is:
// far cheaper than a fresh gradient for every spark on every frame.
const glows = new Map<string, HTMLCanvasElement>();
function glow(color: string) {
  let sprite = glows.get(color);
  if (sprite) return sprite;
  sprite = document.createElement('canvas');
  sprite.width = sprite.height = 64;
  const g = sprite.getContext('2d')!;
  const fill = g.createRadialGradient(32, 32, 0, 32, 32, 32);
  fill.addColorStop(0, '#fff');
  fill.addColorStop(.18, color);
  fill.addColorStop(.5, color + '55');
  fill.addColorStop(1, color + '00');
  g.fillStyle = fill;
  g.fillRect(0, 0, 64, 64);
  glows.set(color, sprite);
  return sprite;
}
function stamp(g: CanvasRenderingContext2D, color: string, x: number, y: number, r: number, alpha: number) {
  if (alpha <= 0 || r <= 0) return;
  g.globalAlpha = Math.min(1, alpha);
  g.drawImage(glow(color), x - r, y - r, r * 2, r * 2);
}

/** Where it plays: the canvas, its size, where it starts, and how big the
 *  message it starts from is (0 when it starts from the chat as a whole). */
type Stage = { g: CanvasRenderingContext2D; w: number; h: number; x: number; y: number; bw: number; bh: number };
/** One effect: given the stage and its own clock (seconds since it began,
 *  seconds since the last frame), draws a frame and says whether it has more. */
type Scene = (stage: Stage) => (t: number, dt: number) => boolean;

// Confetti: two cannons from the bottom corners and a pop from the message
// itself, tumbling paper and curling streamers that flutter down.
const confetti: Scene = ({ g, w, h, x, y }) => {
  type Bit = { x: number; y: number; vx: number; vy: number; spin: number; turn: number; flip: number; flipRate: number;
    sway: number; color: string; w: number; h: number; shape: 0 | 1 | 2; delay: number };
  const bits: Bit[] = [];
  const scale = clamp(Math.sqrt(w * h) / 520, .6, 1.5);
  const fire = (ox: number, oy: number, angle: number, spread: number, speed: number, n: number, delay: number) => {
    for (let i = 0; i < n; i++) {
      const a = angle + rnd(-spread, spread), s = speed * rnd(.55, 1.1);
      bits.push({ x: ox, y: oy, vx: Math.cos(a) * s, vy: Math.sin(a) * s, spin: rnd(0, TAU), turn: rnd(-9, 9),
        flip: rnd(0, TAU), flipRate: rnd(5, 13), sway: rnd(0, TAU), color: pick(PALETTE),
        w: rnd(6, 11) * scale, h: rnd(3.5, 6) * scale, shape: Math.random() < .14 ? 1 : Math.random() < .12 ? 2 : 0, delay: delay + rnd(0, .12) });
    }
  };
  const reach = Math.sqrt(h) * 62 * scale;
  fire(-6, h + 6, -Math.PI / 2 + .62, .32, reach, Math.round(70 * scale), 0);
  fire(w + 6, h + 6, -Math.PI / 2 - .62, .32, reach, Math.round(70 * scale), .06);
  fire(x, y, -Math.PI / 2, 1.25, reach * .55, Math.round(46 * scale), .02);
  const gravity = 980 * clamp(h / 700, .7, 1.3);
  return (t, dt) => {
    g.clearRect(0, 0, w, h);
    let alive = false;
    const fade = clamp((3.6 - t) / .7);
    for (const b of bits) {
      if (t < b.delay) { alive = true; continue; }
      // Paper: air stops it fast, then it falls slowly and sways.
      const drag = Math.exp(-dt * (b.vy > 0 ? 3.2 : 1.35));
      b.vx *= drag; b.vy = b.vy * drag + gravity * dt;
      b.sway += dt * 3.2;
      b.x += (b.vx + Math.sin(b.sway) * 38 * scale) * dt; b.y += b.vy * dt;
      b.spin += b.turn * dt; b.flip += b.flipRate * dt;
      if (b.y > h + 30) continue;
      alive = true;
      g.save();
      g.globalAlpha = fade;
      g.translate(b.x, b.y);
      g.rotate(b.spin);
      g.fillStyle = b.color;
      const face = Math.cos(b.flip);
      if (b.shape === 1) {
        // A dot, catching the light as it turns.
        g.scale(1, Math.max(.25, Math.abs(face)));
        g.beginPath(); g.arc(0, 0, b.h * .75, 0, TAU); g.fill();
      } else if (b.shape === 2) {
        // A streamer, curling as it falls.
        g.strokeStyle = b.color; g.lineWidth = 2.2 * scale; g.lineCap = 'round';
        g.beginPath(); g.moveTo(-b.w * 1.4, 0);
        g.bezierCurveTo(-b.w * .5, -b.w * face, b.w * .5, b.w * face, b.w * 1.4, 0);
        g.stroke();
      } else {
        g.scale(1, face);
        g.fillRect(-b.w / 2, -b.h / 2, b.w, b.h);
        // The back of the paper is a shade darker.
        if (face < 0) { g.fillStyle = '#0003'; g.fillRect(-b.w / 2, -b.h / 2, b.w, b.h); }
      }
      g.restore();
    }
    return alive && t < 3.6;
  };
};

// Starfall: the chat dims to a night sky, stars come out, and shooting stars
// streak across it, one passing right by the message, shedding glitter.
const starfall: Scene = ({ g, w, h, x, y }) => {
  const scale = clamp(Math.sqrt(w * h) / 520, .6, 1.5);
  const stars = Array.from({ length: Math.round(70 * scale) }, () => ({
    x: rnd(0, w), y: rnd(0, h), r: rnd(.6, 1.8) * scale, phase: rnd(0, TAU), rate: rnd(3, 7), born: rnd(0, .8), color: pick(['#ffffff', '#fff3c4', '#cfe0ff', '#e8d6ff']),
  }));
  type Meteor = { x: number; y: number; vx: number; vy: number; len: number; color: string; at: number; size: number };
  const meteors: Meteor[] = [];
  const diagonal = Math.hypot(w, h);
  const launch = (at: number, sx: number, sy: number, angle: number, size: number) => {
    const speed = rnd(.9, 1.25) * Math.max(700, diagonal * 1.25);
    meteors.push({ x: sx, y: sy, vx: Math.cos(angle) * speed, vy: Math.sin(angle) * speed, len: rnd(.14, .24) * diagonal * size,
      color: pick(['#fff3c4', '#bff3ff', '#d9a1ff', '#ffd166', '#a3adff']), at, size });
  };
  // Falling down and to the left, from past the top and right edges.
  const count = Math.round(11 * scale);
  for (let i = 0; i < count; i++) {
    const angle = Math.PI * rnd(.68, .78), along = rnd(0, w + h);
    const [sx, sy] = along < w ? [along + h * .3, -20] : [w + 20, (along - w) * .7];
    launch(rnd(.15, 2.1), sx, sy, angle, rnd(.6, 1));
  }
  // The big one, aimed just past the message.
  const hero = Math.PI * .72;
  const back = Math.max(w, h) * 1.2;
  launch(.35, x - Math.cos(hero) * back, y - 18 - Math.sin(hero) * back, hero, 1.5);
  type Spark = { x: number; y: number; vx: number; vy: number; life: number; age: number; color: string; r: number };
  const sparks: Spark[] = [];
  return (t, dt) => {
    g.clearRect(0, 0, w, h);
    const night = clamp(t / .5) * clamp((3.8 - t) / .8);
    // The night: deep blue from the top, never black, so the chat still shows through.
    g.globalCompositeOperation = 'source-over';
    g.globalAlpha = night;
    const sky = g.createLinearGradient(0, 0, 0, h);
    sky.addColorStop(0, '#0b1030b0'); sky.addColorStop(.6, '#0b103060'); sky.addColorStop(1, '#0b103020');
    g.fillStyle = sky; g.fillRect(0, 0, w, h);
    g.globalCompositeOperation = 'lighter';
    for (const s of stars) {
      const on = clamp((t - s.born) / .5) * night;
      const twinkle = .45 + .55 * Math.sin(s.phase + t * s.rate) ** 2;
      stamp(g, s.color, s.x, s.y, s.r * 4.5, on * twinkle);
    }
    let flying = false;
    for (const m of meteors) {
      const age = t - m.at;
      if (age < 0) { flying = true; continue; }
      m.x += m.vx * dt; m.y += m.vy * dt;
      const speed = Math.hypot(m.vx, m.vy), ux = m.vx / speed, uy = m.vy / speed;
      if (m.x + ux * -m.len > w + 40 || m.x < -m.len - 40 || m.y - uy * m.len > h + 40) continue;
      flying = true;
      // A tapering tail: brightest and widest at the head.
      const tx = m.x - ux * m.len, ty = m.y - uy * m.len;
      const tail = g.createLinearGradient(m.x, m.y, tx, ty);
      tail.addColorStop(0, '#ffffffee'); tail.addColorStop(.12, m.color + 'cc'); tail.addColorStop(1, m.color + '00');
      g.globalAlpha = 1;
      g.fillStyle = tail;
      const wide = 2.6 * m.size * scale;
      g.beginPath();
      g.moveTo(m.x - uy * wide, m.y + ux * wide);
      g.lineTo(tx, ty);
      g.lineTo(m.x + uy * wide, m.y - ux * wide);
      g.arc(m.x, m.y, wide, Math.atan2(-ux, uy), Math.atan2(ux, -uy));
      g.fill();
      stamp(g, m.color, m.x, m.y, 16 * m.size * scale, .95);
      stamp(g, '#ffffff', m.x, m.y, 6 * m.size * scale, 1);
      // Glitter shed along the way, drifting down.
      for (let n = Math.random() < m.size * .9 ? 2 : 1; n > 0; n--) {
        sparks.push({ x: m.x - ux * rnd(0, m.len * .4), y: m.y - uy * rnd(0, m.len * .4), vx: rnd(-30, 30), vy: rnd(10, 60),
          life: rnd(.5, 1.3), age: 0, color: pick(['#ffffff', m.color, '#ffd166']), r: rnd(1.5, 3.2) * scale });
      }
    }
    for (let i = sparks.length - 1; i >= 0; i--) {
      const s = sparks[i]!;
      s.age += dt;
      if (s.age > s.life) { sparks.splice(i, 1); continue; }
      s.x += s.vx * dt; s.y += s.vy * dt; s.vy += 40 * dt;
      const k = 1 - s.age / s.life;
      stamp(g, s.color, s.x, s.y, s.r * 2.6 * (.6 + .4 * Math.sin(s.age * 30) ** 2), k * night);
    }
    g.globalCompositeOperation = 'source-over';
    return t < 3.8 && (flying || sparks.length > 0 || night > 0);
  };
};

// Supernova: light falls in behind the message, holds for a heartbeat, then
// bursts from behind it in a white flash, a cloud of colour and sparks flung
// across the chat. The message stays in front the whole time, lit from
// behind like an eclipse (see BEHIND). The light spreads softly: no hard ring.
const supernova: Scene = ({ g, w, h, x, y, bw, bh }) => {
  const scale = clamp(Math.sqrt(w * h) / 520, .6, 1.5);
  // The core glows out past the message's edges, so it shows around it.
  const core = Math.max(bw, bh) / 2;
  const far = Math.hypot(Math.max(x, w - x), Math.max(y, h - y));
  const BANG = .55;
  // Drawn in, before the burst.
  const inward = Array.from({ length: Math.round(60 * scale) }, () => {
    const a = rnd(0, TAU), d = rnd(.35, .75) * far;
    return { a, d, at: rnd(0, BANG - .18), color: pick(['#bff3ff', '#a3adff', '#d9a1ff', '#ffffff']) };
  });
  type Shard = { x: number; y: number; vx: number; vy: number; life: number; hue: number; r: number };
  const shards: Shard[] = [];
  const burst = () => {
    for (let i = 0; i < Math.round(240 * scale); i++) {
      const a = rnd(0, TAU), s = rnd(.25, 1) ** .7 * far * 1.9;
      shards.push({ x, y, vx: Math.cos(a) * s, vy: Math.sin(a) * s, life: rnd(1.1, 2.2), hue: rnd(0, 1), r: rnd(1.4, 3.4) * scale });
    }
  };
  // Gas thrown off: a few huge soft clouds in two colours.
  const clouds = Array.from({ length: 7 }, (_, i) => ({
    a: rnd(0, TAU), d: rnd(.05, .3) * far, r: rnd(.35, .6) * far, color: i % 2 ? '#ff6fb5' : i % 3 ? '#44e0d8' : '#a36bff',
  }));
  const rays = Array.from({ length: 8 }, (_, i) => ({ a: i / 8 * TAU + rnd(-.2, .2), len: rnd(.5, 1) * far, wide: rnd(.012, .03) }));
  let blown = false;
  // White, then gold, magenta and blue as each spark cools.
  const cool = (k: number) => k < .15 ? '#ffffff' : k < .4 ? '#ffd166' : k < .65 ? '#ff6fb5' : k < .85 ? '#a3adff' : '#7cc7ff';
  return (t, dt) => {
    g.clearRect(0, 0, w, h);
    g.globalCompositeOperation = 'lighter';
    if (t < BANG) {
      // Light falls in and the core swells.
      for (const p of inward) {
        const k = clamp((t - p.at) / (BANG - p.at));
        if (t < p.at) continue;
        const d = p.d * (1 - ease(k));
        stamp(g, p.color, x + Math.cos(p.a + k * .9) * d, y + Math.sin(p.a + k * .9) * d, 5 * scale, k * .9);
      }
      const swell = ease(t / BANG);
      stamp(g, '#a3adff', x, y, core * 1.5 * swell + (20 + 50 * swell) * scale, .5 + .5 * swell);
      stamp(g, '#ffffff', x, y, core * 1.15 * swell + (6 + 18 * swell + Math.sin(t * 40) * 2) * scale, 1);
    } else {
      if (!blown) { blown = true; burst(); }
      const after = t - BANG;
      // The flash, filling the chat and gone in half a second.
      const flash = clamp(1 - after / .5) ** 2;
      if (flash > 0) {
        g.globalAlpha = flash * .85;
        const fill = g.createRadialGradient(x, y, 0, x, y, far * (.4 + after * 2.4));
        fill.addColorStop(0, '#ffffff'); fill.addColorStop(.35, '#fff3c4aa'); fill.addColorStop(1, '#fff3c400');
        g.fillStyle = fill; g.fillRect(0, 0, w, h);
      }
      // The cloud, spreading out and fading slowly.
      const spread = ease(clamp(after / 1.8));
      const haze = clamp(after / .25) * clamp((2.5 - after) / 1.2);
      for (const c of clouds) {
        const d = c.d * (1 + spread * 2.2);
        stamp(g, c.color, x + Math.cos(c.a) * d, y + Math.sin(c.a) * d, c.r * (.6 + spread * .9), haze * .22);
      }
      // Light spikes from the heart, turning slowly.
      const spike = clamp(1 - after / .9);
      if (spike > 0) {
        g.globalAlpha = spike * .55;
        g.fillStyle = '#fffbe8';
        for (const r of rays) {
          const a = r.a + after * .25, len = r.len * (.4 + ease(clamp(after / .4)) * .8);
          g.beginPath();
          g.moveTo(x + Math.cos(a + r.wide * 8) * 6, y + Math.sin(a + r.wide * 8) * 6);
          g.lineTo(x + Math.cos(a) * len, y + Math.sin(a) * len);
          g.lineTo(x + Math.cos(a - r.wide * 8) * 6, y + Math.sin(a - r.wide * 8) * 6);
          g.fill();
        }
      }
      // Sparks, slowing as they fly and cooling in colour.
      for (const s of shards) {
        const k = after / s.life;
        if (k >= 1) continue;
        const drag = Math.exp(-dt * 2.1);
        s.vx *= drag; s.vy = s.vy * drag + 30 * dt;
        const px = s.x, py = s.y;
        s.x += s.vx * dt; s.y += s.vy * dt;
        const color = cool(clamp(k + s.hue * .25));
        const fade = (1 - k) ** 1.3;
        g.globalAlpha = fade * .8;
        g.strokeStyle = color; g.lineWidth = s.r * .9; g.lineCap = 'round';
        g.beginPath(); g.moveTo(px - (s.x - px) * 2, py - (s.y - py) * 2); g.lineTo(s.x, s.y); g.stroke();
        stamp(g, color, s.x, s.y, s.r * 3, fade);
      }
      // What is left: a small star, fading.
      const remnant = clamp(1 - after / 2.2);
      stamp(g, '#bff3ff', x, y, (core * 1.4 + 26 * scale) * (1 + .15 * Math.sin(after * 9)), remnant * .7);
      stamp(g, '#ffffff', x, y, core * 1.1 + 9 * scale, remnant);
    }
    g.globalCompositeOperation = 'source-over';
    g.globalAlpha = 1;
    return t < BANG + 2.4;
  };
};

const scenes: Record<SendEffect, Scene> = { confetti, starfall, supernova };
/** Effects drawn behind the message they start from: its bubble is cut out
 *  of every frame, wherever it has moved to, so it stays in front. */
const BEHIND: SendEffect[] = ['supernova'];

/** Clears the shape of `bubble` (its box and rounded corners) out of the frame. */
function cutOut(g: CanvasRenderingContext2D, bubble: Element, box: DOMRect) {
  const at = bubble.getBoundingClientRect();
  if (!at.width || !at.height) return;
  const style = getComputedStyle(bubble);
  const radius = [style.borderTopLeftRadius, style.borderTopRightRadius, style.borderBottomRightRadius, style.borderBottomLeftRadius]
    .map(r => Math.min(parseFloat(r) || 0, at.width / 2, at.height / 2));
  g.save();
  g.globalCompositeOperation = 'destination-out';
  g.globalAlpha = 1;
  g.beginPath();
  if (g.roundRect) g.roundRect(at.left - box.left, at.top - box.top, at.width, at.height, radius);
  else g.rect(at.left - box.left, at.top - box.top, at.width, at.height);
  g.fill();
  g.restore();
}
const playing = new WeakMap<HTMLElement, () => void>();

/** Plays `kind` over `host`'s box (the open chat). `from` is the message's
 *  bubble, where the effect starts. Never takes a click; plays nothing for
 *  people who turn motion down. A new effect over the same host replaces
 *  the one playing. Resolves when it has finished. */
export function playSendEffect(kind: SendEffect, host: HTMLElement, from?: Element | DOMRect | null): Promise<void> {
  const scene = scenes[kind];
  if (!scene || typeof document === 'undefined' || document.hidden) return Promise.resolve();
  if (globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return Promise.resolve();
  const box = host.getBoundingClientRect();
  if (box.width < 8 || box.height < 8) return Promise.resolve();
  playing.get(host)?.();
  // Its own layer over the chat, on the page itself so nothing in the chat
  // clips it. Under the shop's pop-over (z-index 10000) and the app's dialogs.
  const canvas = document.createElement('canvas');
  canvas.setAttribute('aria-hidden', 'true');
  canvas.className = 'send-effect';
  const ratio = Math.min(2, globalThis.devicePixelRatio || 1);
  canvas.width = Math.round(box.width * ratio);
  canvas.height = Math.round(box.height * ratio);
  Object.assign(canvas.style, {
    position: 'fixed', left: box.left + 'px', top: box.top + 'px', width: box.width + 'px', height: box.height + 'px',
    pointerEvents: 'none', zIndex: '9000', borderRadius: getComputedStyle(host).borderRadius,
  });
  const g = canvas.getContext('2d');
  if (!g) return Promise.resolve();
  g.scale(ratio, ratio);
  // Where it starts: the middle of the message, kept inside the chat.
  const at = from instanceof Element ? from.getBoundingClientRect() : from;
  const x = at && at.width ? clamp(at.left + at.width / 2 - box.left, 24, box.width - 24) : box.width / 2;
  const y = at && at.height ? clamp(at.top + at.height / 2 - box.top, 24, box.height - 24) : box.height * .72;
  const behind = BEHIND.includes(kind) && from instanceof Element ? from : null;
  const frame = scene({ g, w: box.width, h: box.height, x, y, bw: behind ? at!.width : 0, bh: behind ? at!.height : 0 });
  document.body.appendChild(canvas);
  return new Promise(done => {
    let start = 0, last = 0, request = 0;
    const stop = () => {
      cancelAnimationFrame(request);
      document.removeEventListener('visibilitychange', stop);
      canvas.remove();
      if (playing.get(host) === stop) playing.delete(host);
      done();
    };
    playing.set(host, stop);
    // Put away mid-play: it ends there, so none of it shows on the way back.
    document.addEventListener('visibilitychange', stop);
    const tick = (now: number) => {
      if (!start) start = last = now;
      // A long gap (the window was hidden) doesn't throw everything off screen at once.
      const dt = Math.min(.05, (now - last) / 1000);
      last = now;
      if (!canvas.isConnected || !frame((now - start) / 1000, dt)) return stop();
      if (behind?.isConnected) cutOut(g, behind, box);
      request = requestAnimationFrame(tick);
    };
    request = requestAnimationFrame(tick);
  });
}

/** Reads of an open chat come every few seconds. Longer than this between
 *  two (ms) and nobody was watching: the app was asleep or had no network. */
const WATCHED = 30_000;
/** Which messages arrived while someone was looking at the chat. Effects play
 *  only for those: not for what was there when the chat opened, and not for
 *  what came in while the app was away, asleep or offline. It goes by when
 *  each read of the chat was asked for, never by a message's own time, so a
 *  clock that's off changes nothing. */
export class SendWatch {
  private scope?: string;
  private newest = 0;
  private read = 0;
  private since = 0;
  /** The chat went out of sight, came back, or changed. The next read asked
   *  for from now on only says what's there already. */
  moved(now = Date.now()) {
    this.scope = undefined;
    this.since = now;
  }
  /** A read of chat `scope` asked for at `asked` worked, and its newest
   *  message is `newest`. Answers the id that messages arriving in front of
   *  you come after, or undefined when none did. */
  saw(scope: string, newest: number, asked: number, now = Date.now()): number | undefined {
    // Asked for before the chat came into sight: it can't say what's there now.
    if (asked < this.since) return;
    const watched = scope === this.scope && now - this.read <= WATCHED;
    const before = scope === this.scope ? this.newest : 0;
    this.scope = scope;
    this.read = asked;
    this.newest = Math.max(before, newest);
    return watched && newest > before ? before : undefined;
  }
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

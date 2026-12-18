// The prismatic burst a super reaction plays where it lands: glowing
// sparks, eight-point stars and six short beams of light spilling from the
// reaction, on one shared canvas over the whole window. Plain TypeScript, so
// Wallet 2.0 and the 1.x phone app (through v2-addons.js) draw the same one.
//
// Several bursts at once share the canvas and its one animation loop, which
// stops (and the canvas leaves the page) as soon as the last spark fades.
// With reduced motion asked for, the reaction only glows.

const HUES = [330, 228, 268, 160, 42, 195, 300];
/** Sparks drawn at most at once, however many bursts overlap. */
const MOST = 700;
/** Hue steps the spark pictures are drawn in. */
const STEPS = 24;

type Kind = 'dot' | 'star' | 'beam';
type Spark = {
  kind: Kind; x: number; y: number; vx: number; vy: number; fall: number; drag: number;
  age: number; life: number; size: number; hue: number; shift: number; turn: number; spin: number;
  twinkle: number; width: number;
};

let canvas: HTMLCanvasElement | undefined;
let pen: CanvasRenderingContext2D | null = null;
let sparks: Spark[] = [];
let frame = 0;
let last = 0;
let ratio = 1;
// Pictures of one spark per hue step, drawn once per run of bursts. WebKit
// may drop offscreen canvases while a window is hidden, so they are thrown
// away whenever the loop stops and drawn again for the next burst.
let dots: HTMLCanvasElement[] = [];
let stars: HTMLCanvasElement[] = [];

const random = (from: number, to: number) => from + Math.random() * (to - from);
const any = <T>(list: T[]) => list[(Math.random() * list.length) | 0]!;
const calm = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
const step = (hue: number) => ((Math.round((((hue % 360) + 360) % 360) / (360 / STEPS)) % STEPS) + STEPS) % STEPS;

function picture(size: number, draw: (pen: CanvasRenderingContext2D, middle: number) => void) {
  const art = document.createElement('canvas');
  art.width = art.height = size;
  const brush = art.getContext('2d');
  if (brush) draw(brush, size / 2);
  return art;
}

function starPath(brush: CanvasRenderingContext2D, middle: number, radius: number) {
  brush.beginPath();
  for (let i = 0; i < 8; i++) {
    const angle = (i * Math.PI) / 4;
    const reach = i % 2 ? radius * 0.28 : radius;
    brush.lineTo(middle + Math.cos(angle) * reach, middle + Math.sin(angle) * reach);
  }
  brush.closePath();
}

function drawPictures() {
  dots = [];
  stars = [];
  for (let i = 0; i < STEPS; i++) {
    const hue = (i * 360) / STEPS;
    dots.push(picture(48, (brush, middle) => {
      const glow = brush.createRadialGradient(middle, middle, 0, middle, middle, middle);
      glow.addColorStop(0, '#fff');
      glow.addColorStop(0.25, `hsl(${hue},95%,74%)`);
      glow.addColorStop(1, `hsla(${hue},95%,70%,0)`);
      brush.fillStyle = glow;
      brush.fillRect(0, 0, middle * 2, middle * 2);
    }));
    stars.push(picture(48, (brush, middle) => {
      brush.fillStyle = `hsl(${hue},95%,76%)`;
      starPath(brush, middle, middle);
      brush.fill();
      brush.fillStyle = '#fff';
      starPath(brush, middle, middle * 0.45);
      brush.fill();
    }));
  }
}

function fit() {
  if (!canvas) return;
  ratio = Math.min(2, window.devicePixelRatio || 1);
  const width = Math.round(innerWidth * ratio);
  const height = Math.round(innerHeight * ratio);
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
}

function open() {
  if (!canvas) {
    canvas = document.createElement('canvas');
    canvas.className = 'super-burst';
    canvas.setAttribute('aria-hidden', 'true');
    canvas.style.cssText = 'position:fixed;inset:0;width:100vw;height:100vh;pointer-events:none;z-index:2147483000';
  }
  if (!canvas.isConnected) document.body.appendChild(canvas);
  fit();
  pen = canvas.getContext('2d');
  if (!dots.length) drawPictures();
}

function close() {
  cancelAnimationFrame(frame);
  frame = 0;
  sparks = [];
  canvas?.remove();
  dots = [];
  stars = [];
}

function add(spark: Partial<Spark> & { kind: Kind; x: number; y: number }) {
  if (sparks.length >= MOST) return;
  sparks.push({
    vx: 0, vy: 0, fall: 0, drag: 0.98, age: 0, life: 60, size: 3, hue: any(HUES), shift: 0,
    turn: 0, spin: 0, twinkle: Math.random() * 6, width: 3, ...spark,
  });
}

function tick(now: number) {
  if (!pen || !canvas) return close();
  // Sparks move in 60ths of a second, whatever the screen's refresh rate.
  const beats = Math.min(3, Math.max(0.25, (now - last) / (1000 / 60)));
  last = now;
  fit();
  pen.setTransform(1, 0, 0, 1, 0, 0);
  pen.clearRect(0, 0, canvas.width, canvas.height);
  pen.setTransform(ratio, 0, 0, ratio, 0, 0);
  pen.globalCompositeOperation = 'lighter';
  sparks = sparks.filter(s => s.age < s.life);
  for (const s of sparks) {
    s.age += beats;
    const keep = s.drag ** beats;
    s.vx *= keep;
    s.vy = s.vy * keep + s.fall * beats;
    s.x += s.vx * beats;
    s.y += s.vy * beats;
    s.turn += s.spin * beats;
    s.hue += s.shift * beats;
    const t = Math.min(1, s.age / s.life);
    pen.globalAlpha = Math.max(0, (1 - t) * (s.kind === 'star' ? 0.6 + 0.4 * Math.sin(s.age * 0.5 + s.twinkle) : 1));
    if (s.kind === 'dot') {
      const r = s.size * (1 - t * 0.5) * 3;
      pen.drawImage(dots[step(s.hue)]!, s.x - r, s.y - r, r * 2, r * 2);
    } else if (s.kind === 'star') {
      const r = s.size * (t < 0.2 ? t / 0.2 : 1);
      pen.save();
      pen.translate(s.x, s.y);
      pen.rotate(s.turn);
      pen.drawImage(stars[step(s.hue)]!, -r, -r, r * 2, r * 2);
      pen.restore();
    } else {
      const reach = s.size * (t < 0.3 ? t / 0.3 : 1);
      pen.save();
      pen.translate(s.x, s.y);
      pen.rotate(s.turn);
      const beam = pen.createLinearGradient(0, 0, 0, -reach);
      beam.addColorStop(0, `hsla(${s.hue},95%,80%,.9)`);
      beam.addColorStop(1, `hsla(${s.hue},95%,70%,0)`);
      pen.fillStyle = beam;
      pen.beginPath();
      pen.moveTo(-s.width, 0);
      pen.lineTo(0, -reach);
      pen.lineTo(s.width, 0);
      pen.fill();
      pen.restore();
    }
  }
  pen.globalAlpha = 1;
  pen.globalCompositeOperation = 'source-over';
  if (sparks.length) frame = requestAnimationFrame(tick);
  else close();
}

function where(from: Element | { x: number; y: number }) {
  if (!(from instanceof Element)) return from;
  const box = from.getBoundingClientRect();
  return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
}

/** The reaction itself swells and settles as its burst goes off. */
function thump(target: Element) {
  if (!(target instanceof HTMLElement || target instanceof SVGElement) || typeof target.animate !== 'function') return;
  if (calm()) {
    target.animate(
      [{ boxShadow: '0 0 0 0 #d3b6ff00' }, { boxShadow: '0 0 14px 3px #d3b6ff88', offset: 0.3 }, { boxShadow: '0 0 0 0 #d3b6ff00' }],
      { duration: 900, easing: 'ease-out' },
    );
    return;
  }
  target.animate(
    [{ transform: 'scale(1)' }, { transform: 'scale(1.35)', offset: 0.18 }, { transform: 'scale(.94)', offset: 0.42 }, { transform: 'scale(1)' }],
    { duration: 700, easing: 'cubic-bezier(.2,.8,.3,1)' },
  );
}

/**
 * Plays a super reaction's burst from `from`: an element (usually the
 * reaction chip, which also swells) or a point in the window. `power`
 * scales it; 1 is a reaction chip's size.
 */
export function superBurst(from: Element | { x: number; y: number }, power = 1) {
  if (typeof document === 'undefined' || document.hidden) return;
  if (from instanceof Element) {
    if (!from.isConnected) return;
    thump(from);
  }
  if (calm()) return;
  const { x, y } = where(from);
  // Not worth drawing when it would land off screen.
  if (x < -60 || y < -60 || x > innerWidth + 60 || y > innerHeight + 60) return;
  open();
  const strength = Math.max(0.4, Math.min(2.5, power)) * 1.6;
  for (let i = 0; i < Math.round(30 * strength); i++) {
    const angle = random(0, Math.PI * 2);
    const speed = random(1.5, 4.5) * strength;
    add({ kind: 'dot', x, y, vx: Math.cos(angle) * speed, vy: Math.sin(angle) * speed - 1, fall: 0.06, drag: 0.93, life: random(34, 62), size: random(1.6, 3), shift: random(-3, 3) });
  }
  for (let i = 0; i < Math.round(9 * strength); i++) {
    const angle = random(0, Math.PI * 2);
    const speed = random(1, 3.2) * strength;
    add({ kind: 'star', x, y, vx: Math.cos(angle) * speed, vy: Math.sin(angle) * speed - 1.5, fall: 0.03, drag: 0.94, life: random(45, 78), size: random(4, 8), spin: random(-0.08, 0.08) });
  }
  for (let i = 0; i < 6; i++) {
    add({ kind: 'beam', x, y, turn: (i * Math.PI) / 3 + random(-0.3, 0.3), size: random(24, 40) * strength * 0.8, width: random(2, 3.5), life: 22 });
  }
  if (!frame) {
    last = performance.now();
    frame = requestAnimationFrame(tick);
  }
}

/** Whole Rays one super reaction costs. The Market charges it, not this. */
export const SUPER_PRICE = 5;

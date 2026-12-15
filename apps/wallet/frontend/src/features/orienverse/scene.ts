import { layout, journeys, river, limit, H, W, type World, type Resident, type Point, type Walker } from './world.ts';
import { landscape } from './landscape.ts';
import { paint, ink, bark, lite, wood, cream } from './paint.ts';
import { prepare, spritePainter, type Coat } from './sprites.ts';

const { min, max, sin, cos, round: rnd, floor, PI, hypot, abs } = Math;
export type Selection = { resident: Resident; home: boolean; activity: string; friend?: string; focused: boolean };
export type Target = { plot: number; home: boolean };
const activities = {
  road: 'Out for a walk',
  garden: 'Watering seedlings',
  flowers: 'Picking daisies',
  fish: 'Fishing',
  market: 'Choosing a peach',
  mill: 'Visiting the mill',
  bakery: 'Picking up bread',
  music: 'Humming a tune',
  picnic: 'Having a picnic',
  home: 'At home',
};

export function scene(cv: HTMLCanvasElement, world: World, update: (selected: Selection | null) => void) {
  const g = cv.getContext('2d', { alpha: false })!;
  const map = layout(world.district),
    sample = journeys(map, world.residents);
  const { land, smokes, mills, sparkles, blooms, ducks, lights } = landscape(map, world);
  const pen = paint(g);
  const { box, line, disk, pixel } = pen;
  let disposed = false,
    dirty = true;
  const coats = new Map<number, Coat>();
  for (const resident of world.residents)
    coats.set(
      resident.plot,
      prepare(resident, () => {
        dirty = true;
      }),
    );
  const sprite = spritePainter(g, coats, pen);
  let people: Walker[] = [];
  let focus: Target | null = null,
    pointer: Point | null = null,
    previous = '';
  // Frame both riverbank cottages. In a brand-new neighborhood, open
  // near its first resident even if they've walked out of town.
  const first = world.residents.length === 1 ? sample(world.time / 1000)[0] : undefined;
  const initial = first
    ? { x: (first.home.x + first.pos.x) / 2, y: (first.home.y + first.pos.y) / 2 - 15, z: 1.82 }
    : { x: 666, y: 449, z: 1.82 };
  let camera = { ...initial };
  let vw = 0,
    vh = 0,
    originX = 0,
    originY = 0,
    zoom = 1,
    ratio = 1,
    frame = 0,
    clock = -100;
  let offset = world.time - performance.now(),
    freeze: number | undefined;
  const now = () => freeze ?? (performance.now() + offset) / 1000;
  function resize() {
    const rect = cv.getBoundingClientRect();
    vw = rect.width;
    vh = rect.height;
    ratio = devicePixelRatio || 1;
    cv.width = rnd(vw * ratio);
    cv.height = rnd(vh * ratio);
    g.imageSmoothingEnabled = false;
    dirty = true;
  }
  function inside(x: number, y: number, k = 60) {
    return x >= originX - k && x < originX + vw / zoom + k && y >= originY - k && y < originY + vh / zoom + k;
  }
  function draw() {
    if (!vw || !vh || disposed) return;
    const time = now();
    people = sample(time);
    zoom = limit(camera.z * limit(vw / 960, 0.69, 1.25), max(vw / W, vh / H, 0.65), 7);
    const w = vw / zoom,
      h = vh / zoom;
    const followed = focus && people.find((p) => p.resident.plot === focus?.plot);
    if (focus && followed) {
      const target = focus.home ? followed.home : followed.pos;
      camera.x = target.x;
      camera.y = target.y - (focus.home ? 20 : 10);
    }
    camera.x = limit(camera.x, w / 2, W - w / 2);
    camera.y = limit(camera.y, h / 2, H - h / 2);
    // Draw straight to the display. The same translation applies to terrain,
    // residents and hit testing, even when the window moves between screens.
    pen.scale = ratio * zoom;
    const left = min(pixel(camera.x - w / 2), pixel(W) - cv.width);
    const top = min(pixel(camera.y - h / 2), pixel(H) - cv.height);
    originX = left / pen.scale;
    originY = top / pen.scale;
    // Check under the pointer again as residents walk past. Inspecting
    // another resident temporarily leaves the camera following its target.
    const hover = pointer && target(pointer);
    if (pointer) cv.style.cursor = hover ? 'zoom-in' : 'grab';
    const selected = hover && hover.plot !== focus?.plot ? hover : focus;
    const focused = !!focus && selected === focus;
    const picked = selected && people.find((p) => p.resident.plot === selected.plot);
    const activity = picked
      ? selected?.home
        ? picked.n === picked.home && !picked.walking
          ? 'Home now'
          : 'Away'
        : picked.friend
          ? 'Visiting with {0}'
          : picked.returning
            ? 'Heading home'
            : picked.walking
              ? 'Out for a walk'
              : activities[picked.n.tag]
      : '';
    const key = picked ? [picked.resident.plot, activity, picked.friend?.resident.plot, focused].join('-') : '';
    if (previous !== key) {
      previous = key;
      update(
        picked && selected
          ? {
              resident: picked.resident,
              home: selected.home,
              activity,
              friend: picked.friend?.resident.name || undefined,
              focused,
            }
          : null,
      );
    }
    g.setTransform(1, 0, 0, 1, -left, -top);
    g.drawImage(land, 0, 0, pixel(W), pixel(H));
    for (let [x, y, k] of sparkles)
      if (inside(x, y) && sin(time * 2 + k) > 0.22) {
        let a = x + sin(time * 2 + k) * 2;
        box(a, y, 4, 1, '#8be8df');
        if (cos(time * 2 + k) > 0.85) {
          box(a + 1, y - 1, 1, 3, cream);
        }
      }
    for (let [, y] of ducks)
      for (let i = 0; i < 3; i++) {
        let u = river(y + i * 9) + sin(time * 0.36 + i * 0.5) * 11,
          v = y + i * 8 + cos(time * 0.53 + i) * 3;
        disk(u, v, 5, 2, '#1d889e');
        disk(u, v - 2, 4, 2, i ? lite : cream);
        disk(u + (cos(time * 0.36 + i * 0.5) > 0 ? 3 : -3), v - 5, 2, 2, i ? lite : cream);
        let d = cos(time * 0.36 + i * 0.5) > 0 ? 1 : -1;
        box(u + 4 * d, v - 6, 1, 1, ink);
        box(u + 5 * d, v - 5, 2, 1, '#f79132');
      }
    for (let [x, y] of smokes)
      if (inside(x, y))
        for (let i = 0; i < 4; i++) {
          let v = (time * 7 + i * 7) % 28;
          disk(x + v * 0.45 + 2 * sin(v * 0.3 + x), y - v, 2 + floor(v / 8), 2 + floor(v / 11), '#fff5ce68');
        }
    for (let [x, y] of mills)
      if (inside(x, y)) {
        for (let k = 0; k < 4; k++) {
          let a = time * 0.62 + (k * PI) / 2,
            c = cos(a),
            s = sin(a);
          line(x, y, x + 28 * c, y + 28 * s, bark, 2);
          for (let j = 8; j < 28; j++) {
            let u = x + c * j,
              v = y + s * j;
            line(u, v, u - 5 * s, v + 5 * c, j % 6 === 3 ? wood : cream, 2);
          }
        }
        disk(x, y, 4, 4, bark);
        disk(x, y, 2, 2, lite);
      }
    people
      .slice()
      .sort((a, b) => a.pos.y - b.pos.y)
      .forEach((p) => {
        if (inside(p.pos.x, p.pos.y, 38)) sprite(p, time);
      });
    for (let [x, y] of blooms)
      if (inside(x, y))
        for (let i = 0; i < 3; i++) {
          let v = (time * 7 + i * 12 + x) % 35;
          box(x + v * 0.45 + sin(v * 0.38) * 4 - 5, y - 4 + v, 2, 1, '#ffbfc0');
        }
    for (let i = 0; i < 22; i++) {
      let u = 120 + ((i * 483 + time * 6) % (W + 320)) - 260,
        v = ((i * 117 + time * 1.1) % (H + 180)) - 90;
      if (!inside(u, v, 150)) continue;
      g.globalAlpha = 0.065;
      disk(u, v, 58, 26, '#354063');
      disk(u - 44, v + 8, 40, 20, '#354063');
      disk(u + 46, v + 6, 42, 19, '#354063');
      g.globalAlpha = 1;
    }
    let dusk = 0.5 - 0.5 * cos(time * 0.023);
    if (dusk > 0.38) {
      g.globalAlpha = (dusk - 0.38) * 0.84;
      box(originX, originY, w, h, '#252062');
      g.globalAlpha = 1;
      for (let [n, t] of lights)
        if (t !== 5 && inside(n.x, n.y))
          for (let i of [-1, 1]) {
            let x = n.x + i * (t === 4 ? 13 : 16),
              y = n.y - 19;
            g.globalAlpha = (dusk - 0.38) * 0.32;
            disk(x, y, 10, 9, '#ffbd49');
            disk(x, y, 6, 5, '#ffbd49');
            g.globalAlpha = 1;
            box(x - 3, y - 4, 3, 7, cream);
            box(x + 1, y - 4, 3, 7, cream);
          }
      for (let i = 0; i < 300; i++) {
        let x = ((137 * i) % W) + sin(i + time) * 5,
          y = ((197 * i) % H) + cos(i + time) * 4;
        if (inside(x, y) && sin(i + time * 2) > 0.35) {
          disk(x, y, 2, 2, '#fff76933');
          box(x, y, 1, 1, '#fffb8a');
        }
      }
    }
    if (selected && picked) {
      const q = selected.home ? picked.home : picked.pos,
        x = q.x,
        y =
          q.y -
          (selected.home ? 66 : (coats.get(selected.plot)?.height || 27) + (picked.friend ? 21 : 11)) +
          rnd(sin(time * 4));
      for (let i = 0; i < 5; i++) {
        box(x - 5 + i, y + i, 11 - i * 2, 1, ink);
        if (i < 4) box(x - 3 + i, y + i, 7 - i * 2, 1, '#ffe881');
      }
    }
  }
  function animate(ms: number) {
    if (disposed) return;
    if (ratio !== (devicePixelRatio || 1)) resize();
    if (!document.hidden && (dirty || (freeze === undefined && ms - clock >= 40))) {
      clock = ms;
      dirty = false;
      draw();
    }
    frame = requestAnimationFrame(animate);
  }
  function point(e: MouseEvent) {
    const b = cv.getBoundingClientRect();
    return { x: e.clientX - b.left, y: e.clientY - b.top };
  }
  function target(pt: Point): Target | null {
    const x = originX + pt.x / zoom,
      y = originY + pt.y / zoom;
    let best: Target | null = null,
      dist = max(12, 16 / zoom);
    for (const p of people) {
      const plot = p.resident.plot;
      const d = hypot(p.pos.x - x, (p.pos.y - (coats.get(plot)?.height || 22) * 0.5 - y) * 0.79);
      if (d < dist) {
        dist = d;
        best = { plot, home: false };
      }
    }
    if (best) return best;
    const house = people.find((p) => abs(p.home.x - x) < 26 && y < p.home.y - 6 && y > p.home.y - 52);
    return house ? { plot: house.resident.plot, home: true } : null;
  }
  function changeZoom(k: number, anchor?: Point) {
    const factor = limit(vw / 960, 0.69, 1.25);
    const minimum = max(vw / W, vh / H, 0.65);
    const current = limit(camera.z * factor, minimum, 7);
    const next = limit(current * k, minimum, 7);
    if (anchor && !focus) {
      camera.x += (anchor.x - vw / 2) * (1 / current - 1 / next);
      camera.y += (anchor.y - vh / 2) * (1 / current - 1 / next);
    }
    camera.z = next / factor;
    pointer = null;
    dirty = true;
  }
  function select(obj: Target | null) {
    pointer = null;
    focus = obj;
    if (obj) camera.z = max(obj.home ? 3.3 : 4.55, camera.z);
    dirty = true;
    draw();
  }
  function pan(dx: number, dy: number) {
    focus = pointer = null;
    camera.x += dx / zoom;
    camera.y += dy / zoom;
    dirty = true;
  }
  let start: Point | undefined,
    last: Point | undefined,
    drag = false;
  const events = new AbortController(),
    { signal } = events;
  cv.addEventListener(
    'pointerdown',
    (e) => {
      if (e.button !== 0) return;
      cv.setPointerCapture(e.pointerId);
      last = start = point(e);
      drag = false;
    },
    { signal },
  );
  cv.addEventListener(
    'pointermove',
    (e) => {
      const pt = point(e);
      if (!start || !last) {
        pointer = pt;
        dirty = true;
        return;
      }
      if (hypot(pt.x - start.x, pt.y - start.y) > 4) drag = true;
      if (drag) {
        cv.style.cursor = 'grabbing';
        pan(last.x - pt.x, last.y - pt.y);
        last = pt;
      }
    },
    { signal },
  );
  cv.addEventListener(
    'pointerup',
    (e) => {
      if (start && !drag) select(target(point(e)));
      start = last = undefined;
      cv.style.cursor = 'grab';
    },
    { signal },
  );
  cv.addEventListener(
    'lostpointercapture',
    () => {
      start = last = undefined;
    },
    { signal },
  );
  cv.addEventListener(
    'pointerleave',
    () => {
      pointer = null;
      dirty = true;
    },
    { signal },
  );
  cv.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      changeZoom(Math.exp(-limit(e.deltaY, -100, 100) * 0.0035), point(e));
    },
    { passive: false, signal },
  );
  const observer = new ResizeObserver(resize);
  observer.observe(cv);
  resize();
  draw();
  frame = requestAnimationFrame(animate);
  return {
    select,
    pan,
    zoom: changeZoom,
    sync(ms: number) {
      offset = ms - performance.now();
      dirty = true;
    },
    pause(paused: boolean) {
      freeze = paused ? now() : undefined;
      dirty = true;
    },
    position() {
      return { camera: { ...camera }, focus };
    },
    restore(state: { camera: typeof camera; focus: Target | null }) {
      camera = state.camera;
      focus = people.some((p) => p.resident.plot === state.focus?.plot) ? state.focus : null;
      dirty = true;
      draw();
    },
    reset() {
      camera = { ...initial };
      select(null);
    },
    destroy() {
      disposed = true;
      cancelAnimationFrame(frame);
      observer.disconnect();
      events.abort();
    },
  };
}

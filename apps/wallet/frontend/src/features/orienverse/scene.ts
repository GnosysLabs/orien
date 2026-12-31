import { greetings } from './greetings.ts';
import { landmark } from './landmarks.ts';
import { sites, type Project } from './world.ts';
import { cottage } from './cottage.ts';
import { environment } from './environment.ts';
import { skyAt, type Sky } from './sky.ts';
import {
  border,
  followFrame,
  localPeriod,
  turnSeconds,
  daylight,
  type Period,
  layout,
  journeys,
  walkers,
  homeOf,
  river,
  limit,
  H,
  W,
  type World,
  type Resident,
  type Point,
  type Walker,
} from './world.ts';
import { leave, take, terrain } from './terrain.ts';
import { paint, ink, bark, lite, wood, cream } from './paint.ts';
import { prepare, spritePainter, type Coat } from './sprites.ts';

const { max, sin, cos, round: rnd, floor, PI, hypot, abs } = Math;
export type Selection = {
  resident: Resident;
  home: boolean;
  activity: string;
  friend?: string;
  close?: boolean;
  inside?: number;
  room?: boolean;
  focused: boolean;
};
export type Target = { plot: number; home: boolean };
export const activities = {
  green: 'Out for a walk',
  sleep: 'Sleeping',
  shelter: 'Taking shelter',
  chase: 'Playing chase',
  gift: 'Exchanging gifts',
  visit: 'Visiting with {0}',
  birthday: 'Birthday party',
  merchant: 'Traveling merchant',
  derby: 'Fishing tournament',
  visitor: 'Forest visitor',
  bonfire: 'Bonfire',
  festival: 'Lantern festival',
  meteors: 'Meteor shower',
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

function description(p: Walker, home: boolean) {
  if (home && (p.walking || p.n !== p.home)) return 'Away';
  const kind = p.plan?.kind;
  if (p.indoors && kind) return activities[kind];
  if (home) return 'Home now';
  if (p.returning) return 'Heading home';
  if (p.walking) return activities.road;
  if (p.circle && p.busy) return 'Picnic with friends';
  if (p.friend) return kind === 'gift' ? activities.gift : activities.visit;
  if (p.busy && kind && kind !== 'visit' && kind !== 'gift') return activities[kind];
  return activities[p.n.tag];
}

const periodOf = (world: World, turn: number, everyone: Walker['resident'][]) =>
  world.timeline?.find((s) => s.turn === turn) ?? localPeriod(turn, everyone);
/**
 * What a scene stands on, made before it: the map, everyone's days on it, and
 * its drawing, which can take a few seconds. Nothing if `alive` says it isn't
 * wanted any more. With `keep`, the drawing waits a while for the next visit.
 */
export async function ground(world: World, touch: boolean, alive: () => boolean, keep = !touch) {
  // Every Orien of every house walks: the houses' first ones, then housemates.
  const everyone = walkers(world.residents);
  const map = layout(world.district),
    sample = journeys(map, everyone);
  const period = periodOf(world, floor(world.time / 1000 / turnSeconds), everyone);
  /** Drawn for another moment, or a village that has changed since. */
  const draw = (village: World['village'], at: Period, wanted: () => boolean) =>
    terrain(map, { ...world, village }, at.season, sample.wear(village?.trails ?? []), at.turn, touch ? 2 : 3, wanted, keep);
  const drawn = await draw(world.village, period, alive);
  return drawn && { everyone, map, sample, period, draw, drawn };
}
export type Ground = NonNullable<Awaited<ReturnType<typeof ground>>>;

export function scene(
  cv: HTMLCanvasElement,
  world: World,
  { everyone, map, sample, period: opening, draw: drawTerrain, drawn }: Ground,
  update: (selected: Selection | null) => void,
  weather?: (period: Period) => void,
  touch = false,
  onLandmark?: (key: Project) => void,
) {
  const g = cv.getContext('2d', { alpha: false })!;
  let schedule = world.timeline;
  let period = opening;
  function periodAt(time: number) {
    const turn = floor(time / turnSeconds);
    return (
      schedule?.find((s) => s.turn === turn) ?? (period.turn === turn ? period : localPeriod(turn, everyone))
    );
  }
  weather?.(period);
  // Remember each turn's weather so a change can finish easing in after the
  // server's schedule has moved on. Offline, every turn can be worked out.
  const skies = new Map<number, Period['weather']>(),
    announced = new Set<number>();
  function weatherOf(turn: number) {
    const known = schedule?.find((s) => s.turn === turn)?.weather ?? (period?.turn === turn ? period.weather : undefined);
    if (known) skies.set(turn, known);
    if (skies.size > 16) skies.delete(skies.keys().next().value!);
    return skies.get(turn) ?? (schedule ? undefined : localPeriod(turn, everyone).weather);
  }
  function skyNow(time: number): Sky {
    const turn = floor(time / turnSeconds);
    if (time - turn * turnSeconds > turnSeconds / 2 && weatherOf(turn + 1)) announced.add(turn + 1);
    if (announced.size > 16) announced.delete(announced.values().next().value!);
    return skyAt(time, weatherOf, (t) => !schedule || announced.has(t));
  }
  // Integrate windmill speed so a rising wind never jumps the sails.
  let sails = 0,
    sailsAt: number | undefined;
  let village = world.village;
  let sealEnabled = false;
  const starX = sites.observatory.x + 35, starY = sites.observatory.y - 62;
  function nightSealVisible() {
    return sealEnabled && !focus?.home && period.turn % 8 >= 6 &&
      village?.projects.items.some(item => item.kind === 'observatory' && item.finished != null);
  }
  function nightHit(pt: Point) {
    return nightSealVisible() &&
      hypot(originX + pt.x / zoom - starX, originY + pt.y / zoom - starY) < max(12, (touch ? 23 : 16) / zoom);
  }
  let terrainTurn = period.turn;
  let shown = take(drawn);
  let { land, smokes, mills, sparkles, blooms, ducks, lights } = shown.land;
  let repaints = 0;
  // The old drawing stays until the new one is done.
  async function repaintTerrain(at = period) {
    const id = ++repaints;
    const wanted = () => !disposed && id === repaints;
    terrainTurn = at.turn;
    const next = await drawTerrain(village, at, wanted);
    if (!next || !wanted() || next === shown) return;
    leave(shown);
    shown = take(next);
    ({ land, smokes, mills, sparkles, blooms, ducks, lights } = shown.land);
    dirty = true;
  }
  const pen = paint(g);
  const { box, line, disk, pixel } = pen;
  let disposed = false,
    dirty = true;
  const coats = new Map<number, Coat>();
  for (const resident of everyone)
    coats.set(
      resident.plot,
      prepare(resident, () => {
        dirty = true;
      }),
    );
  const nature = environment(pen, map, inside);
  const sprite = spritePainter(g, coats, pen);
  const greet = greetings(g, pen, coats);
  let people: Walker[] = [];
  let roomHit: ReturnType<typeof cottage>;
  let manualZoom = false;
  let focus: Target | null = null,
    pointer: Point | null = null,
    previous = '';
  // Frame both riverbank cottages. In a brand-new neighborhood, open
  // near its first resident even if they've walked out of town.
  const first = world.residents.length === 1 ? sample(world.time / 1000, period)[0] : undefined;
  const initial = first
    ? { x: (first.home.x + first.pos.x) / 2, y: (first.home.y + first.pos.y) / 2 - 15, z: touch ? 2.55 : 1.82 }
    : { x: 666, y: 449, z: touch ? 2.55 : 1.82 };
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
    ratio = Math.min(devicePixelRatio || 1, touch ? 2 : Infinity);
    cv.width = rnd(vw * ratio);
    cv.height = rnd(vh * ratio);
    g.imageSmoothingEnabled = false;
    dirty = true;
  }
  function inside(x: number, y: number, k = 60) {
    return x >= originX - k && x < originX + vw / zoom + k && y >= originY - k && y < originY + vh / zoom + k;
  }
  let displayedTime = now();
  function draw(photo = false) {
    if (!vw || !vh || disposed) return;
    const time = photo ? displayedTime : now();
    displayedTime = time;
    const next = periodAt(time);
    if (next !== period) {
      if (
        next.season !== period.season ||
        (next.turn !== terrainTurn && village && Object.values(village.homes).some((h) => next.turn - h.born <= 2))
      )
        void repaintTerrain(next);
      period = next;
      weather?.(period);
    }
    const dusk = 1 - daylight(time);
    const sky = skyNow(time);
    const wind = sky.wind;
    const step = sailsAt === undefined ? 0 : time - sailsAt;
    sails = (sails + (step > 0 && step < 1 ? step : 0) * (0.62 + 0.68 * wind)) % (2 * PI);
    sailsAt = time;
    people = sample(time, period);
    zoom = limit(camera.z * limit(vw / 960, 0.69, 1.25), max(vw / W, vh / H, 0.65), 7);
    const followed = focus && people.find((p) => p.resident.plot === focus?.plot);
    if (focus && followed && !focus.home) {
      const target = followFrame(followed, focus.home, coats.get(focus.plot)?.height || 24, vw, vh);
      camera.x = target.x;
      camera.y = target.y + (touch && vh > 480 ? 40 / target.zoom : 0);
      if (!manualZoom) {
        // Every locate action starts from the same framing, including after
        // manual zoom. Preserve that actual zoom when the user starts panning.
        zoom = target.zoom;
        camera.z = zoom / limit(vw / 960, 0.69, 1.25);
      }
    }
    const w = vw / zoom,
      h = vh / zoom;
    camera.x = limit(camera.x, w / 2 - border, W + border - w / 2);
    camera.y = limit(camera.y, h / 2 - border, H + border - h / 2);
    // Draw straight to the display. The same translation applies to terrain,
    // residents and hit testing, even when the window moves between screens.
    pen.scale = ratio * zoom;
    const left = Math.min(pixel(camera.x - w / 2), pixel(W + border) - cv.width);
    const top = Math.min(pixel(camera.y - h / 2), pixel(H + border) - cv.height);
    originX = left / pen.scale;
    originY = top / pen.scale;
    // Check under the pointer again as residents walk past. Inspecting
    // another resident temporarily leaves the camera following its target.
    const hover = pointer && target(pointer);
    if (pointer) cv.style.cursor = nightHit(pointer) ? 'pointer' : hover ? 'zoom-in' : focus?.home ? 'zoom-out' : beacon(pointer) ? 'pointer' : 'grab';
    const selected = hover && hover.plot !== focus?.plot ? hover : focus;
    const focused = !!focus && selected === focus;
    const picked = selected && people.find((p) => p.resident.plot === selected.plot);
    const activity = picked && selected ? description(picked, selected.home) : '';
    const friend =
      picked?.friend ??
      (picked?.indoors && picked.plan?.peer ? people.find((p) => p.resident.plot === picked.plan?.peer) : undefined);
    const close = !selected?.home && !!friend && (picked?.plan?.bond ?? 0) >= 3;
    const insidePlot = picked?.indoors ? people.find((p) => p.home === picked.n)?.resident.plot : undefined;
    const key = picked
      ? [
          picked.resident.plot,
          selected?.home,
          activity,
          friend?.resident.plot,
          close,
          focused,
          insidePlot,
          focus?.home,
        ].join('-')
      : '';
    if (previous !== key) {
      previous = key;
      update(
        picked && selected
          ? {
              resident: picked.resident,
              home: selected.home,
              activity,
              friend: friend?.resident.name || undefined,
              close,
              inside: insidePlot,
              room: focus?.home,
              focused,
            }
          : null,
      );
    }
    g.setTransform(1, 0, 0, 1, -left, -top);
    g.drawImage(
      land,
      -pixel(border),
      -pixel(border),
      pixel(W + border) + pixel(border),
      pixel(H + border) + pixel(border),
    );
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
          disk(
            x + v * (0.45 + 0.8 * wind) + 2 * sin(v * 0.3 + x),
            y - v,
            2 + floor(v / 8),
            2 + floor(v / 11),
            '#fff5ce68',
          );
        }
    for (let [x, y] of mills)
      if (inside(x, y)) {
        for (let k = 0; k < 4; k++) {
          let a = sails + (k * PI) / 2,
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
    nature.ground(period, sky, time, people, village);
    for (const item of village?.projects.items ?? []) {
      const site = sites[item.kind];
      if (site && inside(site.x, site.y, 74)) landmark(pen, item, time);
    }
    if (!photo && focus && followed && !focus.home && !followed.indoors) {
      const { x, y } = followed.pos;
      const radius = 13 + sin(time * 3) * 0.8;
      for (const stroke of [1.8, 1]) {
        for (let i = 0; i < 104; i++) {
          const angle = (i * PI) / 52;
          const a = x + cos(angle) * radius,
            b = y + sin(angle) * 4;
          box(a - stroke / 2, b - stroke / 2, stroke, stroke, stroke === 1 ? '#ffe881' : ink);
        }
      }
    }
    people
      .slice()
      .sort((a, b) => a.depth - b.depth || a.resident.plot - b.resident.plot)
      .forEach((p) => {
        if (!p.indoors && inside(p.pos.x, p.pos.y, 38)) {
          if (p.door) g.globalAlpha = 1 - p.door;
          sprite(p, time, period);
          g.globalAlpha = 1;
        }
      });
    const waving = greet(people, time);
    for (let [x, y] of blooms)
      if (inside(x, y))
        for (let i = 0; i < 3; i++) {
          let v = (time * 7 + i * 12 + x) % 35;
          box(
            x + v * 0.45 + sin(v * 0.38) * 4 - 5,
            y - 4 + v,
            2,
            1,
            period.season === 'autumn' ? '#f99346' : period.season === 'winter' ? '#fff' : '#ffbfc0',
          );
        }
    // Cloud shadows thicken and multiply one by one as the sky clouds over.
    for (let i = 0; i < 38; i++) {
      const shade = i < 22 ? 1 : limit(sky.cloud * 16 - (i - 22), 0, 1);
      if (shade <= 0) continue;
      let u = 120 + ((i * 483 + time * 6) % (W + 320)) - 260,
        v = ((i * 117 + time * 1.1) % (H + 180)) - 90;
      if (!inside(u, v, 150)) continue;
      g.globalAlpha = (0.065 + 0.06 * sky.cloud) * shade;
      disk(u, v, 58, 26, '#354063');
      disk(u - 44, v + 8, 40, 20, '#354063');
      disk(u + 46, v + 6, 42, 19, '#354063');
      g.globalAlpha = 1;
    }
    const occupied = new Set(people.filter((p) => p.indoors || (!p.walking && p.n.tag === 'home')).map((p) => p.n));
    if (dusk > 0.38) {
      g.globalAlpha = (dusk - 0.38) * 0.84;
      box(originX, originY, w, h, '#252062');
      g.globalAlpha = 1;
      for (let [n, t] of lights)
        if ((n.tag !== 'home' || occupied.has(n)) && inside(n.x, n.y))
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
      for (const item of village?.projects.items ?? []) {
        if (item.finished == null) continue;
        const site = sites[item.kind];
        if (!site || !inside(site.x, site.y, 74)) continue;
        const { x, y } = site;
        const v = y - { carnival: 32, lighthouse: 53, observatory: 12, fountain: 36, playground: 32 }[item.kind];
        disk(x, v, 17, 15, '#ffbd4933');
        if (item.kind === 'lighthouse') disk(x + 4 * cos(time * 1.5), v, 3, 4, cream);
        if (item.kind === 'carnival')
          for (let j = 0; j < 10; j++) {
            const angle = ((j + 0.5) * PI) / 5 + time * 0.23;
            disk(x + 24 * cos(angle), v + 24 * sin(angle), 1, 1, sin(j + time * 3) > 0 ? cream : lite);
          }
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
    nature.air(period, sky, time, originX, originY, w, h);
    if (!photo && nightSealVisible() && inside(starX, starY)) {
      const x = starX, y = starY;
      disk(x, y, 14, 14, '#ffe28440');
      disk(x, y, 10, 10, ink);
      disk(x, y, 9, 9, '#ffcf68');
      disk(x, y, 8, 8, '#373164');
      for (let i = -6; i <= 6; i++) {
        const width = [5, 3, 2, 1, 0, 0, 0][abs(i)]!;
        box(x - width, y + i, width * 2 + 1, 1, abs(i) < 2 ? '#fff7c6' : '#ffcf68');
      }
      disk(x - 4, y - 4, 1, 1, cream);
      disk(x + 4, y + 4, 1, 1, cream);
    }
    if (!photo && followed?.indoors && focus && !focus.home) {
      // Keep their identity visible when the door closes, even at a friend's home.
      const coat = coats.get(focus.plot);
      const { x, y } = followed.n;
      if (coat?.frame) {
        disk(x, y - 30, 13, 13, ink);
        disk(x, y - 30, 12, 12, '#ffe881');
        disk(x, y - 30, 11, 11, '#534056');
        const top = y - 30 - (35 - coat.height / 2) * 0.6;
        g.drawImage(coat.frame.close, pixel(x - 12), pixel(top), pixel(24), pixel(24));
      }
    }
    if (focus?.home && followed) {
      roomHit = cottage(
        g,
        coats,
        followed,
        people,
        period,
        time,
        ratio,
        village?.homes[followed.resident.plot]?.collection,
        touch && !photo,
        sky,
      );
      return;
    }
    if (!photo && selected && picked) {
      const q = selected.home ? picked.home : picked.indoors ? picked.n : picked.pos,
        x = q.x,
        y =
          q.y -
          (selected.home || picked.indoors
            ? 66
            : (coats.get(selected.plot)?.height || 27) + (picked.friend ? 21 : 11)) +
          rnd(sin(time * 4));
      // The focus ring remains visible. Let greetings and passing faces
      // take priority over the little arrow in the same space.
      if (
        waving.has(selected.plot) ||
        people.some(
          (other) =>
            other !== picked &&
            !other.indoors &&
            abs(other.pos.x - x) < 16 &&
            y <= other.pos.y &&
            y + 5 >= other.pos.y - (coats.get(other.resident.plot)?.height ?? 27),
        )
      )
        return;
      for (let i = 0; i < 5; i++) {
        box(x - 5 + i, y + i, 11 - i * 2, 1, ink);
        if (i < 4) box(x - 3 + i, y + i, 7 - i * 2, 1, '#ffe881');
      }
    }
  }
  function animate(ms: number) {
    if (disposed) return;
    if (ratio !== Math.min(devicePixelRatio || 1, touch ? 2 : Infinity)) resize();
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
    if (focus?.home) {
      const plot = roomHit?.(pt.x, pt.y);
      return plot ? { plot, home: false } : null;
    }
    const x = originX + pt.x / zoom,
      y = originY + pt.y / zoom;
    let best: Target | null = null,
      dist = max(12, (touch ? 23 : 16) / zoom);
    for (const p of people) {
      if (p.indoors) continue;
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
  // The lighthouse opens the adventure, when there is one to open.
  function beacon(pt: Point) {
    if (!onLandmark || focus?.home || !village?.projects.items.some((item) => item.kind === 'lighthouse')) return false;
    const { x, y } = sites.lighthouse,
      px = originX + pt.x / zoom,
      py = originY + pt.y / zoom,
      reach = touch ? 6 : 2;
    return abs(px - x) < 15 + reach && py > y - 72 - reach && py < y + 4 + reach;
  }
  function changeZoom(k: number, anchor?: Point) {
    if (focus?.home) return;
    const factor = limit(vw / 960, 0.69, 1.25);
    const minimum = max(vw / W, vh / H, 0.65);
    const current = zoom;
    manualZoom = true;
    const next = limit(current * k, minimum, 7);
    if (anchor && !focus) {
      camera.x += (anchor.x - vw / 2) * (1 / current - 1 / next);
      camera.y += (anchor.y - vh / 2) * (1 / current - 1 / next);
    }
    camera.z = next / factor;
    pointer = null;
    dirty = true;
  }
  // A house's room belongs to its first Orien, whoever opened it.
  function room(obj: Target | null): Target | null {
    if (!obj?.home) return obj;
    const walker = everyone.find((r) => r.plot === obj.plot);
    return walker ? { plot: homeOf(walker), home: true } : obj;
  }
  function select(obj: Target | null) {
    pointer = null;
    focus = room(obj);
    manualZoom = false;
    dirty = true;
    draw();
  }
  function pan(dx: number, dy: number) {
    focus = pointer = null;
    camera.x += dx / zoom;
    camera.y += dy / zoom;
    dirty = true;
  }
  // Capture both fingers. A pinch stays anchored to the world point
  // beneath the midpoint, even if both fingers also move across the map.
  const contacts = new Map<number, Point>();
  let start: Point | undefined,
    drag = false;
  let pinch: { span: number; zoom: number; x: number; y: number } | undefined;
  const events = new AbortController(),
    { signal } = events;
  function pair() {
    const [a, b] = [...contacts.values()] as [Point, Point];
    return { x: (a.x + b.x) / 2 - vw / 2, y: (a.y + b.y) / 2 - vh / 2, span: max(8, hypot(a.x - b.x, a.y - b.y)) };
  }
  cv.addEventListener(
    'pointerdown',
    (e) => {
      if (e.button !== 0 || contacts.size >= 2) return;
      cv.setPointerCapture(e.pointerId);
      pointer = null;
      start = point(e);
      contacts.set(e.pointerId, start);
      drag = contacts.size > 1;
      if (drag) {
        const { x, y, span } = pair();
        pinch = { span, zoom, x: camera.x + x / zoom, y: camera.y + y / zoom };
      }
    },
    { signal },
  );
  cv.addEventListener(
    'pointermove',
    (e) => {
      const pt = point(e),
        last = contacts.get(e.pointerId);
      if (!last) {
        if (!contacts.size && e.pointerType !== 'touch') {
          pointer = pt;
          dirty = true;
        }
        return;
      }
      if (focus?.home) {
        if (start && hypot(pt.x - start.x, pt.y - start.y) > 6) drag = true;
        return;
      }
      contacts.set(e.pointerId, pt);
      if (pinch) {
        const { x, y, span } = pair();
        const next = limit((pinch.zoom * span) / pinch.span, max(vw / W, vh / H, 0.65), 7);
        focus = null;
        camera = { x: pinch.x - x / next, y: pinch.y - y / next, z: next / limit(vw / 960, 0.69, 1.25) };
        dirty = true;
        return;
      }
      if (start && hypot(pt.x - start.x, pt.y - start.y) > (e.pointerType === 'touch' ? 8 : 4)) drag = true;
      if (drag) {
        cv.style.cursor = 'grabbing';
        pan(last.x - pt.x, last.y - pt.y);
      }
    },
    { signal },
  );
  function lift(e: PointerEvent) {
    if (!contacts.delete(e.pointerId)) return;
    if (e.type === 'pointerup' && !drag && start) {
      const pt = point(e),
        found = target(pt);
      if (nightHit(pt)) onLandmark?.('observatory');
      else if (!found && beacon(pt)) onLandmark?.('lighthouse');
      else select(found);
    }
    pinch = undefined;
    start = undefined;
    if (!contacts.size) cv.style.cursor = 'grab';
  }
  cv.addEventListener('pointerup', lift, { signal });
  cv.addEventListener('pointercancel', lift, { signal });
  cv.addEventListener('lostpointercapture', lift, { signal });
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
    snapshot() {
      // Render the displayed instant without selection marks. Copy it before
      // the next live frame so editing the postcard never moves its subjects.
      if (!cv.width || !cv.height) throw new Error('Empty view');
      draw(true);
      dirty = true;
      const image = document.createElement('canvas');
      const scale = Math.min(1, 1920 / Math.max(cv.width, cv.height));
      image.width = Math.max(1, rnd(cv.width * scale));
      image.height = Math.max(1, rnd(cv.height * scale));
      const photo = image.getContext('2d')!;
      photo.imageSmoothingEnabled = false;
      photo.drawImage(cv, 0, 0, image.width, image.height);
      if (touch && focus?.home) draw();
      const coat = focus && coats.get(focus.plot);
      return {
        image,
        district: world.district,
        period,
        date: new Date(),
        portrait: coat?.frame && { image: coat.frame.close, height: coat.height },
      };
    },
    site(key: Project) {
      const { x, y } = sites[key];
      camera = { x, y: y - 22, z: 4 };
      select(null);
    },
    skySeal(enabled: boolean) {
      sealEnabled = enabled;
      dirty = true;
    },
    village(next: World['village']) {
      if (
        JSON.stringify(next?.trails) !== JSON.stringify(village?.trails) ||
        JSON.stringify(next?.homes) !== JSON.stringify(village?.homes)
      ) {
        village = next;
        void repaintTerrain();
      } else village = next;
      dirty = true;
    },
    gathering() {
      const q = period.event === 'derby' ? nature.dock : map.green;
      camera = { x: q.x - (q === nature.dock ? 32 : 0), y: q.y - 19, z: 3.45 };
      select(null);
    },
    sync(ms: number, timeline?: Period[]) {
      schedule = timeline;
      offset = ms - performance.now();
      dirty = true;
    },
    pause(paused: boolean) {
      freeze = paused ? now() : undefined;
      dirty = true;
    },
    position() {
      return { camera: { ...camera }, focus, manualZoom };
    },
    restore(state: { camera: typeof camera; focus: Target | null; manualZoom?: boolean }) {
      camera = state.camera;
      manualZoom = !!state.manualZoom;
      focus = people.some((p) => p.resident.plot === state.focus?.plot) ? room(state.focus) : null;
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
      leave(shown);
    },
  };
}

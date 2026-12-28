// Draws the notes on a brain of dots. No library: WebGL2 and the page's own elements.
// Units: the brain is 2 long. x is left to right, y is up, z is front to back (back is +z).

import { $, clamp, close, dice, graph, mix, near, open, sessions, smooth, start, uses } from "./notes.js";
import { tools } from "./gl.js";

const canvas = $("brain");
const gl = canvas.getContext("webgl2", { antialias: false, alpha: false, powerPreference: "high-performance" });
if (!gl) $("trouble").textContent = "This browser has no WebGL 2, so the brain can't be drawn.";

// ------------------------------------------------------------------ numbers

const random = dice(20261223);
const unit = (v) => { const l = Math.hypot(...v) || 1; return [v[0] / l, v[1] / l, v[2] / l]; };

const perm = Uint8Array.from({ length: 512 }, (_, i) => i);
for (let i = 255; i > 0; i--) { const j = Math.floor(random() * (i + 1)); [perm[i], perm[j]] = [perm[j], perm[i]]; }
for (let i = 0; i < 256; i++) perm[256 + i] = perm[i];
const corner = (h, x, y, z) => {
  const u = (h & 15) < 8 ? x : y, v = (h & 15) < 4 ? y : (h & 13) === 12 ? x : z;
  return (h & 1 ? -u : u) + (h & 2 ? -v : v);
};
/** Perlin noise, about -0.8 to 0.8. */
function noise(x, y, z) {
  const X = Math.floor(x), Y = Math.floor(y), Z = Math.floor(z);
  x -= X; y -= Y; z -= Z;
  const ease = (t) => t * t * t * (t * (t * 6 - 15) + 10);
  const u = ease(x), v = ease(y), w = ease(z);
  const A = perm[X & 255] + (Y & 255), B = perm[(X & 255) + 1] + (Y & 255), k = Z & 255;
  const at = (i, dx, dy, dz) => corner(perm[(perm[i & 511] + k + dz) & 511], x - dx, y - dy, z - dz);
  const face = (dz) => mix(mix(at(A, 0, 0, dz), at(B, 1, 0, dz), u), mix(at(A + 1, 0, 1, dz), at(B + 1, 1, 1, dz), u), v);
  return mix(face(0), face(1), w);
}

// ------------------------------------------------------------------ the brain's shape

/** 1 on the outside of the cerebrum. Round above; below, fuller at the sides and cut flat. */
function outside(x, y, z) {
  const ax = Math.abs(x) / 0.81, az = Math.abs(z);
  if (y >= 0) return ax ** 2 + (y / 0.69) ** 2 + az ** 2;
  // Square from side to side, round from front to back.
  const low = smooth(0, 0.3, -y), n = mix(2, 5, low);
  const deep = 0.6 - 0.05 * smooth(0.15, 0.75, Math.abs(x)) - 0.17 * z;
  return ((ax * (1 + 0.045 * low)) ** n + (-y / deep) ** n) ** (2 / n) + az ** 2;
}

/** Folds: 0 in a groove, rising to the top of a fold. Each side of the brain has its own. */
function fold(x, y, z) {
  const s = x > 0 ? 7.3 : -3.1;
  const wx = noise(x * 1.7 + s, y * 1.7, z * 1.7), wy = noise(x * 1.7, y * 1.7 + s + 9, z * 1.7);
  return Math.abs(noise(x * 2.8 + wx * 1.7 + s, y * 3.6 + wy * 1.7, z * 2.6 + wx * 1.4 - s));
}

/** The point of the cerebrum's surface in direction d, with its way out. */
function onCortex(d) {
  let lo = 0.3, hi = 1.3;
  for (let i = 0; i < 18; i++) {
    const r = (lo + hi) / 2;
    if (outside(d[0] * r, d[1] * r, d[2] * r) < 1) lo = r; else hi = r;
  }
  const p = d.map((v) => v * lo), e = 0.01, f = outside(...p);
  const n = unit([outside(p[0] + e, p[1], p[2]) - f, outside(p[0], p[1] + e, p[2]) - f, outside(p[0], p[1], p[2] + e) - f]);
  // The two halves part at the middle: rounded off at the top, wide open underneath.
  const side = Math.sign(p[0]) || 1, ax = Math.abs(p[0]);
  const near = 1 - smooth(0, 0.2, ax);
  const gap = 0.034 + 0.15 * smooth(0.3, 0.7, -p[1]);
  p[0] = side * (gap + ax * (1 - gap / 0.82));
  if (p[1] > 0 || Math.abs(p[2]) > 0.6) { p[1] *= 1 - 0.17 * near ** 3; p[2] *= 1 - 0.08 * near ** 3; }
  n[0] -= side * near * 0.9;
  return { p, n: unit(n) };
}

function someDirection() {
  const y = random() * 2 - 1, a = random() * Math.PI * 2, r = Math.sqrt(1 - y * y);
  return [r * Math.cos(a), y, r * Math.sin(a)];
}

/** Every dot: place (3), way out (3), size, light. */
function makeDots() {
  const out = [];
  const add = (p, n, size, light) => out.push(p[0], p[1], p[2], n[0], n[1], n[2], size, light);
  const step = 0.075, e = 0.012;
  for (let made = 0; made < 36000;) {
    const { p, n } = onCortex(someDirection());
    const f = fold(...p);
    // Grooves stay dark.
    if (random() > smooth(0.07, 0.19, f) * 0.975 + 0.025) continue;
    // Dots line up along the folds, like the lines of a map.
    const g = [fold(p[0] + e, p[1], p[2]) - f, fold(p[0], p[1] + e, p[2]) - f, fold(p[0], p[1], p[2] + e) - f].map((v) => v / e);
    const up = g[0] * n[0] + g[1] * n[1] + g[2] * n[2];
    const t = g.map((v, i) => v - up * n[i]), tt = t[0] ** 2 + t[1] ** 2 + t[2] ** 2;
    const move = tt > 0.15 ? clamp(((Math.round(f / step) || 1) * step - f) / tt, -0.03, 0.03) : 0;
    const rise = 0.035 * smooth(0, 0.3, f) - 0.02;
    const q = p.map((v, i) => v + t[i] * move * 0.75 + n[i] * rise + (random() - 0.5) * 0.007);
    add(q, n, 0.8 + random() * 0.6, (0.7 + 0.3 * random()) * (0.7 + 0.35 * smooth(0.05, 0.25, f)));
    made++;
  }
  // The walls between the two halves.
  for (let made = 0; made < 1500;) {
    const y = random() * 1.4 - 0.65, z = random() * 2 - 1, side = random() < 0.5 ? -1 : 1;
    if (outside(0, y * 1.08, z * 1.05) > 1 || fold(side * 0.03, y, z) < 0.05) continue;
    add([side * (0.05 + 0.15 * smooth(0.3, 0.7, -y)), y, z], [-side, 0, 0], 0.8, -0.3);
    made++;
  }
  // The cerebellum: rings, one above the other, with a seam down the middle.
  const rings = 15;
  for (let made = 0; made < 6200;) {
    const loose = random() < 0.3;
    const h = loose ? random() * 2 - 1 : (Math.floor(random() * rings) + 0.5) / rings * 2 - 1;
    const r = Math.sqrt(1 - h * h), a = random() * Math.PI * 2;
    if (random() > r) continue;
    const n = [r * Math.cos(a), h, r * Math.sin(a)];
    if (Math.abs(n[0]) < 0.035) continue;
    const pinch = 1 - 0.07 * Math.exp(-((n[0] / 0.16) ** 2));
    add([n[0] * 0.4, -0.67 + n[1] * 0.23 * pinch + (random() - 0.5) * 0.004, 0.52 + n[2] * 0.43 * pinch],
      unit([n[0] / 0.4, n[1] / 0.23, n[2] / 0.43]), 0.65 + random() * 0.45, 0.62);
    made++;
  }
  // The stem.
  for (let i = 0; i < 1900; i++) {
    const t = Math.sqrt(random()), a = random() * Math.PI * 2, r = mix(0.1, 0.075, t);
    add([Math.cos(a) * r, mix(-0.62, -1.06, t), mix(0.12, 0.26, t) + Math.sin(a) * r],
      [Math.cos(a), 0, Math.sin(a)], 0.65 + random() * 0.4, 0.6);
  }
  return new Float32Array(out);
}

// ------------------------------------------------------------------ drawing

const VIEW = `#version 300 es
precision highp float;
uniform mat3 turn; uniform vec4 lens; uniform float dpr;
const float FAR = 4.4;
// lens: scale x, scale y, shift y, pixels per unit
vec4 project(vec3 v) { float w = (FAR - v.z) / FAR; return vec4(v.x * lens.x, v.y * lens.y + lens.z * w, 0., w); }
`;
const { program, mesh } = gl ? tools(gl, VIEW) : {};
const dotProgram = gl && program(`
layout(location=0) in vec3 place; layout(location=1) in vec3 out_; layout(location=2) in vec2 look;
out float light;
void main() {
  vec3 v = turn * place, n = turn * out_;
  gl_Position = project(v);
  float facing = dot(n, normalize(vec3(0., 0., FAR) - v));
  float rim = pow(1. - abs(facing), 2.5);
  float sky = mix(.5, 1.15, smoothstep(-.6, .5, v.y)) * mix(.4, 1., smoothstep(-.9, -.2, n.y));
  // A light below 0 marks the inner walls, which never shine at the edge.
  light = look.y < 0. ? -look.y * smoothstep(0., .5, facing) : look.y * sky * (facing > 0. ? .92 + .75 * rim : .07 + .5 * rim);
  gl_PointSize = max(1., look.x * 1.8 * dpr * clamp(lens.w / 331., .7, 2.) / gl_Position.w);
}`, `
in float light;
void main() {
  float d = length(gl_PointCoord - .5);
  color = vec4(vec3(.97, 1., .98) * light * smoothstep(.55, .3, d), 1.);
}`);

const lineProgram = gl && program(`
layout(location=0) in vec3 a; layout(location=1) in vec3 b; layout(location=2) in vec4 ca; layout(location=3) in vec4 cb;
layout(location=4) in vec2 along;
uniform vec2 screen; uniform float wide, grow, fade;
out vec4 tint;
void main() {
  vec4 p = project(turn * a), q = project(turn * b);
  vec2 way = (q.xy / q.w - p.xy / p.w) * screen;
  vec2 off = normalize(vec2(-way.y, way.x) + 1e-6) * wide * dpr / screen;
  int i = gl_VertexID;
  bool end = i > 1;
  gl_Position = end ? q : p;
  gl_Position.xy += off * (i % 2 == 0 ? 1. : -1.) * gl_Position.w;
  tint = end ? cb : ca;
  tint.a *= fade * step(end ? along.y : along.x, grow);
}`, `in vec4 tint; void main() { color = vec4(tint.rgb * tint.a, 1.); }`);

const noteProgram = gl && program(`
layout(location=0) in vec3 place; layout(location=1) in vec3 out_; layout(location=2) in vec4 look;
out vec3 fill; out float size;
void main() {
  vec3 v = turn * place, n = turn * out_;
  gl_Position = project(v);
  float facing = dot(n, normalize(vec3(0., 0., FAR) - v));
  fill = look.rgb * mix(.16, 1., smoothstep(-.32, .02, facing));
  size = (look.a + 2.) * dpr * mix(.8, 1., smoothstep(-.3, .1, facing)) * clamp(lens.w / 331., .8, 1.6);
  gl_PointSize = size;
}`, `
in vec3 fill; in float size;
uniform float dot_;
void main() {
  vec2 d = abs(gl_PointCoord - .5) * size;
  color = vec4(max(d.x, d.y) > size * .5 - dot_ ? vec3(.01) : fill, 1.);
}`);

const dots = gl && mesh([3, 3, 2]);
const squares = gl && mesh([3, 3, 4]);
const LINE = [3, 3, 4, 4, 2];
const quiet = gl && mesh(LINE, 1), fan = gl && mesh(LINE, 1), sparks = gl && mesh(LINE, 1);
if (gl) dots.fill(makeDots());

// ------------------------------------------------------------------ the notes

let spots = [];     // for each note, its place and way out
let hubs = new Set();
let labels = [];
const kept = new Map(); // a note keeps its spot when others come and go
let slots = [];

function makeSlots(count) {
  slots = [];
  for (let n = Math.ceil(count * 1.7); slots.length < count * 1.25; n = Math.ceil(n * 1.15)) {
    slots = [];
    for (let i = 0; i < n; i++) {
      const y = 1 - (i + 0.5) / n * 2, a = i * Math.PI * (3 - Math.sqrt(5)), r = Math.sqrt(1 - y * y);
      if (y < -0.4 || Math.abs(r * Math.cos(a)) < 0.07) continue;
      const s = onCortex([r * Math.cos(a), y, r * Math.sin(a)]);
      slots.push({ p: s.p.map((v, k) => v + s.n[k] * 0.018), n: s.n, used: false });
    }
  }
  kept.clear();
}

/** Gives every note a spot: each group fills one region, its most linked notes spread over it. */
function place() {
  const { notes } = graph;
  if (slots.length < notes.length) makeSlots(notes.length);
  const ids = new Set(notes.map((n) => n.id));
  for (const [id, slot] of kept) if (!ids.has(id)) { slot.used = false; kept.delete(id); }
  const far = (a, b) => (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2;
  const groups = new Map();
  notes.forEach((n, i) => groups.set(n.group, [...(groups.get(n.group) ?? []), i]));
  const middles = [];
  for (const members of [...groups.values()].sort((a, b) => b.length - a.length)) {
    const home = members.map((i) => kept.get(notes[i].id)).find(Boolean);
    const free = slots.filter((s) => !s.used);
    const middle = home?.p ?? (middles.length
      ? free.reduce((best, s) => {
          const d = Math.min(...middles.map((m) => far(m, s.p)));
          return d > best.d ? { d, p: s.p } : best;
        }, { d: -1, p: [0, 0, 1] }).p
      : [0.5, 0.45, 0.4]);
    middles.push(middle);
    free.sort((a, b) => far(a.p, middle) - far(b.p, middle));
    const fresh = members.filter((i) => !kept.has(notes[i].id)).sort((a, b) => notes[b].links - notes[a].links);
    const region = free.slice(0, fresh.length);
    for (const i of fresh) {
      const slot = region.splice(Math.floor(((middles.length * 0.31 + region.length * 0.618) % 1) * region.length), 1)[0];
      slot.used = true;
      kept.set(notes[i].id, slot);
    }
  }
  spots = notes.map((n) => kept.get(n.id));
}

function take(before) {
  const pinned = before.notes[shown]?.id;
  const { notes } = graph;
  // Before the sessions are counted the most linked notes stand in for the most used ones.
  const byUse = notes.map((_, i) => i).sort((a, b) => uses(notes[b]) - uses(notes[a]) || notes[b].links - notes[a].links);
  hubs = new Set(byUse.slice(0, Math.max(6, Math.round(notes.length / 60))));
  place();
  pickLabels(byUse);
  drawQuiet();
  show(notes.findIndex((n) => n.id === pinned), true);
  sparkle.length = 0;
}

/** Names go to a few notes only: the most used ones, then used notes far from every name so far. */
function pickLabels(byUse) {
  const named = byUse.slice(0, 5);
  const pool = byUse.slice(0, 200);
  while (named.length < Math.min(20, pool.length)) {
    let best = -1, reach = -1;
    for (const i of pool) {
      const d = Math.min(...named.map((j) => Math.hypot(...spots[i].p.map((v, k) => v - spots[j].p[k]))));
      if (d > reach) { reach = d; best = i; }
    }
    if (reach <= 0) break;
    named.push(best);
  }
  $("labels").replaceChildren(...(labels = named.map((note) => {
    const el = document.createElement("div"), text = document.createElement("div"), name = document.createElement("b");
    el.className = "label";
    text.append("OBJECT " + String(note + 1).padStart(3, "0"), name);
    name.textContent = graph.notes[note].label;
    el.append(document.createElement("i"), text);
    return { note, el, wide: 0 };
  })).map((l) => l.el));
  for (const l of labels) l.wide = l.el.lastChild.offsetWidth;
}

// ------------------------------------------------------------------ links

const STEPS = 22;
/** The point at t on the link from a to b, which bends through the inside of the brain. */
function bend(a, b, t) {
  const u = 1 - t, k = 2 * u * t * 0.5 * 0.74;
  return [0, 1, 2].map((i) => a[i] * (u * u + k) + b[i] * (t * t + k));
}
function addLink(out, a, b, from, to, color, steps = STEPS) {
  let p = bend(a, b, from), c = color(0);
  for (let i = 1; i <= steps; i++) {
    const q = bend(a, b, mix(from, to, i / steps)), d = color(i / steps);
    out.push(...p, ...q, ...c, ...d, (i - 1) / steps, i / steps);
    p = q; c = d;
  }
}

/** At rest only a few links show, between notes that carry a name. */
function drawQuiet() {
  const out = [], done = new Set();
  for (const { note } of labels) {
    const mates = [...near[note]].sort((a, b) => graph.notes[b].links - graph.notes[a].links);
    let left = done.size < 9 ? 1 : 0;
    for (const mate of mates) {
      if (!left) break;
      const key = Math.min(note, mate) + "-" + Math.max(note, mate);
      if (done.has(key) || Math.hypot(...spots[note].p.map((v, k) => v - spots[mate].p[k])) < 0.6) continue;
      done.add(key);
      addLink(out, spots[note].p, spots[mate].p, 0, 1, () => [0.75, 0.75, 0.75, 0.5]);
      left--;
    }
  }
  quiet.fill(new Float32Array(out));
}

let shown = -1, shownAt = 0;
/** Fans out the links of a note in red and shows its box; -1 puts them away. */
function show(note, again = false) {
  if (note === shown && !again) return;
  if (!again) shownAt = performance.now();
  shown = note;
  $("tip").hidden = note < 0;
  const out = [];
  if (note >= 0) {
    const { label, group } = graph.notes[note];
    $("tip").firstChild.textContent = label;
    $("tip").lastChild.textContent = group + ", " + sessions(uses(graph.notes[note]));
    const thin = clamp(60 / (near[note].length || 1), 0.35, 1);
    for (const mate of near[note]) {
      addLink(out, spots[note].p, spots[mate].p, 0, 1,
        (t) => [1, mix(0.3, 0.17, t), mix(0.12, 0.15, t), mix(0.95, 0.5, Math.sqrt(t)) * mix(thin, 1, 0.25)]);
    }
  }
  fan.fill(new Float32Array(out));
  paintNotes();
}

function paintNotes() {
  const { notes } = graph, mates = new Set(shown >= 0 ? near[shown] : []);
  const base = clamp(8 * Math.sqrt(300 / Math.max(1, notes.length)), 5, 8);
  const out = [], top = [], most = Math.log1p(Math.max(1, ...notes.map(uses)));
  // The more sessions used a note, the brighter: none is a dark grey.
  const shine = (n) => { const light = uses(n) ? 0.42 + 0.58 * Math.log1p(uses(n)) / most : 0.2; return [light, light, light]; };
  notes.forEach((n, i) => {
    const hub = hubs.has(i), lit = i === shown;
    const color = lit || hub ? (mates.has(i) ? [1, 0.2, 0.1] : [0.97, 0.49, 0.12]) : shine(n);
    const size = hub ? 12 : lit ? 10 : mates.has(i) ? base + 1.5 : base - 1.5 + 4 * Math.log1p(uses(n)) / most;
    (lit || hub || mates.has(i) ? top : out).push(...spots[i].p, ...spots[i].n, ...color, size);
  });
  squares.fill(new Float32Array([...out, ...top]));
}

/** Short bright streaks that run along links picked at random. */
const sparkle = [];
function moveSparks(dt) {
  const { links } = graph;
  while (links.length && sparkle.length < 20) {
    // Long links are picked more often: on a short one a streak is only a blink.
    const span = ([a, b]) => Math.hypot(...spots[a].p.map((v, k) => v - spots[b].p[k]));
    const some = Array.from({ length: 4 }, () => links[Math.floor(Math.random() * links.length)]);
    const [a, b] = some.reduce((x, y) => (span(y) > span(x) ? y : x)), back = Math.random() < 0.5;
    sparkle.push({ a: back ? b : a, b: back ? a : b, t: -Math.random() * 1.2, speed: 0.35 + Math.random() * 0.4, red: sparkle.length % 5 < 2 });
  }
  const out = [];
  for (let i = sparkle.length - 1; i >= 0; i--) {
    const s = sparkle[i];
    s.t += s.speed * dt;
    const from = clamp(s.t - 0.24, 0, 1), to = clamp(s.t, 0, 1);
    if (from >= 1) { sparkle.splice(i, 1); continue; }
    if (to <= 0) continue;
    const c = s.red ? [1, 0.2, 0.17] : [1, 1, 1];
    addLink(out, spots[s.a].p, spots[s.b].p, from, to, (t) => [...c, 0.95 * t], 8);
  }
  sparks.fill(new Float32Array(out), gl.DYNAMIC_DRAW);
}

// ------------------------------------------------------------------ the view

// ?yaw=90&pitch=10&roll=0 (degrees) holds the brain still at that angle.
const asked = new URLSearchParams(location.search);
const degrees = (name, other) => asked.has(name) ? Number(asked.get(name)) * Math.PI / 180 : other;
const still = asked.has("yaw");
const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
const view = { yaw: degrees("yaw", 0), pitch: degrees("pitch", 0.12), roll: degrees("roll", 0), zoom: 1, vx: 0, vy: 0, goal: null };
let aside = 0; // how far the open page pushes the brain to the left
let wide = 0, high = 0, dpr = 1, scale = 1, middle = 0, turn = new Float32Array(9);

function resize() {
  dpr = Math.min(2, devicePixelRatio || 1);
  wide = innerWidth; high = innerHeight;
  canvas.width = Math.round(wide * dpr);
  canvas.height = Math.round(high * dpr);
}
addEventListener("resize", resize);

function aim() {
  const [cy, sy, cp, sp, cr, sr] = [view.yaw, view.pitch, view.roll].flatMap((a) => [Math.cos(a), Math.sin(a)]);
  // Turn about y, then tip about x, then lean about z. Written column by column.
  const rows = [[cy, 0, sy], [sp * sy, cp, -sp * cy], [-cp * sy, sp, cp * cy]];
  const lean = [rows[0].map((v, i) => v * cr - rows[1][i] * sr), rows[0].map((v, i) => v * sr + rows[1][i] * cr), rows[2]];
  for (let c = 0; c < 3; c++) for (let r = 0; r < 3; r++) turn[c * 3 + r] = lean[r][c];
  scale = 331 * Math.min(high / 1018, wide / 760) * view.zoom;
  middle = high * 0.538;
}
const turned = (v) => [0, 1, 2].map((r) => turn[r] * v[0] + turn[3 + r] * v[1] + turn[6 + r] * v[2]);
const FAR = 4.4;
/** Where a note is on the screen, and how much it faces us (below 0: behind). */
function seen(note) {
  const v = turned(spots[note].p), n = turned(spots[note].n), w = (FAR - v[2]) / FAR;
  const eye = unit([-v[0], -v[1], FAR - v[2]]);
  return { x: wide / 2 - aside + v[0] * scale / w, y: middle - v[1] * scale / w, facing: n[0] * eye[0] + n[1] * eye[1] + n[2] * eye[2] };
}

/** Turns the brain until the note faces us. */
function face(note) {
  const [x, y, z] = spots[note].p, yaw = Math.atan2(-x, z);
  const around = Math.round((view.yaw - yaw) / (2 * Math.PI)) * 2 * Math.PI;
  view.goal = { yaw: yaw + around + 0.25, pitch: clamp(Math.atan2(y, Math.hypot(x, z)) * 0.6, -0.5, 0.7) };
  view.vx = view.vy = 0;
}

let last = 0, rate = 60, pinned = false;
function frame(now) {
  requestAnimationFrame(frame);
  const dt = Math.min(0.05, (now - last) / 1000);
  rate = mix(rate, 1000 / Math.max(1, now - last), 0.05);
  last = now;
  if (!still) {
    if (view.goal) {
      const k = calm ? 1 : 1 - Math.exp(-dt * 5.5);
      view.yaw += (view.goal.yaw - view.yaw) * k;
      view.pitch += (view.goal.pitch - view.pitch) * k;
      if (Math.abs(view.goal.yaw - view.yaw) < 0.002) view.goal = null;
    } else if (!drag) {
      const slow = Math.exp(-dt * 3);
      view.yaw += view.vx * dt; view.pitch = clamp(view.pitch + view.vy * dt, -1.3, 1.3);
      view.vx *= slow; view.vy *= slow;
      if (shown < 0 && !calm) view.yaw += 0.125 * dt; // 7 degrees a second
    }
  }
  const push = $("reader").hidden || wide < 1000 ? 0 : 280;
  aside = calm ? push : mix(aside, push, 1 - Math.exp(-dt * 7));
  aim();
  if (!drag && !pinned && pointer) hover();
  if (!calm) moveSparks(dt);

  gl.viewport(Math.round(-aside * dpr), 0, canvas.width, canvas.height);
  gl.clearColor(0.008, 0.008, 0.012, 1);
  gl.clear(gl.COLOR_BUFFER_BIT);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE);
  const use = ({ p, at }) => {
    gl.useProgram(p);
    gl.uniformMatrix3fv(at.turn, false, turn);
    gl.uniform4f(at.lens, scale * 2 / wide, scale * 2 / high, 1 - middle * 2 / high, scale);
    gl.uniform1f(at.dpr, dpr);
    return at;
  };
  use(dotProgram);
  gl.bindVertexArray(dots.vao);
  gl.drawArrays(gl.POINTS, 0, dots.count);
  const at = use(lineProgram);
  gl.uniform2f(at.screen, canvas.width, canvas.height);
  const lines = (m, width, grow, fade) => {
    if (!m.count) return;
    gl.uniform1f(at.wide, width); gl.uniform1f(at.grow, grow); gl.uniform1f(at.fade, fade);
    gl.bindVertexArray(m.vao);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, m.count);
  };
  lines(quiet, 0.9, 1, shown < 0 ? 1 : 0.6);
  lines(sparks, 1.7, 1, 1);
  gl.blendEquation(gl.MAX); // hundreds of links meet at a hub: keep them red there
  lines(fan, 1.25, calm ? 1 : Math.min(1, (now - shownAt) / 320), 1);
  gl.blendEquation(gl.FUNC_ADD);
  gl.disable(gl.BLEND);
  gl.uniform1f(use(noteProgram).dot_, dpr);
  gl.bindVertexArray(squares.vao);
  gl.drawArrays(gl.POINTS, 0, squares.count);
  words();
}

/** Moves the names to their notes. A name that would cover another one waits. */
function words() {
  const boxes = [];
  if (shown >= 0) {
    const s = seen(shown), tip = $("tip");
    tip.style.transform = `translate(${s.x}px, ${s.y}px)`;
    tip.classList.toggle("left", s.x > wide - 420);
    boxes.push([s.x - 20, s.y - 20, s.x + 300, s.y + 26]);
  }
  for (const l of labels) {
    const s = seen(l.note), left = s.x + 30 + l.wide > wide;
    const box = left ? [s.x - 30 - l.wide, s.y - 14, s.x + 14, s.y + 22] : [s.x - 14, s.y - 14, s.x + 30 + l.wide, s.y + 22];
    const clear = l.note !== shown && s.facing > -0.3 && !boxes.some((b) => b[0] < box[2] && b[2] > box[0] && b[1] < box[3] && b[3] > box[1]);
    l.on = mix(l.on ?? 0, clear ? smooth(-0.3, 0.12, s.facing) * 0.9 + 0.1 : 0, 0.18);
    if (clear) boxes.push(box);
    l.el.classList.toggle("left", left);
    l.el.style.opacity = l.on < 0.02 ? 0 : l.on.toFixed(2);
    l.el.style.transform = `translate(${s.x.toFixed(1)}px, ${s.y.toFixed(1)}px)`;
  }
}

// ------------------------------------------------------------------ hands

let drag = null, pointer = null;
function under(x, y) {
  let best = -1, reach = 13;
  for (let i = 0; i < spots.length; i++) {
    const s = seen(i);
    if (s.facing < -0.12) continue;
    const d = Math.hypot(s.x - x, s.y - y) - (hubs.has(i) ? 3 : 0);
    if (d < reach) { reach = d; best = i; }
  }
  return best;
}
function hover() {
  const note = under(pointer.x, pointer.y);
  canvas.classList.toggle("on", note >= 0);
  show(note);
}
canvas.addEventListener("pointerdown", (e) => {
  canvas.setPointerCapture(e.pointerId);
  drag = { x: e.clientX, y: e.clientY, far: 0, at: performance.now() };
  view.goal = null; view.vx = view.vy = 0;
});
canvas.addEventListener("pointermove", (e) => {
  if (!drag) {
    // A mouse that only trembles does not put away what the search has just found.
    if (pinned && pointer && Math.hypot(e.clientX - pointer.x, e.clientY - pointer.y) < 6) return;
    pointer = { x: e.clientX, y: e.clientY };
    pinned = false;
    return;
  }
  const dx = e.clientX - drag.x, dy = e.clientY - drag.y, now = performance.now(), dt = Math.max(8, now - drag.at) / 1000;
  drag.far += Math.hypot(dx, dy);
  if (drag.far < 5) return;
  canvas.classList.add("drag");
  const k = 0.0055 / Math.sqrt(view.zoom);
  view.yaw += dx * k; view.pitch = clamp(view.pitch + dy * k, -1.3, 1.3);
  view.vx = mix(view.vx, dx * k / dt, 0.4); view.vy = mix(view.vy, dy * k / dt, 0.4);
  Object.assign(drag, { x: e.clientX, y: e.clientY, at: now });
});
canvas.addEventListener("pointerup", (e) => {
  const click = drag && drag.far < 5;
  if (drag && performance.now() - drag.at > 80) view.vx = view.vy = 0;
  drag = null;
  canvas.classList.remove("drag");
  pointer = { x: e.clientX, y: e.clientY };
  if (!click) return;
  const note = under(pointer.x, pointer.y);
  if (note >= 0) open(note); else close();
});
canvas.addEventListener("pointercancel", () => { drag = null; canvas.classList.remove("drag"); });
canvas.addEventListener("pointerleave", () => { pointer = null; if (!pinned && !drag) show(-1); });
canvas.addEventListener("wheel", (e) => {
  e.preventDefault();
  view.zoom = clamp(view.zoom * Math.exp(-e.deltaY * 0.0012), 0.5, 4);
}, { passive: false });

/** Shows a note and turns to it, from the search, the recent list or a link. */
function go(note) {
  pinned = true;
  show(note);
  face(note);
}

if (gl) {
  resize();
  await start({ take, go, away() { pinned = false; show(-1); } });
  requestAnimationFrame(frame);
}

/** For checks from outside: where a note is, what shows, and the frame rate. */
window.brain = { seen: (id) => seen(graph.notes.findIndex((n) => n.id === id)), graph: () => graph, view, shown: () => graph.notes[shown]?.id, rate: () => rate };

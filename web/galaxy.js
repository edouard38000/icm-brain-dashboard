// Draws the notes as a galaxy: a globe, small orbits, a wide ring of stars and two belts of dust.
// Units: pixels of a window 1018 high. x is left to right, y is up, z comes towards us.

import { $, DAYS, clamp, close, dice, graph, mix, near, open, openFix, sessions, smooth, span, start, uses } from "./notes.js";
import { tools } from "./gl.js";

const canvas = $("brain");
const gl = canvas.getContext("webgl2", { antialias: false, alpha: false, powerPreference: "high-performance" });
if (!gl) $("trouble").textContent = "This browser has no WebGL 2, so the galaxy can't be drawn.";
const random = dice(20261223);
const bell = () => (random() + random() + random() - 1.5) / 1.5; // -1 to 1, mostly near 0
const TAU = Math.PI * 2;

// ------------------------------------------------------------------ settings, kept by the browser

const CHOICES = {
  order: [["use", "Use"], ["auto", "Groups"], ["links", "Links"], ["edited", "Edited"]],
  idle: [[0, "Off"], [1, "1 minute"], [2, "2 minutes"], [5, "5 minutes"], [10, "10 minutes"]],
  quality: [[2, "High"], [1.5, "Balanced"], [1, "Low"]],
};
const set = { order: "use", idle: 0, quality: 1.5, rings: false, names: true, keys: true, turning: true, clouds: true, settings: true };
try { Object.assign(set, JSON.parse(localStorage.getItem("galaxy") ?? "{}")); } catch { /* start from the defaults */ }
for (const field of document.querySelectorAll("[data-pick]")) {
  for (const [value, name] of CHOICES[field.dataset.pick]) {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = name;
    b.addEventListener("click", () => change(field.dataset.pick, value));
    b.value = value;
    field.append(b);
  }
}
for (const b of document.querySelectorAll("[data-flip]")) b.addEventListener("click", () => {
  if (b.dataset.flip === "settings" && innerWidth <= 1500) $("settings").classList.toggle("asked");
  else change(b.dataset.flip, !set[b.dataset.flip]);
});
function change(name, value) {
  set[name] = value;
  localStorage.setItem("galaxy", JSON.stringify(set));
  apply();
  if (name === "order") take(graph);
  if (name === "quality") resize();
}
function apply() {
  for (const b of document.querySelectorAll("[data-flip]")) b.setAttribute("aria-pressed", set[b.dataset.flip]);
  for (const f of document.querySelectorAll("[data-pick]")) for (const b of f.querySelectorAll("button")) b.setAttribute("aria-pressed", b.value === String(set[f.dataset.pick]));
  $("settings").hidden = !set.settings;
  $("keys").hidden = !set.keys;
}
apply();

// ------------------------------------------------------------------ drawing

const VIEW = `#version 300 es
precision highp float;
uniform mat3 turn; uniform vec4 lens; uniform float dpr;
const float FAR = 4200.;
// lens: scale x, scale y, shift y, pixels per unit
vec4 project(vec3 v) { float w = (FAR - v.z) / FAR; return vec4(v.x * lens.x, v.y * lens.y + lens.z * w, 0., w); }
`;
const { program, mesh } = gl ? tools(gl, VIEW) : {};

const starProgram = gl && program(`
layout(location=0) in vec3 place; layout(location=1) in vec3 tint_; layout(location=2) in vec2 look;
out vec3 tint; out float size, core;
void main() {
  gl_Position = project(turn * place);
  // look: radius of the bright middle, and how far its glow reaches
  float k = dpr * clamp(lens.w, .75, 1.7) / gl_Position.w;
  core = look.x * k;
  size = max(2., 2. * (look.x + look.y) * k);
  gl_PointSize = size;
  tint = tint_;
}`, `
in vec3 tint; in float size, core;
void main() {
  float d = length(gl_PointCoord - .5) * size, r = size * .5;
  float glow = r > core + 1.5 ? pow(max(0., 1. - d / r), 2.6) * .55 : 0.;
  float middle = smoothstep(core + .7, core - .5, d);
  float white = tint.b < .2 ? .08 : .45; // the golden ones stay golden
  color = vec4(mix(tint, vec3(1.), white * step(1.5, r - core)) * middle + tint * glow, 1.);
}`);

const lineProgram = gl && program(`
layout(location=0) in vec3 a; layout(location=1) in vec3 b; layout(location=2) in vec4 ca; layout(location=3) in vec4 cb;
layout(location=4) in vec2 along;
uniform vec2 screen; uniform float wide, grow, fade;
out vec4 tint;
void main() {
  vec4 p = project(turn * a), q = project(turn * mix(a, b, along.y > 1. ? grow : 1.));
  vec2 way = (q.xy / q.w - p.xy / p.w) * screen;
  vec2 off = normalize(vec2(-way.y, way.x) + 1e-6) * wide * dpr / screen;
  int i = gl_VertexID;
  gl_Position = i > 1 ? q : p;
  gl_Position.xy += off * (i % 2 == 0 ? 1. : -1.) * gl_Position.w;
  tint = i > 1 ? cb : ca;
  tint.a *= fade;
}`, `in vec4 tint; void main() { color = vec4(tint.rgb * tint.a, 1.); }`);

// The clouds stay where they are when the galaxy turns, so they are painted once per window size.
const cloudProgram = gl && program(`
out vec2 at;
uniform vec4 frame; // half width and half height of the window in units, middle y, unused
void main() {
  vec2 c = vec2(gl_VertexID % 2, gl_VertexID / 2) * 2. - 1.;
  gl_Position = vec4(c, 0., 1.);
  at = c * frame.xy + vec2(0., frame.z);
}`, `
in vec2 at;
float hash(vec2 p) { p = fract(p * vec2(123.34, 456.21)); p += dot(p, p + 45.32); return fract(p.x * p.y); }
float soft(vec2 p) {
  vec2 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6. - 15.) + 10.);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + 1.), f.x), f.y);
}
float cloud(vec2 p) { float s = 0., a = .5; for (int i = 0; i < 6; i++) { s += a * soft(p); p = mat2(1.6, 1.2, -1.2, 1.6) * p + 7.3; a *= .5; } return s; }
float blob(vec2 p, vec2 c, vec2 r) { p = (p - c) / r; return exp(-dot(p, p)); }
void main() {
  vec2 p = at / 120.;
  vec2 q = vec2(cloud(p + 3.1), cloud(p + vec2(8.2, 1.7))) - .48;
  vec2 at_ = at + q * 170.; // the same places with ragged edges
  float thick = cloud(p * 1.5 + 1.2 * q + 11.), fine = cloud(p * 3.4 + 2. * q + 5.);
  // A pale bank up and to the left, brown wisps up and to the right, a violet haze under both.
  float bank = blob(at_, vec2(-105, 95), vec2(95, 150)) + .5 * blob(at_, vec2(-15, 40), vec2(170, 110)) + .3 * blob(at_, vec2(-190, 20), vec2(120, 120));
  float brown = blob(at_, vec2(95, 125), vec2(95, 60)) + .8 * blob(at_, vec2(60, 215), vec2(100, 38)) + .5 * blob(at_, vec2(150, 180), vec2(120, 26)) + .4 * blob(at_, vec2(-20, 270), vec2(150, 40));
  float haze = blob(at, vec2(-10, 20), vec2(400, 250)), low = blob(at, vec2(0, -190), vec2(420, 150));
  float body = smoothstep(.24, .66, thick) * (.6 + .8 * fine);
  vec3 c = vec3(.056, .042, .100) * haze + vec3(.018, .013, .042) * low;
  c += vec3(.30, .275, .345) * bank * body;
  c += vec3(.42, .345, .26) * brown * smoothstep(.26, .62, thick) * (.5 + fine);
  c += vec3(.085, .072, .115) * haze * body * smoothstep(-120., 120., at.y);
  // Dark holes.
  vec2 near_ = at + q * 60.;
  float hole = blob(near_, vec2(-135, 135), vec2(17, 38)) + blob(near_, vec2(-150, 205), vec2(15, 12)) + .8 * blob(near_, vec2(35, 150), vec2(42, 17))
    + .8 * blob(near_, vec2(20, 225), vec2(60, 22)) + .7 * blob(near_, vec2(-70, 60), vec2(35, 20)) + smoothstep(.56, .70, cloud(p * 1.7 + 57.)) * .8 * smoothstep(-120., 20., at.y);
  c *= 1. - .85 * min(1., hole);
  c *= .9 + .2 * hash(at * 3.7);
  color = vec4(c, 1.);
}`);
const copyProgram = gl && program(`
out vec2 at;
void main() { vec2 c = vec2(gl_VertexID % 2, gl_VertexID / 2); at = c; gl_Position = vec4(c * 2. - 1., 0., 1.); }`,
  `in vec2 at; uniform sampler2D picture; void main() { color = texture(picture, at); }`);

const LINE = [3, 3, 4, 4, 2];
const dust = gl && mesh([3, 3, 2]), stars = gl && mesh([3, 3, 2]), tips = gl && mesh([3, 3, 2]);
const wires = gl && mesh(LINE, 1), faint = gl && mesh(LINE, 1), fan = gl && mesh(LINE, 1), comets = gl && mesh(LINE, 1);
const empty = gl && gl.createVertexArray();
const clouds = gl && { picture: gl.createTexture(), frame: gl.createFramebuffer() };

function paintClouds() {
  const w = Math.ceil(canvas.width / 2), h = Math.ceil(canvas.height / 2), unit = Math.min(high / 1018, wide / 1000);
  gl.bindTexture(gl.TEXTURE_2D, clouds.picture);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.bindFramebuffer(gl.FRAMEBUFFER, clouds.frame);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, clouds.picture, 0);
  gl.viewport(0, 0, w, h);
  gl.disable(gl.BLEND);
  gl.useProgram(cloudProgram.p);
  gl.uniform4f(cloudProgram.at.frame, wide / 2 / unit, high / 2 / unit, (middle - high / 2) / unit, 0);
  gl.bindVertexArray(empty);
  gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
}

const segment = (out, a, b, ca, cb = ca, grows = false) => out.push(...a, ...b, ...ca, ...cb, 0, grows ? 2 : 1);

const GLOBE = 32, ORBITS = [110, 156, 194], RING = 431, BELTS = [[312, 36, 4600], [530, 48, 3800]];
function makeSky() {
  const out = [];
  for (const [far, wide_, count] of BELTS) for (let i = 0; i < count; i++) {
    const a = random() * TAU, r = far + bell() * wide_, light = 0.16 + 0.75 * random() ** 2.4, warm = random();
    out.push(Math.cos(a) * r, bell() * 9, Math.sin(a) * r, light, light * mix(0.93, 1, warm), light * mix(0.62, 0.95, warm), 0.42 + 0.95 * random() ** 4, 0);
  }
  for (let i = 0; i < 700; i++) {
    const u = random() * 2 - 1, a = random() * TAU, r = 900 * Math.cbrt(random()), s = Math.sqrt(1 - u * u), light = 0.15 + 0.6 * random() ** 3;
    out.push(Math.cos(a) * s * r, u * r, Math.sin(a) * s * r, light * 0.92, light * 0.9, light, 0.4 + 0.5 * random() ** 2, 0);
  }
  dust.fill(new Float32Array(out));

  const lines = [], ball = [0.74, 0.73, 0.6, 0.36], on = (lat, lon) => [Math.cos(lat) * Math.cos(lon) * GLOBE, Math.sin(lat) * GLOBE, Math.cos(lat) * Math.sin(lon) * GLOBE];
  for (let m = 0; m < 16; m++) for (let i = 0; i < 24; i++) segment(lines, on(-Math.PI / 2 + i * Math.PI / 24, m * TAU / 16), on(-Math.PI / 2 + (i + 1) * Math.PI / 24, m * TAU / 16), ball);
  for (let l = 1; l < 9; l++) for (let i = 0; i < 40; i++) segment(lines, on(-Math.PI / 2 + l * Math.PI / 9, i * TAU / 40), on(-Math.PI / 2 + l * Math.PI / 9, (i + 1) * TAU / 40), ball);
  for (const r of ORBITS) for (let i = 0; i < 90; i++) {
    const at = (k) => [Math.cos(k * TAU / 90) * r, 0, Math.sin(k * TAU / 90) * r];
    segment(lines, at(i), at(i + 1), [0.55, 0.5, 0.75, 0.16]);
  }
  wires.fill(new Float32Array(lines));
}

// ------------------------------------------------------------------ the notes

let spots = [];      // for each note, its place
let hubs = new Set();
let ranked = [];     // the notes, most used first
let ghosts = [];     // files that sessions asked for and that are not there: a place and the repair
let rings = [];      // a name and a place for each group
let shown = -1, shownAt = 0;

/** The same number between 0 and 1 for the same text, so a note stays near its place when others come and go. */
function luck(text) {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  h = Math.imul(h ^ (h >>> 15), 2246822507);
  return ((h ^ (h >>> 13)) >>> 0) / 4294967296;
}

const outer = (orbit) => orbit === (set.order === "use" ? 4 : 3);
/** Which orbit each note is on: 0 to 2 are the small ones, the last is the ring. By use there is one more, inside the ring. */
function groupsOnOrbits() {
  const { notes } = graph, all = notes.map((_, i) => i);
  if (set.order === "auto") {
    // In their order, from the inside out. A group too big for what is left goes on the ring, and
    // so does the last one: without it the ring would be empty.
    const orbits = [[], [], [], []], room = [12, 20, 28];
    let from = 0;
    graph.groups.forEach((name, k) => {
      const members = all.filter((i) => notes[i].group === name);
      const fits = room.findIndex((left, o) => o >= from && members.length <= left);
      const last = k > 0 && k === graph.groups.length - 1 && !orbits[3].length;
      if (fits < 0 || last) { orbits[3].push([name, members]); return; }
      from = fits;
      room[fits] -= members.length;
      orbits[fits].push([name, members]);
    });
    return orbits;
  }
  if (set.order === "use") {
    const used = ranked.filter((i) => uses(notes[i])), idle = ranked.filter((i) => !uses(notes[i]));
    return [["Most used", used.slice(0, 12)], ["Next", used.slice(12, 32)], ["After that", used.slice(32, 60)], ["Used", used.slice(60)], ["Not used in " + DAYS[span] + " days", idle]].map((g) => (g[1].length ? [g] : []));
  }
  const sorted = set.order === "links" ? [...all].sort((a, b) => notes[b].links - notes[a].links) : [...all].sort((a, b) => notes[b].changed - notes[a].changed);
  const names = set.order === "links" ? ["Most linked", "Next", "After that", "The rest"] : ["Last edited", "Before that", "Earlier", "Older"];
  return [[0, 12], [12, 32], [32, 60], [60]].map(([a, b], k) => [[names[k], sorted.slice(a, b)]]).filter(([[, members]]) => members.length);
}

/** A colour for each group, far from the red of what needs care and the gold of the most used. */
function hue(group) {
  // Spread over the wheel for the number there is, and neighbours in the list far from each other.
  const all = graph.groups.length, k = graph.groups.indexOf(group);
  const h = 75 + 235 * (k % 2 ? Math.ceil(all / 2) + (k - 1) / 2 : k / 2) / all;
  return [0, 8, 4].map((n) => { const k = (n + h / 30) % 12; return 0.66 - 0.3 * Math.max(-1, Math.min(k - 3, 9 - k, 1)); });
}

function place() {
  const { notes } = graph;
  spots = new Array(notes.length);
  rings = [];
  groupsOnOrbits().forEach((groups, orbit) => {
    const total = groups.reduce((n, [, members]) => n + members.length, 0);
    let from = orbit * 1.9 + 0.4;
    for (const [name, members] of groups) {
      const ring = outer(orbit), wide_ = orbit > 2, far = ring ? RING : wide_ ? BELTS[0][0] : ORBITS[orbit];
      const arc = TAU * members.length / total, gap = groups.length > 1 ? Math.min(0.05, arc / 6) : 0;
      // Notes of one folder stay side by side.
      const row = [...members].sort((a, b) => (notes[a].id < notes[b].id ? -1 : 1));
      row.forEach((i, k) => {
        const { id } = notes[i], r1 = luck(id), r2 = luck("r" + id), r3 = luck("y" + id);
        const a = from + gap + (arc - 2 * gap) * (k + (wide_ ? r1 * 2.6 - 0.8 : 0.15 + r1 * 0.7)) / row.length;
        const r = far + (wide_ ? (r2 + r3 - 1) * 34 : (r2 - 0.5) * 8);
        spots[i] = [Math.cos(a) * r, wide_ ? (r3 - 0.5) * 12 : 0, Math.sin(a) * r];
      });
      const middle_ = from + arc / 2, r = far + (wide_ ? 44 : 10);
      rings.push({ group: name, name: name + "  " + members.length, p: [Math.cos(middle_) * r, 0, Math.sin(middle_) * r] });
      from += arc;
    }
  });
  ghosts = graph.fix.flatMap((fix, k) => {
    if (fix.kind !== "missing") return [];
    const a = luck(fix.title) * TAU;
    return [{ fix: k, p: [Math.cos(a) * (RING + 26), 0, Math.sin(a) * (RING + 26)] }];
  });
}

function take(before) {
  const pinnedId = before.notes[shown]?.id;
  const { notes, links } = graph;
  ranked = notes.map((_, i) => i).sort((a, b) => uses(notes[b]) - uses(notes[a]) || notes[b].links - notes[a].links);
  hubs = new Set(ranked.slice(0, Math.max(2, Math.round(notes.length / 90))));
  place();
  comet.length = 0;

  const out = [];
  for (const [a, b] of links) {
    const strong = hubs.has(a) || hubs.has(b), from = hubs.has(b) ? b : a, to = from === a ? b : a;
    segment(out, spots[from], spots[to], [0.66, 0.6, 0.8, strong ? 0.055 : 0.02], [0.5, 0.46, 0.8, 0.02]);
  }
  faint.fill(new Float32Array(out));
  show(notes.findIndex((n) => n.id === pinnedId), true);

  $("labels").querySelectorAll(".ring").forEach((el) => el.remove());
  for (const r of rings) {
    r.el = document.createElement("div");
    r.el.className = "ring";
    r.el.textContent = r.name;
    if (set.order === "auto") r.el.style.color = `rgb(${hue(r.group).map((v) => Math.round(v * 255)).join()})`;
    $("labels").append(r.el);
  }
  count();
}

function count() {
  const { notes, links } = graph, midnight = new Date().setHours(0, 0, 0, 0) / 1000;
  const since = (t) => notes.filter((n) => n.changed >= t).length;
  $("g-name").textContent = title();
  $("n-links").textContent = links.length;
  $("n-alone").textContent = notes.filter((n) => !n.links).length;
  $("g-count").textContent = notes.length + " notes · " + new Set(rings.map((r) => Math.round(Math.hypot(...r.p)))).size + " orbits";
  const days = Array.from({ length: 14 }, (_, i) => midnight - (13 - i) * 86400).map((t, i, all) => since(t) - (i < 13 ? since(all[i + 1]) : 0));
  const top = Math.max(1, ...days), at = days.map((n, i) => [i * 226 / 13 + 2, 40 - n / top * 34]);
  $("n-fortnight").textContent = since(midnight - 13 * 86400);
  $("activity").firstElementChild.setAttribute("points", at.map((p) => p.map((v) => v.toFixed(1)).join()).join(" "));
  $("activity").lastElementChild.setAttribute("cx", at[13][0]);
  $("activity").lastElementChild.setAttribute("cy", at[13][1]);
}

/** What the globe is called: the workspace, or how many there are. */
const title = () => (graph.workspaces.length === 1 ? graph.workspaces[0] : graph.workspaces.length + " folders");
const edited = (then) => {
  const m = Math.max(0, Math.floor((Date.now() / 1000 - then) / 60)), day = new Date(then * 1000);
  if (m < 60) return m + " min ago";
  const today = day.toDateString() === new Date().toDateString();
  return today ? "today " + day.toTimeString().slice(0, 5) : day.toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });
};

/** Fans out the links of a note and shows its box; -1 puts them away, -2 is the globe. */
function show(note, again = false) {
  if (note === shown && !again) return;
  if (!again) shownAt = performance.now();
  shown = note;
  const tip = $("tip"), [name, facts, words] = tip.children, out = [];
  tip.hidden = note === -1;
  words.hidden = true;
  if (note === -2) {
    name.textContent = title();
    facts.textContent = graph.notes.length + " notes" + (graph.main === null ? "" : " · click to read " + graph.notes[graph.main].label);
  } else if (note < -2) {
    const fix = graph.fix[ghosts[-3 - note].fix];
    name.textContent = "Not there: " + fix.title;
    facts.textContent = fix.why;
  } else if (note >= 0) {
    const { id, label, group, links, changed, care } = graph.notes[note], thin = clamp(90 / (links || 1), 0.45, 1);
    name.textContent = label;
    facts.textContent = group + " · " + sessions(uses(graph.notes[note])) + " · edited " + edited(changed) + (care.length ? " · " + care[0] : "");
    for (const mate of near[note]) segment(out, spots[note], spots[mate], [1, 0.97, 0.72, 0.8 * thin], [0.86, 0.83, 0.66, 0.42 * thin], true);
    setTimeout(() => { if (shown === note && graph.notes[note]?.id === id) firstWords(note, id, words); }, 700);
  }
  fan.fill(new Float32Array(out));
  paintNotes();
}

const read = new Map();
/** After a short stay the box also holds the first words of the page. */
async function firstWords(note, id, el) {
  const key = id + graph.notes[note].changed;
  if (!read.has(key)) {
    const answer = await fetch("/api/page/" + note).catch(() => null);
    if (!answer?.ok) return;
    const page = new DOMParser().parseFromString(await answer.text(), "text/html");
    const text = [...page.querySelectorAll("p, li")].map((p) => p.textContent.trim()).find((t) => t.length > 24) ?? "";
    read.set(key, text.length > 200 ? text.slice(0, 200).replace(/\s+\S*$/, "") + "…" : text);
  }
  if (shown !== note || !read.get(key)) return;
  el.textContent = read.get(key);
  el.hidden = false;
}

/** Broken links, duplicates and missing files. */
const CARE = [1, 0.2, 0.16];
function paintNotes() {
  const { notes } = graph, mates = new Set(shown >= 0 ? near[shown] : []), out = [];
  const small = clamp(Math.sqrt(420 / Math.max(1, notes.length)), 0.7, 1);
  const colors = new Map(set.order === "auto" ? graph.groups.map((g) => [g, hue(g)]) : []);
  notes.forEach((n, i) => {
    const own = colors.get(n.group), inner = Math.hypot(...spots[i]) < 250, idle = !uses(n), lit = i === shown, hub = hubs.has(i);
    const [color, core, glow] = lit ? [[1, 1, 0.9], 4.5, 13] : n.care.length ? [CARE, 2.6, 10] : hub ? [[1, 0.6, 0.08], 2.7, 10]
      : own ? [idle ? own.map((v) => v * 0.55) : own, inner ? 1.9 : 2 * small, inner ? 6 : 7 * small]
      : inner ? [[0.8, 0.8, 0.9], 1.9, 6] : idle ? [[0.36, 0.31, 0.7], 1.7 * small, 5 * small] : [[0.5, 0.43, 0.98], 2 * small, 7 * small];
    out.push(...spots[i], ...(mates.has(i) && !hub ? color.map((v) => Math.min(1, v * 1.35)) : color), core, glow);
  });
  for (const g of ghosts) out.push(...g.p, ...CARE, 3.4, 14);
  stars.fill(new Float32Array(out));
}

/** Now and then a comet runs along a link. */
const comet = [];
let nextComet = 0;
function moveComets(now, dt) {
  const { links } = graph, out = [], heads = [];
  if (links.length && now > nextComet && comet.length < 4) {
    nextComet = now + 350 + Math.random() * 700;
    const some = Array.from({ length: 5 }, () => links[Math.floor(Math.random() * links.length)]);
    const span = ([a, b]) => Math.hypot(...spots[a].map((v, k) => v - spots[b][k]));
    const [a, b] = some.reduce((x, y) => (span(y) > span(x) ? y : x)), back = Math.random() < 0.5;
    comet.push({ a: back ? b : a, b: back ? a : b, t: 0, lift: 60 + Math.random() * 70 });
  }
  for (let i = comet.length - 1; i >= 0; i--) {
    const c = comet[i], a = spots[c.a], b = spots[c.b];
    c.t += dt * 0.75;
    if (c.t > 1.4) { comet.splice(i, 1); continue; }
    const at = (t) => a.map((v, k) => mix(v, b[k], t) + (k === 1 ? 4 * t * (1 - t) * c.lift : 0));
    const to = Math.min(1, c.t), from = clamp(c.t - 0.4, 0, 1), light = (t) => [1, 0.98, 0.84, 0.85 * clamp((t - (c.t - 0.4)) / 0.4, 0, 1)];
    for (let k = 0; k < 14; k++) segment(out, at(mix(from, to, k / 14)), at(mix(from, to, (k + 1) / 14)), light(mix(from, to, k / 14)), light(mix(from, to, (k + 1) / 14)));
    if (c.t < 1) heads.push(...at(to), 1, 1, 0.9, 1.5, 4);
  }
  comets.fill(new Float32Array(out), gl.DYNAMIC_DRAW);
  tips.fill(new Float32Array(heads), gl.DYNAMIC_DRAW);
}

// ------------------------------------------------------------------ the view

// ?yaw=20&pitch=34&zoom=1 (degrees) holds the galaxy still at that angle.
const asked = new URLSearchParams(location.search);
const number = (name, other) => (asked.has(name) ? Number(asked.get(name)) : other);
const still = asked.has("yaw");
const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
const SPOTS = [0.59, 1.5, 0.12]; // from above at 34 degrees, from the top, from the edge
const view = { yaw: number("yaw", 0) * Math.PI / 180, pitch: number("pitch", 34) * Math.PI / 180, zoom: number("zoom", 1), vx: 0, vy: 0, goal: null };
let wide = 0, high = 0, dpr = 1, scale = 1, middle = 0, aside = 0, turn = new Float32Array(9);

function resize() {
  dpr = Math.min(set.quality, devicePixelRatio || 1);
  wide = innerWidth; high = innerHeight;
  canvas.width = Math.round(wide * dpr);
  canvas.height = Math.round(high * dpr);
  middle = high * 0.505;
  paintClouds();
}
addEventListener("resize", () => { if (gl) resize(); });

function aim() {
  const [cy, sy, cp, sp] = [view.yaw, view.pitch].flatMap((a) => [Math.cos(a), Math.sin(a)]);
  const rows = [[cy, 0, sy], [sp * sy, cp, -sp * cy], [-cp * sy, sp, cp * cy]];
  for (let c = 0; c < 3; c++) for (let r = 0; r < 3; r++) turn[c * 3 + r] = rows[r][c];
  scale = Math.min(high / 1018, wide / 1000) * view.zoom;
}
const FAR = 4200;
function seen(p) {
  const v = [0, 1, 2].map((r) => turn[r] * p[0] + turn[3 + r] * p[1] + turn[6 + r] * p[2]), w = (FAR - v[2]) / FAR;
  return { x: wide / 2 - aside + v[0] * scale / w, y: middle - v[1] * scale / w };
}

let last = 0, rate = 60, pinned = false, lastHand = performance.now(), tour = -1, tourAt = 0;
function frame(now) {
  requestAnimationFrame(frame);
  const dt = Math.min(0.05, (now - last) / 1000);
  rate = mix(rate, 1000 / Math.max(1, now - last), 0.05);
  last = now;
  if (!still) {
    if (view.goal) {
      const k = calm ? 1 : 1 - Math.exp(-dt * 4), g = view.goal;
      for (const part of ["yaw", "pitch", "zoom"]) view[part] += (g[part] - view[part]) * k;
      if (Math.abs(g.yaw - view.yaw) + Math.abs(g.pitch - view.pitch) + Math.abs(g.zoom - view.zoom) < 0.004) view.goal = null;
    } else if (!drag) {
      const slow = Math.exp(-dt * 3);
      view.yaw += view.vx * dt; view.pitch = clamp(view.pitch + view.vy * dt, 0.03, 1.54);
      view.vx *= slow; view.vy *= slow;
      if (shown === -1 && set.turning && !calm) view.yaw += 0.03 * dt; // 1.7 degrees a second
    }
  }
  if (tour >= 0 && now > tourAt) {
    tourAt = now + 6000;
    go(ranked[tour++ % Math.min(24, ranked.length)]);
  } else if (tour < 0 && set.idle && now - lastHand > set.idle * 60000 && $("reader").hidden) startTour();
  const push = $("reader").hidden || wide < 1000 ? 0 : 280;
  aside = calm ? push : mix(aside, push, 1 - Math.exp(-dt * 7));
  aim();
  if (!drag && !pinned && pointer) hover();
  if (!calm) moveComets(now, dt);

  gl.viewport(0, 0, canvas.width, canvas.height);
  gl.clearColor(0.003, 0.003, 0.01, 1);
  gl.clear(gl.COLOR_BUFFER_BIT);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE);
  gl.viewport(Math.round(-aside * dpr), 0, canvas.width, canvas.height);
  if (set.clouds) {
    gl.useProgram(copyProgram.p);
    gl.bindTexture(gl.TEXTURE_2D, clouds.picture);
    gl.bindVertexArray(empty);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }
  const use = ({ p, at }) => {
    gl.useProgram(p);
    gl.uniformMatrix3fv(at.turn, false, turn);
    gl.uniform4f(at.lens, scale * 2 / wide, scale * 2 / high, 1 - middle * 2 / high, scale);
    gl.uniform1f(at.dpr, dpr);
    return at;
  };
  const points = (m) => { gl.bindVertexArray(m.vao); gl.drawArrays(gl.POINTS, 0, m.count); };
  use(starProgram);
  points(dust);
  const at = use(lineProgram);
  gl.uniform2f(at.screen, canvas.width, canvas.height);
  const lines = (m, width, grow, fade) => {
    if (!m.count) return;
    gl.uniform1f(at.wide, width); gl.uniform1f(at.grow, grow); gl.uniform1f(at.fade, fade);
    gl.bindVertexArray(m.vao);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, m.count);
  };
  lines(faint, 0.8, 1, shown >= 0 ? 0.4 : 1);
  lines(wires, 0.9, 1, 1);
  lines(comets, 1.8, 1, 1);
  lines(fan, 1, calm ? 1 : smooth(0, 1, (now - shownAt) / 260), 1);
  use(starProgram);
  points(stars);
  points(tips);
  words();
}

const tags = Array.from({ length: 21 }, () => {
  const el = document.createElement("div");
  el.className = "near";
  $("labels").append(el);
  return el;
});
function words() {
  const move = (el, x, y) => { el.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`; };
  const home = seen([0, 0, 0]);
  move($("globe"), home.x, home.y + (GLOBE + 8) * scale);
  if (shown !== -1) {
    const s = shown === -2 ? home : seen(shown < -2 ? ghosts[-3 - shown].p : spots[shown]), tip = $("tip");
    move(tip, s.x, s.y);
    tip.classList.toggle("left", s.x > wide - 330 - (aside > 1 ? 560 : 0));
    tip.classList.toggle("up", s.y > high - 190);
  }
  const on = set.rings || set.order === "auto", above = [];
  for (const r of rings) r.el.hidden = !on;
  for (const { el, s, left } of on ? rings.map((r) => ({ el: r.el, s: seen(r.p) })).map((r) => ({ ...r, left: r.s.x < home.x })).sort((a, b) => a.s.y - b.s.y) : []) {
    // Two names at the same place: the lower one goes under the other.
    const width = el.textContent.length * 8, from = left ? s.x - width : s.x;
    let { y } = s;
    for (const a of above) if (from < a.to && a.from < from + width) y = Math.max(y, a.y + 14);
    above.push({ from, to: from + width, y });
    move(el, s.x, y);
    el.style.transform += ` translate(${left ? "-100%" : "0"}, -50%)`;
  }
  // Names of the most used notes, and of those around the mouse, brighter the closer they are.
  const middle_ = set.names && set.order === "use"
    ? ranked.slice(0, 12).filter((i) => i !== shown && uses(graph.notes[i])).map((i) => ({ i, s: seen(spots[i]), d: 30, left: seen(spots[i]).x < home.x })) : [];
  let close_ = [];
  if (set.names && pointer && !drag) {
    close_ = spots.map((p, i) => { const s = seen(p); return { i, s, d: Math.hypot(s.x - pointer.x, s.y - pointer.y) }; })
      .filter(({ i, d }) => d < 130 && i !== shown).sort((a, b) => a.d - b.d);
  }
  const rows = [], title_ = home.y + (GLOBE + 8) * scale;
  for (const c of [...middle_, ...close_]) {
    if (rows.length === tags.length) break;
    // Not over the name under the globe.
    const width = graph.notes[c.i].label.length * 7 + 9, from = c.left ? c.s.x - width : c.s.x;
    if (c.s.y > title_ - 8 && c.s.y < title_ + 40 && from < home.x + 65 && from + width > home.x - 65) continue;
    if (!rows.some((r) => Math.abs(r.s.y - c.s.y) < 11 && Math.abs(r.s.x - c.s.x) < 170)) rows.push(c);
  }
  tags.forEach((el, k) => {
    const c = rows[k];
    el.hidden = !c;
    if (!c) return;
    const name = graph.notes[c.i].label;
    if (el.textContent !== name) el.textContent = name;
    el.style.opacity = (1 - c.d / 150).toFixed(2);
    move(el, c.s.x + (c.left ? -9 : 9), c.s.y - 6);
    if (c.left) el.style.transform += " translateX(-100%)"; // away from the globe
  });
}

// ------------------------------------------------------------------ hands

let drag = null, pointer = null;
function under(x, y) {
  let best = -1, reach = 12;
  spots.forEach((p, i) => {
    const s = seen(p), d = Math.hypot(s.x - x, s.y - y) - (hubs.has(i) ? 4 : 0);
    if (d < reach) { reach = d; best = i; }
  });
  ghosts.forEach((g, k) => { const s = seen(g.p), d = Math.hypot(s.x - x, s.y - y); if (d < reach) { reach = d; best = -3 - k; } });
  if (best === -1) { const s = seen([0, 0, 0]); if (Math.hypot(s.x - x, s.y - y) < GLOBE * scale) best = -2; }
  return best;
}
function hover() {
  const note = under(pointer.x, pointer.y);
  canvas.classList.toggle("on", note !== -1);
  show(note);
}
function away() { pinned = false; tour = -1; $("b-tour").removeAttribute("aria-pressed"); show(-1); }
function startTour() { if (!ranked.length) return; tour = 0; tourAt = 0; $("b-tour").setAttribute("aria-pressed", true); }
const flipTour = () => (tour < 0 ? startTour() : away());
let spot = 0;
function nextSpot() {
  spot = (spot + 1) % SPOTS.length;
  view.goal = { yaw: view.yaw, pitch: SPOTS[spot], zoom: 1 };
}
$("b-tour").addEventListener("click", flipTour);
$("b-view").addEventListener("click", nextSpot);
addEventListener("keydown", (e) => {
  lastHand = performance.now();
  if (document.activeElement === $("query") || e.metaKey || e.ctrlKey || e.altKey) return;
  if (e.key === "o") nextSpot();
  if (e.key === "a") flipTour();
});
addEventListener("pointermove", () => { lastHand = performance.now(); });

canvas.addEventListener("pointerdown", (e) => {
  canvas.setPointerCapture(e.pointerId);
  drag = { x: e.clientX, y: e.clientY, far: 0, at: performance.now() };
  if (tour >= 0) away();
  view.goal = null; view.vx = view.vy = 0;
});
canvas.addEventListener("pointermove", (e) => {
  if (!drag) {
    // A mouse that only trembles does not put away what the search has just found.
    if (pinned && pointer && Math.hypot(e.clientX - pointer.x, e.clientY - pointer.y) < 6) return;
    pointer = { x: e.clientX, y: e.clientY };
    if (tour < 0) pinned = false;
    return;
  }
  const dx = e.clientX - drag.x, dy = e.clientY - drag.y, now = performance.now(), dt = Math.max(8, now - drag.at) / 1000;
  drag.far += Math.hypot(dx, dy);
  if (drag.far < 5) return;
  canvas.classList.add("drag");
  const k = 0.0045 / Math.sqrt(view.zoom);
  view.yaw += dx * k; view.pitch = clamp(view.pitch + dy * k, 0.03, 1.54);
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
  const note = under(pointer.x, pointer.y), home = graph.main;
  if (note >= 0) open(note); else if (note < -2) openFix(ghosts[-3 - note].fix); else if (note === -2 && home !== null) open(home); else close();
});
canvas.addEventListener("pointercancel", () => { drag = null; canvas.classList.remove("drag"); });
canvas.addEventListener("pointerleave", () => { pointer = null; if (!pinned && !drag) show(-1); });
canvas.addEventListener("wheel", (e) => {
  e.preventDefault();
  view.goal = null;
  view.zoom = clamp(view.zoom * Math.exp(-e.deltaY * 0.0012), 0.5, 5);
}, { passive: false });

/** Shows a note and brings it to the front, from the search, a list, a link or the tour. */
function go(note) {
  pinned = true;
  show(note);
  const [x, , z] = spots[note], yaw = Math.atan2(-x, z) + 0.5;
  view.goal = { yaw: yaw + Math.round((view.yaw - yaw) / TAU) * TAU, pitch: clamp(view.pitch, 0.4, 0.9), zoom: Math.hypot(x, z) < 250 ? 1.7 : 1.15 };
  view.vx = view.vy = 0;
}

if (gl) {
  resize();
  makeSky();
  const tick = () => { $("clock").textContent = new Date().toTimeString().slice(0, 8); };
  tick();
  setInterval(tick, 1000);
  await start({ take, go, away });
  requestAnimationFrame(frame);
}

/** For checks from outside: where a note is, what shows, and the frame rate. */
window.brain = { seen: (id) => seen(spots[graph.notes.findIndex((n) => n.id === id)]), graph: () => graph, view, shown: () => (shown === -2 ? "globe" : graph.notes[shown]?.id), rate: () => rate };

// What the pages share: the notes, the search, the lists, the page reader and the refresh.

export const $ = (id) => document.getElementById(id);
export const mix = (a, b, t) => a + (b - a) * t;
export const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
export const smooth = (lo, hi, v) => { const t = clamp((v - lo) / (hi - lo), 0, 1); return t * t * (3 - 2 * t); };
/** Random numbers that come out the same on every visit. */
export const dice = (seed) => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};

export let graph = { version: "", workspaces: [], main: null, groups: [], notes: [], links: [], left_out: {}, fix: [], counted: false };
export let near = []; // for each note, the notes it is linked with
/** The span that counts, as a place in [7, 30, 90] days. The browser keeps it. */
export let span = Number(localStorage.getItem("span") ?? 1);
export const DAYS = [7, 30, 90];
/** The sessions that used a note in the span. */
export const uses = (n) => n.used.any[span];
export const sessions = (n) => n + (n === 1 ? " session" : " sessions");
/** The page's own part: take(before) after a change, go(note), away(). */
let view;

// ------------------------------------------------------------------ search

let hits = [], picked = 0, asking = 0;
/** The server looks through the text of every page. */
async function search() {
  const query = $("query").value.trim(), turn = ++asking;
  if (!query) { $("hits").hidden = true; return; }
  const answer = await fetch("/api/search?q=" + encodeURIComponent(query)).then((a) => a.json()).catch(() => []);
  if (turn !== asking) return; // a later question is already on its way
  const { notes } = graph;
  hits = answer.map((h) => h.note).filter((i) => notes[i]);
  $("hits").hidden = document.activeElement !== $("query");
  picked = 0;
  $("hits").replaceChildren(...hits.map((i, k) => {
    const li = document.createElement("li"), line = document.createElement("small"), count = document.createElement("em");
    line.textContent = answer[k].line || notes[i].id;
    count.textContent = uses(notes[i]);
    li.title = notes[i].id;
    li.append(count, notes[i].label, line);
    li.addEventListener("pointerdown", (e) => { e.preventDefault(); found(i); });
    return li;
  }));
  if (!hits.length) {
    const li = document.createElement("li");
    li.className = "none";
    li.textContent = "No note has those words";
    $("hits").append(li);
  }
  mark();
}
const mark = () => [...$("hits").children].forEach((li, i) => li.setAttribute("aria-selected", i === picked && hits.length > 0));
function found(note) {
  $("hits").hidden = true;
  $("query").value = graph.notes[note].label;
  $("query").blur();
  open(note);
}
$("query").addEventListener("input", search);
$("query").addEventListener("focus", () => { $("query").select(); });
$("query").addEventListener("blur", () => { $("hits").hidden = true; });
$("query").addEventListener("keydown", (e) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (step && hits.length) { e.preventDefault(); picked = (picked + step + hits.length) % hits.length; mark(); }
});
$("search").addEventListener("submit", (e) => { e.preventDefault(); if (!$("hits").hidden && hits.length) found(hits[picked]); });
addEventListener("keydown", (e) => {
  if (e.key === "/" && document.activeElement !== $("query")) { e.preventDefault(); $("query").focus(); }
  if (e.key !== "Escape") return;
  if (document.activeElement === $("query")) { $("query").value = ""; $("query").blur(); } else if (!$("reader").hidden) close();
  view.away();
});

/** Fills a list of rows with a name and a number; pointing at one turns the view to its note. */
const filled = new Map();
function rows(list, items) {
  const key = JSON.stringify(items);
  if (!list || key === filled.get(list)) return; // leave the row under the pointer alone
  filled.set(list, key);
  list.replaceChildren(...items.map(({ name, value, title, note, fix }) => {
    const li = document.createElement("li"), button = document.createElement("button");
    const left = document.createElement("span"), right = document.createElement("time");
    button.type = "button";
    button.title = title;
    left.textContent = name;
    right.textContent = value;
    button.append(left, right);
    if (note !== undefined) {
      button.addEventListener("pointerenter", () => view.go(note));
      button.addEventListener("focus", () => view.go(note));
    }
    button.addEventListener("click", () => (fix === undefined ? open(note) : openFix(fix)));
    li.append(button);
    return li;
  }));
}
const KINDS = { missing: "Missing", link: "Broken link", twin: "Duplicate" };
/** The end of a path says enough in a narrow row. */
const brief = (title) => (title.startsWith("~/") ? title.split("/").slice(-2).join("/") : title);
function lists() {
  const { notes, fix, counted } = graph;
  const top = notes.map((_, i) => i).filter((i) => uses(notes[i])).sort((a, b) => uses(notes[b]) - uses(notes[a])).slice(0, 5);
  rows($("most"), top.map((i) => ({ name: notes[i].label, value: uses(notes[i]), title: notes[i].id, note: i })));
  rows($("fix"), fix.map((f, k) => ({ name: KINDS[f.kind] + ": " + brief(f.title), value: f.sessions, title: f.title + "\n" + f.why, note: f.notes[0], fix: k })));
  const used = notes.filter(uses).length, say = (id, text) => { if ($(id)) $(id).textContent = text; };
  say("n-notes", notes.length);
  say("n-used", counted ? used : "counting…");
  say("n-unused", counted ? notes.length - used : "counting…");
  say("n-care", notes.filter((n) => n.care.length).length);
  for (const b of document.querySelectorAll("[data-span]")) b.setAttribute("aria-pressed", Number(b.dataset.span) === span);
}
for (const b of document.querySelectorAll("[data-span]")) b.addEventListener("click", () => {
  span = Number(b.dataset.span);
  localStorage.setItem("span", span);
  view.take(graph);
  lists();
  if (reading && reading !== "fix") visits(graph.notes.findIndex((n) => n.id === reading));
});

// ------------------------------------------------------------------ a page, opened

let reading = "";
const DID = { read: "read", edit: "edited", skill: "loaded" };
/** Lists the sessions that used the note in the span, the latest first. */
async function visits(note) {
  const { id, care, used } = graph.notes[note];
  $("r-care").replaceChildren(...care.map((line) => Object.assign(document.createElement("li"), { textContent: line })));
  $("r-uses").textContent = !graph.counted ? "Still counting the sessions" : (uses(graph.notes[note]) ? "Used by " + sessions(uses(graph.notes[note])) : "No session used it") + " in " + DAYS[span] + " days"
    + (used.auto[span] ? ", given at the start of " + used.auto[span] : "");
  const all = await fetch("/api/visits/" + note).then((a) => a.json()).catch(() => []);
  if (reading !== id) return;
  const since = Date.now() / 1000 - DAYS[span] * 86400;
  $("r-visits").replaceChildren(...all.filter((v) => v.at > since).map((v) => {
    const li = document.createElement("li"), when = document.createElement("time"), did = document.createElement("small");
    when.textContent = new Date(v.at * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
    did.textContent = v.kinds.map((k) => DID[k]).join(", ");
    li.title = v.session;
    li.append(when, v.title || "Session " + v.session.slice(0, 8), did);
    return li;
  }));
}

/** Opens a repair: what is wrong, how we know, the pages, and what to ask Claude. */
export function openFix(k) {
  const f = graph.fix[k];
  reading = "fix";
  if (f.notes.length) view.go(f.notes[0]);
  $("reader").hidden = false;
  $("reader").scrollTop = 0;
  $("reader").classList.add("fixing");
  $("r-group").textContent = KINDS[f.kind];
  $("r-title").textContent = f.title;
  $("r-path").textContent = f.why + (f.kind === "twin" ? "." : ". " + sessions(f.sessions) + " in 30 days.");
  const list = document.createElement("ul"), code = document.createElement("pre"), copy = document.createElement("button");
  for (const i of f.notes) {
    const li = document.createElement("li"), a = document.createElement("a"), path = document.createElement("small");
    a.href = "#note/" + i;
    a.textContent = graph.notes[i].label;
    path.textContent = "  " + graph.notes[i].id;
    li.append(a, path);
    list.append(li);
  }
  code.textContent = f.ask;
  copy.type = "button";
  copy.textContent = "Copy for Claude";
  copy.addEventListener("click", async () => {
    await navigator.clipboard.writeText(f.ask).then(() => { copy.textContent = "Copied"; }, () => { copy.textContent = "Select the text to copy it"; });
  });
  $("r-body").replaceChildren(list, copy, code);
}
export async function open(note) {
  const { id, label, group } = graph.notes[note];
  reading = id;
  view.go(note);
  $("reader").hidden = false;
  $("reader").scrollTop = 0;
  $("reader").classList.remove("fixing");
  visits(note);
  $("r-group").textContent = group;
  $("r-title").textContent = label;
  $("r-path").textContent = id;
  $("r-count").textContent = near[note].length + (near[note].length === 1 ? " link" : " links");
  $("r-links").replaceChildren(...[...near[note]].sort((a, b) => graph.notes[b].links - graph.notes[a].links).map((mate) => {
    const li = document.createElement("li"), a = document.createElement("a"), kind = document.createElement("small");
    a.href = "#note/" + mate;
    a.textContent = graph.notes[mate].label;
    kind.textContent = "  " + graph.notes[mate].group;
    li.append(a, kind);
    return li;
  }));
  $("r-body").textContent = "";
  const answer = await fetch("/api/page/" + note).catch(() => null);
  if (reading !== id) return;
  // The server has already turned raw HTML into text and dropped every unsafe address.
  if (answer?.ok) $("r-body").innerHTML = await answer.text();
  else $("r-body").textContent = "This page can't be read any more. It may have been moved or deleted.";
}
export function close() {
  reading = "";
  $("reader").hidden = true;
}
$("r-close").addEventListener("click", close);
$("r-open").addEventListener("click", async () => {
  const note = graph.notes.findIndex((n) => n.id === reading);
  const answer = await fetch("/api/open/" + note, { method: "POST", headers: { "X-Brain": "1" } }).catch(() => null);
  if (!answer?.ok) $("r-path").textContent = reading + ": it could not be opened";
});
$("reader").addEventListener("click", (e) => {
  const a = e.target.closest("a");
  if (!a) return;
  e.preventDefault();
  const href = a.getAttribute("href"), note = href.match(/^#note\/(\d+)$/);
  if (note) open(Number(note[1]));
  else if (/^https?:/.test(href)) window.open(href, "_blank", "noopener,noreferrer");
});

// ------------------------------------------------------------------ start, then keep up

/** Without a page from a workspace there is little to see: says how to give one. */
const empty = document.createElement("p");
empty.id = "empty";
document.body.append(empty);
function hint() {
  const { notes, groups, workspaces } = graph, none = !groups.some((g) => g !== "Skills" && g !== "Memory");
  empty.hidden = !none;
  if (!none) return;
  const command = Object.assign(document.createElement("code"), { textContent: "icm-brain-dashboard ~/my-workspace" });
  empty.replaceChildren(notes.length ? "Only skills and memory here: " : "No notes yet: ", "there is no markdown page in " + (workspaces.join(", ") || "the folder")
    + ". Start the dashboard with a folder that has some, such as ", command);
}

async function refresh() {
  try {
    const answer = await fetch("/api/graph?have=" + graph.version);
    if (answer.status === 200) {
      const before = graph;
      graph = await answer.json();
      near = graph.notes.map(() => []);
      for (const [a, b] of graph.links) { near[a].push(b); near[b].push(a); }
      view.take(before);
    }
    $("trouble").textContent = "";
    hint();
  } catch {
    $("trouble").textContent = "The dashboard has stopped. Start it again to see new changes.";
  }
  lists();
}
export async function start(page) {
  view = page;
  await document.fonts.load("700 11px JBM").catch(() => {});
  await refresh();
  // A hidden tab asks for nothing, so nothing is scanned.
  setInterval(() => { if (!document.hidden) refresh(); }, 4000);
  document.addEventListener("visibilitychange", () => { if (!document.hidden) refresh(); });
}

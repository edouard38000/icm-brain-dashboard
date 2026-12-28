// The notes as a plain sorted table: the quickest way to see what is used and what is not.

import { $, DAYS, close, graph, open, span, start } from "./notes.js";

const day = (t) => (t ? new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short" }) : "never");
/** A name, the value to sort by, and how it is written. Text sorts from A, numbers from the highest. */
const COLUMNS = [
  ["Note", (n) => n.label.toLowerCase(), (n) => n.label],
  ["Group", (n) => n.group],
  ["Sessions", (n) => n.used.any[span]],
  ["Read", (n) => n.used.read[span]],
  ["Edited", (n) => n.used.edit[span]],
  ["Loaded", (n) => n.used.skill[span]],
  ["At start", (n) => n.used.auto[span]],
  ["Last used", (n) => n.used.last, (n) => day(n.used.last)],
  ["Links", (n) => n.links],
  ["Needs care", (n) => n.care.length, (n) => [...new Set(n.care.map((c) => (c.startsWith("Links") ? "broken link" : "duplicate")))].join(", ")],
];
let by = 2, down = true, show = "all", group = "", marked = "";
const body = document.querySelector("tbody"), head = document.querySelector("thead tr");

head.append(...COLUMNS.map(([name], k) => {
  const th = document.createElement("th"), button = document.createElement("button");
  button.type = "button";
  button.textContent = name;
  button.addEventListener("click", () => { down = by === k ? !down : k > 1; by = k; draw(); });
  th.append(button);
  return th;
}));
for (const b of document.querySelectorAll("[data-show]")) b.addEventListener("click", () => { show = b.dataset.show; draw(); });
$("group").addEventListener("change", () => { group = $("group").value; draw(); });

function draw() {
  const { notes } = graph, value = COLUMNS[by][1];
  const keep = { all: () => true, used: (n) => n.used.any[span], unused: (n) => !n.used.any[span], care: (n) => n.care.length }[show];
  const order = notes.map((_, i) => i).filter((i) => keep(notes[i]) && (!group || notes[i].group === group)).sort((a, b) => {
    const x = value(notes[a]), y = value(notes[b]);
    return (x < y ? -1 : x > y ? 1 : 0) * (down ? -1 : 1) || notes[b].used.last - notes[a].used.last || (notes[a].id < notes[b].id ? -1 : 1);
  });
  body.replaceChildren(...order.map((i) => {
    const tr = document.createElement("tr");
    tr.dataset.note = i;
    tr.title = notes[i].id;
    tr.classList.toggle("on", notes[i].id === marked);
    COLUMNS.forEach(([, get, text], k) => {
      const td = document.createElement("td");
      if (k === 0) {
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = text(notes[i]);
        td.append(button);
      } else td.textContent = (text ?? get)(notes[i]) || (k > 1 && k < 9 ? "·" : "");
      tr.append(td);
    });
    return tr;
  }));
  [...head.children].forEach((th, k) => th.setAttribute("aria-sort", k === by ? (down ? "descending" : "ascending") : "none"));
  for (const b of document.querySelectorAll("[data-show]")) b.setAttribute("aria-pressed", b.dataset.show === show);
}
body.addEventListener("click", (e) => { const row = e.target.closest("tr"); if (row) open(Number(row.dataset.note)); });

function take() {
  const { groups } = graph;
  if ([...$("group").options].slice(1).map((o) => o.value).join("\n") !== groups.join("\n")) {
    if (!groups.includes(group)) group = "";
    $("group").replaceChildren(new Option("Every group", ""), ...groups.map((g) => new Option(g, g)));
    $("group").value = group;
  }
  head.children[2].title = "Sessions that read, edited or loaded it in " + DAYS[span] + " days";
  draw();
}
function go(note) {
  marked = graph.notes[note].id;
  for (const tr of body.children) tr.classList.toggle("on", tr.dataset.note === String(note));
}
await start({ take, go, away() { marked = ""; for (const tr of body.children) tr.classList.remove("on"); } });

/** For checks from outside. */
window.brain = { graph: () => graph, close };

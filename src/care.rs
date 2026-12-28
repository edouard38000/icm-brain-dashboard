//! What the sessions' uses say about the notes: which are used, and what to repair first.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use serde::Serialize;

use crate::scan::{Graph, Scanner};
use crate::usage::{Kind, Moment, Target, Use};

const DAY: Moment = 86_400_000;
/// The spans the pages can show, in days.
pub const SPANS: [i64; 3] = [7, 30, 90];

/// Sessions that used a note, in each of the [SPANS].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize)]
pub struct Used {
    pub read: [u32; 3],
    pub edit: [u32; 3],
    pub skill: [u32; 3],
    /// Any of the three: a session that did two of them counts once.
    pub any: [u32; 3],
    /// Got it at the start without asking. Not use.
    pub auto: [u32; 3],
    /// The last use, in Unix seconds; 0 for none.
    pub last: u64,
}

/// Something to repair.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub struct Fix {
    /// "missing", "link" or "twin".
    pub kind: &'static str,
    pub title: String,
    pub why: String,
    /// The notes it is about, by place.
    pub notes: Vec<usize>,
    /// Sessions of the last 30 days that it touches.
    pub sessions: u32,
    /// What to ask Claude, in plain words.
    pub ask: String,
}

/// One session that used a note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Visit {
    pub session: String,
    /// The last use, in Unix seconds.
    pub at: u64,
    pub kinds: Vec<Kind>,
}

/// Which session used which note, when last, in each way.
#[derive(Debug, Default)]
pub struct Care {
    visits: Vec<BTreeMap<String, BTreeMap<Kind, Moment>>>,
}

fn times(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Care {
    pub(crate) fn new(scanner: &Scanner, graph: &mut Graph, uses: &[Use], now: Moment) -> Self {
        let mut known: HashMap<&Target, Option<usize>> = HashMap::new();
        let mut visits = vec![BTreeMap::<String, BTreeMap<Kind, Moment>>::new(); graph.notes.len()];
        let mut gone: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for u in uses {
            let note = *known
                .entry(&u.target)
                .or_insert_with(|| scanner.meant(&u.target));
            match note {
                Some(note) if u.kind != Kind::Missing => {
                    let last = visits[note]
                        .entry(u.session.clone())
                        .or_default()
                        .entry(u.kind)
                        .or_default();
                    *last = u.at.max(*last);
                }
                None if u.kind == Kind::Missing && u.at > now - 30 * DAY => {
                    if let Some(name) = scanner.gone(&u.target) {
                        gone.entry(name).or_default().insert(&u.session);
                    }
                }
                _ => {}
            }
        }
        for (note, by) in graph.notes.iter_mut().zip(&visits) {
            let mut used = Used::default();
            for kinds in by.values() {
                let last = |kind| kinds.get(&kind).copied().unwrap_or(0);
                let any = last(Kind::Read)
                    .max(last(Kind::Edit))
                    .max(last(Kind::Skill));
                used.last = used.last.max(any as u64 / 1000);
                for (i, days) in SPANS.into_iter().enumerate() {
                    let count = |at: Moment| u32::from(at > now - days * DAY);
                    used.read[i] += count(last(Kind::Read));
                    used.edit[i] += count(last(Kind::Edit));
                    used.skill[i] += count(last(Kind::Skill));
                    used.auto[i] += count(last(Kind::Auto));
                    used.any[i] += count(any);
                }
            }
            note.used = used;
        }
        let mut sorts = vec![
            missing(gone),
            dead_links(scanner, graph),
            twins(scanner, graph),
        ];
        for fix in sorts.iter().flatten() {
            for &note in &fix.notes {
                graph.notes[note].care.push(match fix.kind {
                    "link" => format!("Links to {}, which is not there", fix.title),
                    _ => format!("Says the same as another page: {}", fix.title),
                });
            }
        }
        sorts[2] = together(std::mem::take(&mut sorts[2]), graph);
        graph.fix = first(sorts);
        Self { visits }
    }

    /// The sessions that used a note, the latest first. One that only got it at the start is not
    /// among them.
    pub fn visits(&self, note: usize) -> Vec<Visit> {
        let mut out: Vec<Visit> = self
            .visits
            .get(note)
            .into_iter()
            .flatten()
            .filter_map(|(session, kinds)| {
                let used: BTreeMap<_, _> =
                    kinds.iter().filter(|(k, _)| **k != Kind::Auto).collect();
                Some(Visit {
                    session: session.clone(),
                    at: **used.values().max()? as u64 / 1000,
                    kinds: used.into_keys().copied().collect(),
                })
            })
            .collect();
        out.sort_by_key(|v| (std::cmp::Reverse(v.at), v.session.clone()));
        out
    }
}

/// At most ten: the weightiest of each sort, then the weightiest of the rest.
fn first(mut sorts: Vec<Vec<Fix>>) -> Vec<Fix> {
    for sort in &mut sorts {
        sort.sort_by(|a, b| {
            b.sessions
                .cmp(&a.sessions)
                .then_with(|| a.title.cmp(&b.title))
        });
    }
    let mut out: Vec<Fix> = sorts
        .iter_mut()
        .flat_map(|s| s.drain(..s.len().min(1)))
        .collect();
    let mut rest: Vec<Fix> = sorts.into_iter().flatten().collect();
    rest.sort_by_key(|f| std::cmp::Reverse(f.sessions));
    out.extend(rest);
    out.truncate(10);
    out.sort_by_key(|f| std::cmp::Reverse(f.sessions));
    out
}

fn missing(gone: BTreeMap<String, BTreeSet<&str>>) -> Vec<Fix> {
    gone.into_iter()
        .map(|(name, sessions)| {
            let n = times(sessions.len(), "session", "sessions");
            Fix {
                kind: "missing",
                why: format!("{n} asked for it in the last 30 days and it is not there"),
                notes: Vec::new(),
                sessions: sessions.len() as u32,
                ask: format!(
                    "Sessions asked for {name}, which doesn't exist ({n} in the last 30 days). \
                     Find what sends them there, then write it or correct the reference."
                ),
                title: name,
            }
        })
        .collect()
}

/// The notes by their paths, as in "a, b and c". Long lists stop at five.
fn pages(notes: &[usize], graph: &Graph) -> String {
    let mut names: Vec<String> = notes.iter().map(|&n| graph.notes[n].id.clone()).collect();
    if names.len() > 5 {
        let more = names.len() - 4;
        names.truncate(4);
        names.push(format!("{more} more pages"));
    }
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

fn dead_links(scanner: &Scanner, graph: &Graph) -> Vec<Fix> {
    let mut ends: BTreeMap<PathBuf, Vec<usize>> = BTreeMap::new();
    for (i, file) in scanner.files.iter().enumerate() {
        for link in &scanner.seen[file].links {
            if let Some(end) = scanner.dead_end(file, link) {
                ends.entry(end).or_default().push(i);
            }
        }
    }
    ends.into_iter()
        .map(|(end, mut notes)| {
            notes.dedup();
            notes.sort_by_key(|&i| std::cmp::Reverse(graph.notes[i].used.any[1]));
            let (from, to) = (&graph.notes[notes[0]], scanner.short(&end));
            let more = if notes.len() > 1 {
                format!(" and {} more", notes.len() - 1)
            } else {
                String::new()
            };
            Fix {
                kind: "link",
                title: to.clone(),
                why: format!("{}{more} links to it and it is not there", from.label),
                sessions: from.used.any[1],
                ask: format!(
                    "In {}, the link to {to} leads nowhere. Find where it moved and fix the link, \
                     or remove it.",
                    pages(&notes, graph)
                ),
                notes,
            }
        })
        .collect()
}

/// Shorter pages than this many words say too little to be called the same.
const SHORT: usize = 60;

fn twins(scanner: &Scanner, graph: &Graph) -> Vec<Fix> {
    let runs: Vec<_> = scanner
        .files
        .iter()
        .map(|f| &scanner.seen[f].words.runs)
        .collect();
    let mut holders: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, runs) in runs.iter().enumerate().filter(|(_, r)| r.len() >= SHORT) {
        for run in *runs {
            holders.entry(*run).or_default().push(i);
        }
    }
    let mut shared: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    // A run that many pages hold is a heading or a template.
    for notes in holders.values().filter(|n| (2..=6).contains(&n.len())) {
        for (k, &a) in notes.iter().enumerate() {
            for &b in &notes[k + 1..] {
                *shared.entry((a, b)).or_default() += 1;
            }
        }
    }
    // For each page, the less used ones that say the same, so that one page is one repair.
    let mut same: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
    for ((a, b), n) in shared {
        let part = n * 100 / runs[a].len().min(runs[b].len());
        if part >= 60 {
            let sessions = |i: usize| (graph.notes[i].used.any[1], graph.notes[i].links);
            let (a, b) = if sessions(a) >= sessions(b) {
                (a, b)
            } else {
                (b, a)
            };
            same.entry(a).or_default().push((part, b));
        }
    }
    same.into_iter()
        .map(|(a, mut others)| {
            others.sort_by_key(|o| std::cmp::Reverse(*o));
            let (part, b) = others[0];
            let more = if others.len() > 1 {
                format!(" and {} more", others.len() - 1)
            } else {
                String::new()
            };
            let (x, y) = (&graph.notes[a], &graph.notes[b]);
            let notes: Vec<usize> = [a].into_iter().chain(others.iter().map(|o| o.1)).collect();
            Fix {
                kind: "twin",
                title: format!("{} and {}{more}", x.label, y.label),
                why: format!(
                    "{part}% of the shorter one is also in the other. In 30 days, {} used {} and {} used {}",
                    times(x.used.any[1] as usize, "session", "sessions"),
                    x.label,
                    times(y.used.any[1] as usize, "session", "sessions"),
                    y.label
                ),
                sessions: x.used.any[1],
                ask: format!(
                    "{} say nearly the same thing ({part}% of the shorter one). Keep the best \
                     one, move into it what is only elsewhere, and make the rest point to it.",
                    pages(&notes, graph)
                ),
                notes,
            }
        })
        .collect()
}

/// A folder copied as a whole is one repair, not one for each of its pages.
fn together(twins: Vec<Fix>, graph: &Graph) -> Vec<Fix> {
    let folder = |note: usize| graph.notes[note].id.rsplit_once('/').map_or("", |p| p.0);
    let mut by: BTreeMap<(&str, &str), Vec<Fix>> = BTreeMap::new();
    let mut out = Vec::new();
    for fix in twins {
        match fix.notes[..] {
            [a, b] if folder(a) != folder(b) => {
                let (a, b) = (folder(a), folder(b));
                by.entry((a.min(b), a.max(b))).or_default().push(fix);
            }
            _ => out.push(fix),
        }
    }
    for ((a, b), mut pairs) in by {
        if pairs.len() == 1 {
            out.append(&mut pairs);
            continue;
        }
        pairs.sort_by_key(|f| std::cmp::Reverse(f.sessions));
        let n = pairs.len();
        out.push(Fix {
            kind: "twin",
            title: format!("{n} pages in two folders, such as {}", pairs[0].title),
            why: format!(
                "{n} pages are in both folders. For the first, {}",
                pairs[0].why
            ),
            sessions: pairs[0].sessions,
            ask: format!(
                "{n} pages in {a} say nearly the same as pages in {b}. For each pair, keep one, \
                 move what only the other says into it, and make the other point to it."
            ),
            notes: pairs.into_iter().flat_map(|f| f.notes).collect(),
        });
    }
    out
}

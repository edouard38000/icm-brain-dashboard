//! Which notes the Claude sessions used, from their transcripts in ~/.claude/projects. Read only.
//!
//! A transcript only grows, so each one is read on from where the last pass stopped.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::UNIX_EPOCH;

use memchr::memmem::Finder;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use walkdir::WalkDir;

use crate::shell::{files_of, full};

/// How a session used a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Opened with the Read tool or a command such as cat, sed or grep.
    Read,
    /// Written with Edit, Write or a command.
    Edit,
    /// Loaded as a skill, by Claude or with a slash.
    Skill,
    /// Put in front of Claude at the start, without anyone asking (CLAUDE.md, MEMORY.md).
    Auto,
    /// Asked for, and not there.
    Missing,
}

/// A page by its path, or a skill by its name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Target {
    Page(PathBuf),
    Skill(String),
}

/// Unix milliseconds.
pub type Moment = i64;

/// What one transcript (a session, or one helper it started) has said so far.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    /// Bytes read, always up to the end of a line.
    done: u64,
    born: Moment,
    title: String,
    cwd: PathBuf,
    uses: Vec<(Target, Kind, Moment)>,
    /// Calls whose answer has not come yet: it may say that the page is not there.
    waiting: Vec<(String, Vec<Target>, Moment)>,
}

/// More different pages than this in one transcript is a scan of everything, not use.
pub const BULK: usize = 100;
/// Changes when a cached transcript would be read differently now.
const CACHE: u32 = 1;

#[derive(Default, Serialize, Deserialize)]
struct Cache {
    made_by: u32,
    transcripts: BTreeMap<PathBuf, Transcript>,
}

pub struct Reader {
    home: PathBuf,
    folder: PathBuf,
    cache: PathBuf,
    transcripts: BTreeMap<PathBuf, Transcript>,
}

/// One session's use of one page.
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    pub target: Target,
    pub kind: Kind,
    pub at: Moment,
    pub session: String,
}

/// What a pass did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pass {
    pub transcripts: usize,
    pub changed: usize,
    pub bytes: u64,
}

/// "2026-12-23T12:18:10.103Z" as Unix milliseconds.
pub fn moment(text: &str) -> Option<Moment> {
    let part = |from: usize, to: usize| -> Option<i64> {
        let digits = text.get(from..to)?;
        digits
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (y, m, d) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days since 1970, counted in years that start in March.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days =
        y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (m * 153 + 2) / 5 + d
            - 1
            - 719_468;
    let seconds = part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)?;
    Some((days * 86_400 + seconds) * 1000 + part(20, 23).unwrap_or(0))
}

/// The day of a moment, as "2026-12-23".
pub fn day(at: Moment) -> String {
    // The other way round from [moment]: in years that start in March, 400 of them at a time.
    let days = at.div_euclid(86_400_000) + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (d, m) = (day - (153 * month + 2) / 5 + 1, (month + 2) % 12 + 1);
    let y = era * 400 + year + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn is_page(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "md")
}

/// The words of a message, whether it is one text or a list of parts.
fn words(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Quick looks at a line, so that only the few that matter are parsed.
struct Looks {
    call: Finder<'static>,
    answer: Finder<'static>,
    trouble: [Finder<'static>; 3],
    other: [Finder<'static>; 5],
}

impl Looks {
    fn new() -> Self {
        Self {
            call: Finder::new("\"tool_use\""),
            answer: Finder::new("\"tool_result\""),
            trouble: [
                "File does not exist",
                "No such file or directory",
                "Unknown skill",
            ]
            .map(Finder::new),
            other: [
                "\"type\":\"instructions\"",
                "\"type\":\"nested_memory\"",
                "<command-name>",
                "\"type\":\"custom-title\"",
                "\"type\":\"last-prompt\"",
            ]
            .map(Finder::new),
        }
    }

    fn matters(&self, line: &[u8]) -> bool {
        // Copies of what was sent to the model: the same calls again.
        if line.starts_with(b"{\"type\":\"api-request") {
            return false;
        }
        let has = |f: &Finder| f.find(line).is_some();
        has(&self.call)
            || self.other.iter().any(has)
            || (has(&self.answer) && self.trouble.iter().any(has))
    }
}

impl Transcript {
    fn take(&mut self, row: &Value, home: &Path) {
        if let Some(cwd) = row["cwd"].as_str() {
            self.cwd = cwd.into();
        }
        let at = row["timestamp"].as_str().and_then(moment).unwrap_or(0);
        match row["type"].as_str() {
            Some("assistant") => {
                for part in row["message"]["content"].as_array().into_iter().flatten() {
                    self.call(part, at, home);
                }
            }
            // What a script called from inside.
            Some("host-row") => {
                self.call(&row["block"], at, home);
                self.answer(&row["block"], at);
            }
            Some("user") => {
                let content = &row["message"]["content"];
                for part in content.as_array().into_iter().flatten() {
                    self.answer(part, at);
                }
                let text = words(content);
                let slash = text
                    .trim_start()
                    .starts_with("<command-")
                    .then(|| text.split_once("<command-name>/"))
                    .flatten();
                if let Some((name, _)) = slash.and_then(|(_, rest)| rest.split_once('<')) {
                    self.uses
                        .push((Target::Skill(name.trim().into()), Kind::Skill, at));
                }
            }
            Some("attachment") => {
                let a = &row["attachment"];
                let files = a["files"].as_array().into_iter().flatten().chain([a]);
                for path in files.filter_map(|f| f["path"].as_str()) {
                    self.uses.push((Target::Page(path.into()), Kind::Auto, at));
                }
            }
            Some("custom-title") => self.title = row["customTitle"].as_str().unwrap_or("").into(),
            Some("last-prompt") if self.title.is_empty() => {
                self.title = row["lastPrompt"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(80)
                    .collect();
            }
            _ => {}
        }
    }

    fn call(&mut self, part: &Value, at: Moment, home: &Path) {
        if part["type"] != "tool_use" {
            return;
        }
        let (input, id) = (&part["input"], part["id"].as_str().unwrap_or(""));
        let path = || {
            input["file_path"]
                .as_str()
                .map(|p| full(p, &self.cwd, home))
                .filter(|p| is_page(p))
        };
        let mut wait = Vec::new();
        match part["name"].as_str() {
            Some("Read") => {
                if let Some(path) = path() {
                    wait.push(Target::Page(path.clone()));
                    self.uses.push((Target::Page(path), Kind::Read, at));
                }
            }
            Some("Edit" | "Write" | "MultiEdit") => {
                if let Some(path) = path() {
                    self.uses.push((Target::Page(path), Kind::Edit, at));
                }
            }
            Some("Skill") => {
                if let Some(name) = input["skill"].as_str() {
                    let target = Target::Skill(name.trim_start_matches('/').into());
                    wait.push(target.clone());
                    self.uses.push((target, Kind::Skill, at));
                }
            }
            Some("Bash") => {
                let command = input["command"].as_str().unwrap_or("");
                for (path, written) in files_of(command, &self.cwd, home) {
                    if is_page(&path) {
                        let kind = if written { Kind::Edit } else { Kind::Read };
                        wait.push(Target::Page(path.clone()));
                        self.uses.push((Target::Page(path), kind, at));
                    }
                }
            }
            _ => {}
        }
        if !wait.is_empty() {
            if self.waiting.len() >= 64 {
                self.waiting.remove(0);
            }
            self.waiting.push((id.into(), wait, at));
        }
    }

    fn answer(&mut self, part: &Value, at: Moment) {
        if part["type"] != "tool_result" {
            return;
        }
        let id = part["tool_use_id"].as_str().unwrap_or("");
        let Some(place) = self.waiting.iter().position(|(i, ..)| i == id) else {
            return;
        };
        let (_, asked, called) = self.waiting.remove(place);
        let text = words(&part["content"]);
        let trouble = text.trim_start().trim_start_matches("<tool_use_error>");
        let mut gone = BTreeSet::new();
        if trouble.starts_with("File does not exist") || trouble.starts_with("Unknown skill") {
            gone.extend(asked);
        } else {
            // "cat: notes/x.md: No such file or directory"
            for line in text.lines() {
                let named = line
                    .strip_suffix(": No such file or directory")
                    .and_then(|l| l.rsplit_once(": "));
                if let Some((_, path)) = named {
                    let end = path.trim_start_matches("~/").trim_start_matches("./");
                    let same = |t: &&Target| matches!(t, Target::Page(p) if p.ends_with(end));
                    gone.extend(asked.iter().find(same).cloned());
                }
            }
        }
        for target in gone {
            // It was asked for, not used.
            self.uses
                .retain(|(t, k, when)| (t, when) != (&target, &called) || *k == Kind::Missing);
            self.uses.push((target, Kind::Missing, at));
        }
    }

    /// Reads "file" on from where the last pass stopped. A line still being written waits.
    fn read_on(&mut self, file: &Path, home: &Path, looks: &Looks) -> io::Result<u64> {
        let mut input = File::open(file)?;
        input.seek(SeekFrom::Start(self.done))?;
        let mut input = BufReader::with_capacity(1 << 20, input);
        let (mut line, start) = (Vec::new(), self.done);
        loop {
            line.clear();
            let n = input.read_until(b'\n', &mut line)?;
            if n == 0 || line.last() != Some(&b'\n') {
                return Ok(self.done - start);
            }
            self.done += n as u64;
            if looks.matters(&line)
                && let Ok(row) = serde_json::from_slice::<Value>(&line)
            {
                self.take(&row, home);
            }
        }
    }
}

/// The session a transcript belongs to: helpers count for the session that started them.
fn session_of(file: &Path) -> String {
    let parts: Vec<_> = file.iter().map(|p| p.to_string_lossy()).collect();
    match parts.iter().rposition(|p| p == "subagents") {
        Some(at) if at > 0 => parts[at - 1].to_string(),
        _ => file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
    }
}

impl Reader {
    /// "cache" keeps what was read, so that the next start does not read everything again.
    pub fn new(home: &Path, cache: &Path) -> Self {
        let home = home.canonicalize().unwrap_or_else(|_| home.to_owned());
        let kept = File::open(cache)
            .ok()
            .and_then(|f| serde_json::from_reader::<_, Cache>(BufReader::new(f)).ok())
            .filter(|c| c.made_by == CACHE);
        Self {
            folder: home.join(".claude/projects"),
            home,
            cache: cache.to_owned(),
            transcripts: kept.map(|c| c.transcripts).unwrap_or_default(),
        }
    }

    /// Reads what is new in every transcript.
    pub fn update(&mut self) -> Pass {
        let mut work = Vec::new();
        let mut there = BTreeSet::new();
        for entry in WalkDir::new(&self.folder)
            .into_iter()
            .filter_map(Result::ok)
        {
            let path = entry.path();
            if !entry.file_type().is_file() || path.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            there.insert(path.to_owned());
            let known = self.transcripts.get(path);
            if known.is_some_and(|t| t.done == meta.len()) {
                continue;
            }
            // A shorter file is another file: start over.
            let mut transcript = known
                .filter(|t| t.done < meta.len())
                .cloned()
                .unwrap_or_default();
            if transcript.born == 0 {
                let born = meta
                    .created()
                    .or_else(|_| meta.modified())
                    .unwrap_or(UNIX_EPOCH);
                transcript.born = born
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as Moment);
            }
            work.push((meta.len() - transcript.done, path.to_owned(), transcript));
        }
        self.transcripts.retain(|path, _| there.contains(path));
        // The big ones first, so that no thread ends up alone with one.
        work.sort_by_key(|w| std::cmp::Reverse(w.0));
        let changed = work.len();
        let jobs: Vec<_> = work.into_iter().map(|w| Mutex::new(Some(w))).collect();
        let (next, looks, home) = (AtomicUsize::new(0), Looks::new(), &self.home);
        let (send, done) = mpsc::channel();
        std::thread::scope(|s| {
            for _ in 0..jobs.len().min(4) {
                let send = send.clone();
                let (jobs, next, looks) = (&jobs, &next, &looks);
                s.spawn(move || {
                    while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let (_, path, mut transcript) =
                            job.lock().unwrap().take().expect("taken once");
                        let bytes = transcript.read_on(&path, home, looks).unwrap_or(0);
                        let _ = send.send((path, transcript, bytes));
                    }
                });
            }
        });
        drop(send);
        let mut bytes = 0;
        for (path, transcript, n) in done {
            bytes += n;
            self.transcripts.insert(path, transcript);
        }
        Pass {
            transcripts: self.transcripts.len(),
            changed,
            bytes,
        }
    }

    /// Keeps what was read for the next start.
    pub fn save(&mut self) -> io::Result<()> {
        if let Some(folder) = self.cache.parent() {
            fs::create_dir_all(folder)?;
        }
        let cache = Cache {
            made_by: CACHE,
            transcripts: std::mem::take(&mut self.transcripts),
        };
        let text = serde_json::to_vec(&cache);
        self.transcripts = cache.transcripts;
        let half = self.cache.with_extension("half");
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        // It holds the names of the sessions: for this user only.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&half)?.write_all(&text?)?;
        fs::rename(&half, &self.cache)
    }

    /// Every use, once: a session that goes on from another one starts with a copy of its past.
    /// Reads by a transcript that opened more than [BULK] pages are left out.
    pub fn uses(&self) -> Vec<Use> {
        let mut all: Vec<_> = self.transcripts.iter().collect();
        all.sort_by_key(|(path, t)| (t.born, *path));
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for (path, t) in all {
            let read: BTreeSet<_> = t
                .uses
                .iter()
                .filter(|u| u.1 == Kind::Read)
                .map(|u| &u.0)
                .collect();
            let bulk = read.len() > BULK;
            for (target, kind, at) in &t.uses {
                if seen.insert((target, *kind, *at)) && !(bulk && *kind == Kind::Read) {
                    out.push(Use {
                        target: target.clone(),
                        kind: *kind,
                        at: *at,
                        session: session_of(path),
                    });
                }
            }
        }
        out
    }

    /// The name of every session that has one.
    pub fn titles(&self) -> HashMap<String, String> {
        self.transcripts
            .iter()
            .filter(|(path, t)| !t.title.is_empty() && !path.iter().any(|p| p == "subagents"))
            .map(|(path, t)| (session_of(path), t.title.clone()))
            .collect()
    }
}

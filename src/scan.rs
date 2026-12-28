//! Reads the workspaces into a graph: one note per page or skill, one link per pair of notes
//! where a page links to or names the other. Read only.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use walkdir::WalkDir;

use crate::care::{Care, Fix, Used};
use crate::refs::{Ref, extract, hide_secrets, links_of, render};
use crate::shell::tidy;
use crate::usage::{Target, Use};
use crate::words::{Index, Words};

/// The pages that speak for their folder, the first that exists.
const MAIN: [&str; 4] = ["CLAUDE.md", "CONTEXT.md", "AGENTS.md", "README.md"];
/// Folders that tools fill. Hidden folders are left out too.
const TOOLS: [&str; 3] = ["node_modules", "target", "site-packages"];

/// Which folders are read.
#[derive(Debug, Clone)]
pub struct Roots {
    home: PathBuf,
    /// The folders given, each one once.
    workspaces: Vec<PathBuf>,
    /// `~/.claude`, unless it is left out.
    claude: Option<PathBuf>,
}

impl Roots {
    /// `claude` adds the skills and the memory in `~/.claude`.
    pub fn new(home: &Path, folders: &[PathBuf], claude: bool) -> Self {
        // Canonical, so that paths read through a symlink compare equal to these.
        let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_owned());
        let home = real(home);
        let mut workspaces: Vec<PathBuf> = Vec::new();
        for folder in folders.iter().map(|f| real(f)) {
            if !workspaces.contains(&folder) {
                workspaces.push(folder);
            }
        }
        Self {
            claude: claude.then(|| home.join(".claude")),
            workspaces,
            home,
        }
    }

    /// The workspace that a path is in. When one is inside another, the inner one.
    fn workspace_of(&self, path: &Path) -> Option<&PathBuf> {
        self.workspaces
            .iter()
            .filter(|w| path.starts_with(w))
            .max_by_key(|w| w.components().count())
    }

    /// `-home-ann-notes-garden`, as Claude Code names a project's folder, as `notes-garden`.
    fn project_name(&self, folder: &str) -> String {
        folder
            .strip_prefix(&claude_name(&self.home))
            .unwrap_or(folder)
            .trim_start_matches('-')
            .to_owned()
    }
}

/// The name Claude Code gives to a project's folder in `~/.claude/projects`.
pub(crate) fn claude_name(folder: &Path) -> String {
    folder
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct Note {
    /// The path, with `~` for the home folder.
    pub id: String,
    pub label: String,
    /// One of the graph's groups.
    pub group: String,
    /// How many other notes it is linked with.
    pub links: usize,
    /// When the file last changed, in Unix seconds.
    pub changed: u64,
    /// How the Claude sessions used it.
    pub used: Used,
    /// What is wrong with it, one line each.
    pub care: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Graph {
    /// Changes whenever anything else here does.
    pub version: String,
    /// The folders that were given, by name.
    pub workspaces: Vec<String>,
    /// The main page of the first workspace that has one.
    pub main: Option<usize>,
    /// Every group that has a note: for each workspace its own pages, then its stages by number
    /// and its other folders by name; then Skills and Memory.
    pub groups: Vec<String>,
    pub notes: Vec<Note>,
    /// Pairs of places in `notes`, each pair once, smaller place first.
    pub links: Vec<(usize, usize)>,
    /// What the scan came across and did not take, by reason.
    pub left_out: BTreeMap<&'static str, usize>,
    /// What to repair first, at most ten.
    pub fix: Vec<Fix>,
    /// Whether the sessions are counted in yet: the first pass can take a few seconds.
    pub counted: bool,
}

/// A page as it was when it was read.
pub(crate) struct Page {
    stamp: SystemTime,
    len: u64,
    refs: Vec<Ref>,
    /// The links that a reader could click, and the full paths it names.
    pub(crate) links: Vec<String>,
    pub(crate) words: Words,
    pub(crate) text: String,
}

pub struct Scanner {
    roots: Roots,
    pub(crate) seen: HashMap<PathBuf, Page>,
    pub(crate) files: Vec<PathBuf>,
    at: HashMap<PathBuf, usize>,
}

/// Where a page was found. The order is the order of the groups.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Place {
    /// In the workspace of that number: directly, or in a folder of it, given by the number that
    /// starts its name (none comes last) and the name.
    Workspace(usize, Option<(u64, String)>),
    Skills,
    Memory,
}

impl Place {
    /// The place of a page in the workspace of number `at`, from its path inside it.
    fn of(at: usize, inside: &Path) -> Self {
        let mut parts = inside.iter();
        match (parts.next(), parts.next()) {
            (Some(folder), Some(_)) => {
                let name = folder.to_string_lossy().into_owned();
                let number = stage(&name).unwrap_or(u64::MAX);
                Self::Workspace(at, Some((number, name)))
            }
            _ => Self::Workspace(at, None),
        }
    }
}

/// The number of a stage: 2 for `02_draft`.
fn stage(name: &str) -> Option<u64> {
    let end = name.find(|c: char| !c.is_ascii_digit())?;
    let next = name[end..].chars().next()?;
    (!next.is_alphanumeric())
        .then(|| name[..end].parse().ok())
        .flatten()
}

/// The last `n` parts of a path as text.
fn tail(path: &Path, n: usize) -> String {
    let parts: Vec<_> = path
        .iter()
        .filter(|p| *p != "/")
        .map(OsStr::to_string_lossy)
        .collect();
    parts[parts.len().saturating_sub(n)..].join("/")
}

const SKILLS: &str = "Skills";
const MEMORY: &str = "Memory";

/// A name for each workspace: its folder's, with the folders above it where two are the same.
fn workspace_names(workspaces: &[PathBuf]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for w in workspaces {
        let alone = |name: &String| {
            let same = workspaces.iter().filter(|o| o.ends_with(name)).count();
            !name.is_empty() && ![SKILLS, MEMORY].contains(&name.as_str()) && same == 1
        };
        let name = (1..=w.iter().count()).map(|n| tail(w, n)).find(alone);
        names.push(name.unwrap_or_else(|| w.display().to_string()));
    }
    names
}

/// A name for each place, no two the same. A folder is called by its own name, with its
/// workspace's before it where that name is taken.
fn group_names(places: &BTreeSet<Place>, workspaces: &[PathBuf]) -> Vec<(Place, String)> {
    let tops = workspace_names(workspaces);
    let mut times: HashMap<&str, usize> = HashMap::from([(SKILLS, 1), (MEMORY, 1)]);
    let folders = places.iter().filter_map(|p| match p {
        Place::Workspace(_, Some((_, name))) => Some(name.as_str()),
        _ => None,
    });
    for name in tops.iter().map(String::as_str).chain(folders) {
        *times.entry(name).or_default() += 1;
    }
    let mut taken: HashSet<String> = tops.iter().cloned().collect();
    places
        .iter()
        .map(|place| {
            let name = match place {
                Place::Workspace(at, None) => tops[*at].clone(),
                Place::Skills => SKILLS.to_owned(),
                Place::Memory => MEMORY.to_owned(),
                Place::Workspace(at, Some((_, name))) => {
                    let mut wanted = if times[name.as_str()] > 1 {
                        format!("{}/{name}", tops[*at])
                    } else {
                        name.clone()
                    };
                    // "a/b" can still be the name of another workspace.
                    while !taken.insert(wanted.clone()) {
                        wanted.push('/');
                    }
                    wanted
                }
            };
            (place.clone(), name)
        })
        .collect()
}

/// A page found, before it is numbered.
struct Take {
    file: PathBuf,
    place: Place,
    stamp: SystemTime,
    len: u64,
}

/// Pages found so far.
#[derive(Default)]
struct Found {
    pages: Vec<Take>,
    /// Every path that means a note: its own, its folder when it is the main page, symlinks to it.
    aliases: Vec<(PathBuf, PathBuf)>,
    taken: BTreeSet<PathBuf>,
    left_out: BTreeMap<&'static str, usize>,
}

impl Found {
    fn leave_out(&mut self, why: &'static str, n: usize) {
        if n > 0 {
            *self.left_out.entry(why).or_default() += n;
        }
    }

    /// Takes the page at `path`, once however many paths lead to it.
    fn take(&mut self, path: &Path, place: Place) -> bool {
        let Ok(real) = path.canonicalize() else {
            return false;
        };
        let Ok(meta) = fs::metadata(&real) else {
            return false;
        };
        // A symlink called "x.md" may lead to anything, also to a program.
        if !meta.is_file() || !is_page(&real) {
            return false;
        }
        self.aliases.push((path.to_owned(), real.clone()));
        if self.taken.insert(real.clone()) {
            self.pages.push(Take {
                file: real,
                place,
                stamp: meta.modified().unwrap_or(UNIX_EPOCH),
                len: meta.len(),
            });
        }
        true
    }

    /// Takes `page` as the main page of `folder`: naming the folder means the page.
    fn take_main(&mut self, folder: &Path, page: &Path, place: Place) -> bool {
        let taken = self.take(page, place);
        if taken && let Ok(real) = page.canonicalize() {
            self.aliases.push((folder.to_owned(), real.clone()));
            // The folder may itself be a symlink; pages also name the place it leads to.
            self.aliases
                .extend(folder.canonicalize().ok().map(|f| (f, real)));
        }
        taken
    }

    /// Takes every page under `folder`, hidden folders and tools' own left out. A symlink to a
    /// page is taken, one to a folder is not followed.
    fn take_all(&mut self, folder: &Path, place: impl Fn(&Path) -> Place) {
        let mut skipped = 0;
        let walk = WalkDir::new(folder)
            .sort_by_file_name()
            .into_iter()
            .filter_entry(|e| {
                let skip = e.depth() > 0 && e.file_type().is_dir() && is_left_out(e.file_name());
                skipped += usize::from(skip);
                !skip
            });
        let mut pages: Vec<_> = walk
            .filter_map(Result::ok)
            .filter(|e| !e.file_type().is_dir() && is_page(e.path()))
            .collect();
        // A page itself comes before the symlinks to it: it says which group it is in.
        pages.sort_by_key(walkdir::DirEntry::path_is_symlink);
        let there: BTreeSet<PathBuf> = pages.iter().map(|e| e.path().to_owned()).collect();
        for page in &there {
            // Of a folder's pages the main one also answers to the folder's name.
            let folder = page.parent().unwrap_or(page);
            let main = MAIN
                .iter()
                .map(|m| folder.join(m))
                .find(|m| there.contains(m));
            if main.as_ref() == Some(page)
                && let Ok(real) = page.canonicalize()
            {
                self.aliases.push((folder.to_owned(), real));
            }
        }
        for page in &pages {
            let inside = page.path().strip_prefix(folder).unwrap_or(page.path());
            self.take(page.path(), place(inside));
        }
        self.leave_out("hidden and tool folders", skipped);
    }
}

fn is_left_out(folder: &OsStr) -> bool {
    let name = folder.to_string_lossy();
    name.starts_with('.') || TOOLS.contains(&name.as_ref())
}

fn is_page(path: &Path) -> bool {
    path.extension() == Some(OsStr::new("md"))
}

/// Folders directly inside `dir`, symlinked ones too, in name order.
fn folders(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.is_dir())
        .collect();
    out.sort();
    out
}

fn find(roots: &Roots) -> Found {
    let mut found = Found::default();
    // The inner ones first: a page of a workspace inside another is the inner one's.
    let mut order: Vec<(usize, &PathBuf)> = roots.workspaces.iter().enumerate().collect();
    order.sort_by_key(|(_, w)| std::cmp::Reverse(w.components().count()));
    for (at, workspace) in order {
        found.take_all(workspace, |inside| Place::of(at, inside));
    }
    let Some(claude) = &roots.claude else {
        return found;
    };
    for skill in folders(&claude.join("skills")) {
        if !is_left_out(skill.file_name().unwrap_or_default())
            && !found.take_main(&skill, &skill.join("SKILL.md"), Place::Skills)
        {
            found.leave_out("skill folders without a SKILL.md", 1);
        }
    }
    for project in folders(&claude.join("projects")) {
        let memory = project.join("memory");
        if memory.is_dir() {
            found.take_all(&memory, |_| Place::Memory);
        }
    }
    found
}

/// Short names for the pages, longer where two would be the same.
fn labels(roots: &Roots, files: &[PathBuf]) -> Vec<String> {
    // What a name is made of, and how many of its last parts say enough.
    let mut names: Vec<(PathBuf, usize)> = files
        .iter()
        .map(|file| {
            let folder = file.parent().unwrap_or(file);
            let memory = folder.file_name() == Some(OsStr::new("memory"));
            let project = folder.parent().and_then(Path::file_name);
            match (file.file_stem().and_then(OsStr::to_str), project) {
                (Some("SKILL"), _) => (folder.to_owned(), 1),
                (stem, Some(project)) if memory => {
                    let project = roots.project_name(&project.to_string_lossy());
                    let page = Path::new(&project).join(stem.unwrap_or_default());
                    (page, 1 + usize::from(stem == Some("MEMORY")))
                }
                _ => {
                    let main = file
                        .file_name()
                        .is_some_and(|n| MAIN.iter().any(|m| n == *m));
                    (file.with_extension(""), 1 + usize::from(main))
                }
            }
        })
        .collect();
    loop {
        let short: Vec<String> = names.iter().map(|(name, n)| tail(name, *n)).collect();
        let mut times: HashMap<&str, usize> = HashMap::new();
        for s in &short {
            *times.entry(s).or_default() += 1;
        }
        let mut longer = false;
        for ((name, n), s) in names.iter_mut().zip(&short) {
            if times[s.as_str()] > 1 && *n < name.iter().count() {
                *n += 1;
                longer = true;
            }
        }
        if !longer {
            return short;
        }
    }
}

impl Scanner {
    pub fn new(roots: Roots) -> Self {
        Self {
            roots,
            seen: HashMap::new(),
            files: Vec::new(),
            at: HashMap::new(),
        }
    }

    /// Reads the folders again. A page that has not changed since the last scan is not reopened.
    pub fn scan(&mut self) -> Graph {
        let mut found = find(&self.roots);
        found.pages.sort_by(|a, b| a.file.cmp(&b.file));

        let mut seen = HashMap::with_capacity(found.pages.len());
        for page in &found.pages {
            let known = self
                .seen
                .remove(&page.file)
                .filter(|p| p.stamp == page.stamp && p.len == page.len);
            let read = known.unwrap_or_else(|| {
                let bytes = fs::read(&page.file).unwrap_or_default();
                let text = String::from_utf8_lossy(&bytes).into_owned();
                Page {
                    stamp: page.stamp,
                    len: page.len,
                    refs: extract(&text),
                    links: links_of(&text),
                    words: Words::of(&text),
                    text,
                }
            });
            seen.insert(page.file.clone(), read);
        }
        self.seen = seen;

        self.files = found.pages.iter().map(|p| p.file.clone()).collect();
        self.at = self.files.iter().cloned().zip(0..).collect();
        for (alias, real) in found.aliases {
            if let Some(&at) = self.at.get(&real) {
                self.at.entry(alias).or_insert(at);
            }
        }

        let mut links = BTreeSet::new();
        for (from, file) in self.files.iter().enumerate() {
            for r in &self.seen[file].refs {
                if let Some(to) = self.resolve(file, r).filter(|&to| to != from) {
                    links.insert((from.min(to), from.max(to)));
                }
            }
        }
        let places = found.pages.iter().map(|p| p.place.clone()).collect();
        let groups = group_names(&places, &self.roots.workspaces);
        let group: HashMap<&Place, &String> = groups.iter().map(|(p, name)| (p, name)).collect();
        let mut notes: Vec<Note> = found
            .pages
            .iter()
            .zip(labels(&self.roots, &self.files))
            .map(|(page, label)| Note {
                id: self.short(&page.file),
                label,
                group: group[&page.place].clone(),
                links: 0,
                changed: page
                    .stamp
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
                used: Used::default(),
                care: Vec::new(),
            })
            .collect();
        for &(a, b) in &links {
            notes[a].links += 1;
            notes[b].links += 1;
        }
        let mut hash = DefaultHasher::new();
        for n in &notes {
            (&n.id, &n.label, &n.group, n.changed).hash(&mut hash);
        }
        links.hash(&mut hash);
        Graph {
            version: format!("{:016x}", hash.finish()),
            workspaces: workspace_names(&self.roots.workspaces),
            main: self
                .roots
                .workspaces
                .iter()
                .find_map(|w| self.at.get(w))
                .copied(),
            groups: groups.into_iter().map(|(_, name)| name).collect(),
            notes,
            links: links.into_iter().collect(),
            left_out: found.left_out,
            fix: Vec::new(),
            counted: false,
        }
    }

    /// The note that `r`, written in `file`, means.
    fn resolve(&self, file: &Path, r: &Ref) -> Option<usize> {
        let folder = file.parent()?;
        let path = match r {
            Ref::Wiki(name) => {
                return [name.clone(), name.replace('-', "_"), name.replace('_', "-")]
                    .iter()
                    .find_map(|n| self.at.get(&folder.join(format!("{n}.md"))).copied());
            }
            Ref::Path(path) => path,
        };
        let look = |base: &Path, path: &str| {
            let place = tidy(&base.join(path));
            self.at.get(&place).copied().or_else(|| {
                // A bare name is taken as spelled: the disk may also find it in other capitals.
                if !path.contains('/') {
                    return None;
                }
                // A folder on the way may be a symlink, as skills in `~/.claude/skills` can be.
                self.at.get(&place.canonicalize().ok()?).copied()
            })
        };
        if let Some(rest) = path.strip_prefix("~/") {
            return look(&self.roots.home, rest);
        }
        if path.starts_with('/') {
            return look(Path::new("/"), path);
        }
        if let Some(note) = look(folder, path) {
            return Some(note);
        }
        // A bare name means the page beside this one or nothing. A longer path may start at the
        // top of the page's workspace.
        if !path.contains('/') {
            return None;
        }
        look(self.roots.workspace_of(file)?, path)
    }

    /// Puts what the sessions did into the graph of the last scan, and works out what to repair.
    /// `uses` is None while the first reading of the sessions still runs.
    pub fn weigh(&self, graph: &mut Graph, uses: Option<&[Use]>, now: i64) -> Care {
        let care = Care::new(self, graph, uses.unwrap_or_default(), now);
        graph.counted = uses.is_some();
        let mut hash = DefaultHasher::new();
        (&graph.version, graph.counted).hash(&mut hash);
        for n in &graph.notes {
            (n.used, &n.care).hash(&mut hash);
        }
        graph.fix.hash(&mut hash);
        graph.version = format!("{:016x}", hash.finish());
        care
    }

    /// The note a session meant.
    pub(crate) fn meant(&self, target: &Target) -> Option<usize> {
        let find = |path: &Path| {
            self.at
                .get(path)
                .or_else(|| self.at.get(&path.canonicalize().ok()?))
                .copied()
        };
        match target {
            Target::Skill(name) => find(
                &self
                    .roots
                    .claude
                    .as_ref()?
                    .join("skills")
                    .join(name)
                    .join("SKILL.md"),
            ),
            Target::Page(path) => find(path),
        }
    }

    /// Where a page that a session asked for would be, if it would be one of the notes and isn't
    /// there.
    pub(crate) fn gone(&self, target: &Target) -> Option<String> {
        let path = match target {
            Target::Skill(name) => {
                self.roots.claude.as_ref()?;
                return Some(format!("the skill {name}"));
            }
            Target::Page(path) if path.exists() => return None,
            Target::Page(path) => real(path),
        };
        // Skipped folders are skipped here too, but only inside the folder that is read.
        let within = |root: &Path| {
            path.strip_prefix(root)
                .is_ok_and(|rest| !rest.parent().into_iter().flatten().any(is_left_out))
        };
        let claude = self.roots.claude.as_ref().is_some_and(|c| {
            let memory = path
                .strip_prefix(c.join("projects"))
                .is_ok_and(|rest| rest.iter().nth(1) == Some(OsStr::new("memory")));
            memory || within(&c.join("skills"))
        });
        let ours = claude || self.roots.workspace_of(&path).is_some_and(|w| within(w));
        ours.then(|| self.short(&path))
    }

    /// Where a link written in "file" leads when nothing is there, or None when it is fine or
    /// can't be told.
    pub(crate) fn dead_end(&self, file: &Path, link: &str) -> Option<PathBuf> {
        if link.contains(['<', '>', '*', '{', '}', '$', '…', '|', '?'])
            || link.contains("...")
            || link.contains("YYYY")
        {
            return None;
        }
        if self.resolve(file, &Ref::Path(link.into())).is_some() {
            return None;
        }
        let r = &self.roots;
        let place = match link.strip_prefix("~/") {
            Some(rest) => tidy(&r.home.join(rest)),
            None => tidy(&file.parent()?.join(link)),
        };
        // An installed skill is read through its symlink, and its links start from there.
        let through = r.claude.as_ref().is_some_and(|claude| {
            file.ancestors().skip(1).any(|folder| {
                let (Some(name), Ok(rest)) = (folder.file_name(), file.strip_prefix(folder)) else {
                    return false;
                };
                let link_folder = claude.join("skills").join(name);
                let base = link_folder.join(rest.parent().unwrap_or(Path::new("")));
                self.at.get(&link_folder) == self.at.get(folder)
                    && self.at.contains_key(folder)
                    && tidy(&base.join(link)).exists()
            })
        });
        if through {
            return None;
        }
        // What is outside the home folder and the workspaces can't be judged from here.
        let workspace = r.workspace_of(file);
        let near = place.starts_with(&r.home) || r.workspace_of(&place).is_some();
        // Some sites write a link to "x.md" as "x".
        let page = PathBuf::from(format!("{}.md", place.display()));
        let there = |p: &Path| p.symlink_metadata().is_ok();
        let from_top = workspace.is_some_and(|w| there(&w.join(link)));
        (near && !there(&place) && !there(&page) && !from_top).then_some(place)
    }

    /// The path as pages write it.
    pub(crate) fn short(&self, path: &Path) -> String {
        match path.strip_prefix(&self.roots.home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// The notes that answer "query" best, with the line that says so.
    pub fn search(&self, graph: &Graph, query: &str) -> Vec<(usize, String)> {
        let pages: Vec<_> = self.files.iter().map(|f| &self.seen[f]).collect();
        let index = Index {
            words: pages.iter().map(|p| &p.words).collect(),
        };
        index
            .search(query, |i| {
                let n = &graph.notes[i];
                (format!("{} {}", n.label, n.id), n.used.any[1])
            })
            .into_iter()
            .map(|i| {
                (
                    i,
                    hide_secrets(&crate::words::best_line(&pages[i].text, query)),
                )
            })
            .collect()
    }

    /// The page at place `note` of the last scan, as HTML.
    pub fn page(&self, note: usize) -> Option<String> {
        let file = self.files.get(note)?;
        let text = String::from_utf8_lossy(&fs::read(file).ok()?).into_owned();
        Some(render(&text, |path| {
            self.resolve(file, &Ref::Path(path.into()))
        }))
    }

    /// The file at place `note` of the last scan.
    pub fn file(&self, note: usize) -> Option<&Path> {
        self.files.get(note).map(PathBuf::as_path)
    }
}

/// A path to something that isn't there, with the symlinks in the part that is worked out.
fn real(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|up| {
            let rest = path.strip_prefix(up).ok()?;
            Some(up.canonicalize().ok()?.join(rest))
        })
        .unwrap_or_else(|| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ephyra::prelude::*;

    #[test]
    fn a_stage_is_a_number_and_then_no_letter() {
        let all = [
            "01_research",
            "10-send",
            "2 draft",
            "3d",
            "notes",
            "7",
            "é1_",
        ];
        assert_eq!(
            all.map(stage),
            [Some(1), Some(10), Some(2), None, None, None, None]
        );
    }

    /// Some workspaces, and some folders in each.
    fn places(g: &mut Source) -> (Vec<String>, Vec<(usize, String)>) {
        let part = |g: &mut Source| (*g.pick(&["a", "b", "01_x", "Skills", "Memory"])).to_owned();
        let mut workspaces: Vec<String> = Vec::new();
        for _ in 0..g.int(1..=4usize) {
            let deep = g.int(1..=3usize);
            let path = (0..deep).map(|_| format!("/{}", part(g))).collect();
            if !workspaces.contains(&path) {
                workspaces.push(path);
            }
        }
        let folders = (0..g.int(0..=8usize))
            .map(|_| (g.int(0..=workspaces.len() - 1), part(g)))
            .collect();
        (workspaces, folders)
    }

    /// Whatever the folders are called, no two groups have one name.
    #[ephyra::test(gen = places)]
    fn no_two_groups_have_one_name(t: (Vec<String>, Vec<(usize, String)>)) -> TestResult {
        let workspaces: Vec<PathBuf> = t.0.iter().map(PathBuf::from).collect();
        let mut places = BTreeSet::from([Place::Skills, Place::Memory]);
        places.extend((0..workspaces.len()).map(|at| Place::Workspace(at, None)));
        places.extend(
            t.1.iter()
                .map(|(at, name)| Place::of(*at, &Path::new(name).join("x.md"))),
        );
        let names: Vec<String> = group_names(&places, &workspaces)
            .into_iter()
            .map(|n| n.1)
            .collect();
        let different: HashSet<&String> = names.iter().collect();
        TestResult::check(different.len() == names.len(), format!("{names:?}"))
    }
}

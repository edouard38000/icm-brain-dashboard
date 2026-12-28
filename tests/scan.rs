//! The scanner, tested through `Scanner::scan` on small workspaces.

mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use common::{at, put};
use icm_brain_dashboard::{Graph, Roots, Scanner};

/// A workspace with three stages, and a home with skills and memory.
fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path();
    put(
        h,
        "garden/CLAUDE.md",
        "[Where to go](CONTEXT.md), `references/tone.md`. [web](https://x.y/references/tone.md)",
    );
    put(
        h,
        "garden/CONTEXT.md",
        "Start in `01_gather/`, then @02_draft/CONTEXT.md. [me](CONTEXT.md)",
    );
    put(
        h,
        "garden/01_gather/CONTEXT.md",
        "Inputs: [tone](../references/tone.md#short)",
    );
    put(h, "garden/01_gather/output/week.md", "x");
    put(
        h,
        "garden/02_draft/CONTEXT.md",
        "Read 01_gather/output/week.md first.",
    );
    put(h, "garden/02_draft/notes/a b.md", "[back](../CONTEXT.md)");
    put(h, "garden/02_draft/README.md", "[ref](notes/a%20b.md)");
    put(h, "garden/10_send/CONTEXT.md", "x");
    put(h, "garden/references/tone.md", "Nothing here.");
    put(h, "garden/drafts.txt", "[no](CLAUDE.md)");
    for skipped in [
        ".venv/lib/a.md",
        "node_modules/p/README.md",
        "target/doc/b.md",
    ] {
        put(h, &format!("garden/{skipped}"), "x");
    }
    let m = ".claude/projects/-Users-x-garden/memory";
    put(h, &format!("{m}/MEMORY.md"), "- [One](one-fact.md)");
    put(
        h,
        &format!("{m}/one-fact.md"),
        "Related: [[two_fact]], [[gone]]",
    );
    put(h, &format!("{m}/two_fact.md"), "x");
    put(
        h,
        "tools/trim/SKILL.md",
        "[how](references/how.md), `~/.claude/skills/sow`",
    );
    put(h, "tools/trim/references/how.md", "x");
    put(
        h,
        ".claude/skills/sow/SKILL.md",
        "`~/.claude/skills/trim/SKILL.md`",
    );
    fs::create_dir_all(h.join(".claude/skills/empty")).unwrap();
    symlink(h.join("tools/trim"), h.join(".claude/skills/trim")).unwrap();
    dir
}

fn scan_all(home: &Path, folders: &[&str], claude: bool) -> Graph {
    let folders: Vec<PathBuf> = folders.iter().map(|f| home.join(f)).collect();
    Scanner::new(Roots::new(home, &folders, claude)).scan()
}

fn scan(home: &Path) -> Graph {
    scan_all(home, &["garden"], true)
}

fn ids(g: &Graph) -> Vec<&str> {
    let mut ids: Vec<_> = g.notes.iter().map(|n| n.id.as_str()).collect();
    ids.sort_unstable();
    ids
}

fn labels(g: &Graph) -> Vec<&str> {
    let mut labels: Vec<_> = g.notes.iter().map(|n| n.label.as_str()).collect();
    labels.sort_unstable();
    labels
}

fn linked(g: &Graph, a: &str, b: &str) -> bool {
    let (a, b) = (at(g, a), at(g, b));
    g.links.contains(&(a.min(b), a.max(b)))
}

#[test]
fn finds_every_page_once_and_leaves_the_rest_out() {
    let dir = fixture();
    let g = scan(dir.path());
    assert_eq!(
        ids(&g),
        [
            "~/.claude/projects/-Users-x-garden/memory/MEMORY.md",
            "~/.claude/projects/-Users-x-garden/memory/one-fact.md",
            "~/.claude/projects/-Users-x-garden/memory/two_fact.md",
            "~/.claude/skills/sow/SKILL.md",
            "~/garden/01_gather/CONTEXT.md",
            "~/garden/01_gather/output/week.md",
            "~/garden/02_draft/CONTEXT.md",
            "~/garden/02_draft/README.md",
            "~/garden/02_draft/notes/a b.md",
            "~/garden/10_send/CONTEXT.md",
            "~/garden/CLAUDE.md",
            "~/garden/CONTEXT.md",
            "~/garden/references/tone.md",
            "~/tools/trim/SKILL.md",
        ]
    );
    assert_eq!(g.left_out["hidden and tool folders"], 3);
    assert_eq!(g.left_out["skill folders without a SKILL.md"], 1);
}

#[test]
fn the_skills_and_the_memory_can_be_left_out() {
    let dir = fixture();
    let g = scan_all(dir.path(), &["garden"], false);
    assert_eq!(g.notes.len(), 9);
    assert_eq!(
        g.groups,
        ["garden", "01_gather", "02_draft", "10_send", "references"]
    );
}

#[test]
fn links_are_the_markdown_links_and_path_mentions_between_pages() {
    let dir = fixture();
    let g = scan(dir.path());
    let m = "-Users-x-garden/memory";
    let want = [
        ("garden/CLAUDE.md", "garden/CONTEXT.md"),
        ("garden/CLAUDE.md", "references/tone.md"),
        // A folder means its main page.
        ("garden/CONTEXT.md", "01_gather/CONTEXT.md"),
        ("garden/CONTEXT.md", "02_draft/CONTEXT.md"),
        ("01_gather/CONTEXT.md", "references/tone.md"),
        // From the top of the workspace.
        ("02_draft/CONTEXT.md", "output/week.md"),
        ("notes/a b.md", "02_draft/CONTEXT.md"),
        ("02_draft/README.md", "notes/a b.md"),
        (&format!("{m}/MEMORY.md"), "one-fact.md"),
        ("one-fact.md", "two_fact.md"),
        ("sow/SKILL.md", "trim/SKILL.md"),
    ];
    for (a, b) in want {
        assert!(linked(&g, a, b), "{a} and {b}");
    }
    assert_eq!(g.links.len(), want.len());
    assert_eq!(g.notes[at(&g, "references/tone.md")].links, 2);
}

#[test]
fn a_changed_page_changes_the_next_scan() {
    let dir = fixture();
    let garden = dir.path().join("garden");
    let mut scanner = Scanner::new(Roots::new(dir.path(), &[garden], true));
    let before = scanner.scan();
    assert_eq!(scanner.scan().version, before.version);
    put(
        dir.path(),
        "garden/references/tone.md",
        "now [home](../CLAUDE.md) and [send](../10_send/CONTEXT.md)",
    );
    let after = scanner.scan();
    assert_eq!(after.links.len(), before.links.len() + 1);
    assert_ne!(after.version, before.version);
}

#[test]
fn a_page_renders_without_its_html_and_secrets() {
    let dir = fixture();
    let fake = format!("sk-{}", "a1b2".repeat(8));
    put(
        dir.path(),
        "garden/references/tone.md",
        &format!(
            "# Hi\n<script>x()</script>\n\n[home](../CLAUDE.md) [bad](javascript:x) `{fake}`\n\nAPI_TOKEN={}",
            "z9".repeat(9)
        ),
    );
    let mut scanner = Scanner::new(Roots::new(dir.path(), &[dir.path().join("garden")], true));
    let g = scanner.scan();
    let html = scanner.page(at(&g, "references/tone.md")).unwrap();
    assert!(html.contains("<h1>Hi</h1>"), "{html}");
    let home = format!("href=\"#note/{}\"", g.main.unwrap());
    assert!(html.contains(&home), "{html}");
    for bad in ["<script", "javascript:", fake.as_str(), "z9z9"] {
        assert!(!html.contains(bad), "{bad} in {html}");
    }
}

#[test]
fn a_path_through_a_symlinked_folder_is_a_link() {
    let dir = fixture();
    let h = dir.path();
    // The skill lies in a workspace here, so that its other pages are notes too.
    put(
        h,
        "garden/CLAUDE.md",
        "read `~/.claude/skills/trim/references/how.md`",
    );
    let g = scan_all(h, &["garden", "tools"], true);
    assert!(linked(&g, "garden/CLAUDE.md", "references/how.md"));
}

#[test]
fn symlinks_lead_to_no_page_twice_nor_round_in_circles_nor_to_a_program() {
    let dir = fixture();
    let h = dir.path();
    let before = scan(h).notes.len();
    symlink(h.join("garden"), h.join("garden/again")).unwrap();
    symlink(
        h.join("garden/references/tone.md"),
        h.join("garden/01_gather/tone.md"),
    )
    .unwrap();
    put(h, "run.command", "x");
    symlink(h.join("run.command"), h.join("garden/run.md")).unwrap();
    let g = scan(h);
    assert_eq!(g.notes.len(), before);
    assert_eq!(g.notes[at(&g, "tone.md")].group, "references");
}

#[test]
fn two_pages_with_one_name_are_told_apart() {
    let dir = fixture();
    let h = dir.path();
    put(h, "garden/02_draft/notes/tone.md", "x");
    put(h, "garden/01_gather/old/output/week.md", "x");
    let g = scan(h);
    let labels = labels(&g);
    for want in [
        "references/tone",
        "notes/tone",
        "01_gather/output/week",
        "old/output/week",
        "01_gather/CONTEXT",
        "sow",
        "trim",
        "x-garden/MEMORY",
    ] {
        assert!(
            labels.iter().any(|l| l.ends_with(want)),
            "{want} in {labels:?}"
        );
    }
    let mut once = labels.clone();
    once.dedup();
    assert_eq!(once, labels);
}

#[test]
fn the_groups_are_the_stages_by_number_then_the_other_folders() {
    let dir = fixture();
    let g = scan(dir.path());
    assert_eq!(
        g.groups,
        [
            "garden",
            "01_gather",
            "02_draft",
            "10_send",
            "references",
            "Skills",
            "Memory"
        ]
    );
    let group = |end: &str| g.notes[at(&g, end)].group.as_str();
    assert_eq!(group("garden/CONTEXT.md"), "garden");
    assert_eq!(group("02_draft/notes/a b.md"), "02_draft");
    assert_eq!(group("trim/SKILL.md"), "Skills");
    assert_eq!(group("one-fact.md"), "Memory");
    assert_eq!(g.workspaces, ["garden"]);
}

#[test]
fn the_main_page_is_the_first_of_four_names() {
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path();
    let main = |h: &Path| {
        let g = scan_all(h, &["w"], false);
        g.main.map(|m| g.notes[m].id.clone())
    };
    put(h, "w/a.md", "x");
    assert_eq!(main(h), None);
    for name in ["README.md", "AGENTS.md", "CONTEXT.md", "CLAUDE.md"] {
        put(h, &format!("w/{name}"), "x");
        assert_eq!(main(h), Some(format!("~/w/{name}")));
    }
}

#[test]
fn several_workspaces_share_no_group() {
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path();
    for page in [
        "one/CLAUDE.md",
        "one/01_plan/a.md",
        "one/notes/b.md",
        "two/README.md",
        "two/01_plan/c.md",
        "two/Skills/d.md",
        "deep/two/e.md",
    ] {
        put(h, page, "x");
    }
    // The same folder twice is one workspace.
    let g = scan_all(h, &["one", "two", "one", "deep/two"], true);
    let near = |name: &str| format!("{}/{name}", h.file_name().unwrap().to_string_lossy());
    let two = near("two");
    assert_eq!(g.workspaces, ["one", two.as_str(), "deep/two"]);
    assert_eq!(
        g.groups,
        [
            "one".to_owned(),
            "one/01_plan".into(),
            "notes".into(),
            two.clone(),
            format!("{two}/01_plan"),
            format!("{two}/Skills"),
            "deep/two".into(),
        ]
    );
    assert_eq!(g.notes[g.main.unwrap()].id, "~/one/CLAUDE.md");
}

#[test]
fn a_workspace_inside_another_keeps_its_own_pages() {
    let dir = fixture();
    let h = dir.path();
    let g = scan_all(h, &["garden", "garden/02_draft"], false);
    assert_eq!(g.notes.len(), 9, "each page once");
    assert_eq!(
        g.groups,
        [
            "garden",
            "01_gather",
            "10_send",
            "references",
            "02_draft",
            "notes"
        ]
    );
    // A path from the top starts at the inner one, so this one leads nowhere now.
    assert!(!linked(&g, "02_draft/CONTEXT.md", "output/week.md"));
}

#[test]
fn an_empty_folder_gives_an_empty_graph() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("empty")).unwrap();
    let g = scan_all(dir.path(), &["empty"], true);
    assert!(g.notes.is_empty() && g.links.is_empty() && g.groups.is_empty());
    assert_eq!((g.main, g.workspaces), (None, vec!["empty".to_owned()]));
}

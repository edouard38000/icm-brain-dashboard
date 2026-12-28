//! The usage reader and "Fix first", through a make-believe home with faults planted in it.

mod common;

use std::fs;
use std::io::Write;
use std::path::Path;

use common::{at, put};
use icm_brain_dashboard::{BULK, Care, Graph, Moment, Reader, Roots, Scanner, moment};
use serde_json::{Value, json};

const NOW: &str = "2026-12-23T12:00:00.000Z";
/// The folder the pages are in: inside the workspace "notes".
const K: &str = "notes/garden";

/// Adds rows to a transcript, one minute apart.
fn say(home: &Path, transcript: &str, day: &str, rows: &[Value]) {
    let file = home.join(".claude/projects").join(transcript);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .unwrap();
    for (i, row) in rows.iter().enumerate() {
        let mut row = row.clone();
        row["timestamp"] = json!(format!("{day}T10:{i:02}:00.000Z"));
        row["cwd"] = json!(home);
        writeln!(out, "{row}").unwrap();
    }
}

fn call(id: &str, name: &str, input: Value) -> Value {
    json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}})
}

fn answer(id: &str, text: &str) -> Value {
    json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": text}]}})
}

/// Sixty and more words that no other page has.
fn long(seed: &str) -> String {
    (0..90).map(|i| format!("{seed}{i} ")).collect()
}

fn home() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path();
    put(h, &format!("{K}/used.md"), "[gone](not-there.md)");
    put(h, &format!("{K}/never.md"), "Nobody reads this.");
    put(h, &format!("{K}/first.md"), &long("same"));
    put(
        h,
        &format!("{K}/second.md"),
        &format!("{} end", long("same")),
    );
    put(h, &format!("{K}/other.md"), &long("different"));
    put(h, "tools/trim/SKILL.md", "Trim.");
    fs::create_dir_all(h.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink(h.join("tools/trim"), h.join(".claude/skills/trim")).unwrap();
    dir
}

fn look(home: &Path) -> (Graph, Care) {
    let mut reader = Reader::new(home, &home.join("cache.json"));
    reader.update();
    let mut scanner = Scanner::new(Roots::new(home, &[home.join("notes")], true));
    let mut graph = scanner.scan();
    let now: Moment = moment(NOW).unwrap();
    let care = scanner.weigh(&mut graph, Some(&reader.uses()), now);
    (graph, care)
}

#[test]
fn counts_sessions_and_keeps_the_ways_apart() {
    let dir = home();
    let h = &dir.path().canonicalize().unwrap();
    let used = h.join(K).join("used.md");
    say(
        h,
        "p/one.jsonl",
        "2026-12-22",
        &[
            call("a", "Read", json!({"file_path": used})),
            call("b", "Read", json!({"file_path": used})),
            call(
                "c",
                "Bash",
                json!({"command": "cd ~/notes && sed -n 1,9p garden/used.md | head"}),
            ),
            call("d", "Skill", json!({"skill": "trim"})),
        ],
    );
    // A helper of the first session, and another session that wrote the page ten days ago.
    say(
        h,
        "p/one/subagents/agent-x.jsonl",
        "2026-12-22",
        &[call(
            "e",
            "Read",
            json!({"file_path": h.join(K).join("other.md")}),
        )],
    );
    say(
        h,
        "p/two.jsonl",
        "2026-12-13",
        &[call(
            "f",
            "Bash",
            json!({"command": "echo hi >> ~/notes/garden/used.md"}),
        )],
    );
    // Only given at the start: not use.
    say(
        h,
        "p/three.jsonl",
        "2026-12-22",
        &[
            json!({"type": "attachment", "attachment": {"type": "nested_memory", "path": h.join(K).join("never.md")}}),
        ],
    );
    let (graph, care) = look(h);

    let note = &graph.notes[at(&graph, "/used.md")].used;
    assert_eq!(
        (note.read, note.edit, note.skill, note.any),
        ([1; 3], [0, 1, 1], [0; 3], [1, 2, 2])
    );
    assert_eq!(graph.notes[at(&graph, "trim/SKILL.md")].used.skill, [1; 3]);
    let never = &graph.notes[at(&graph, "/never.md")].used;
    assert_eq!((never.any, never.auto, never.last), ([0; 3], [1; 3], 0));
    let visits = care.visits(at(&graph, "/other.md"));
    assert_eq!(
        visits
            .iter()
            .map(|v| v.session.as_str())
            .collect::<Vec<_>>(),
        ["one"]
    );
    let sessions: Vec<_> = care
        .visits(at(&graph, "/used.md"))
        .into_iter()
        .map(|v| v.session)
        .collect();
    assert_eq!(sessions, ["one", "two"], "the latest first");
}

#[test]
fn planted_faults_come_out_and_sound_pages_do_not() {
    let dir = home();
    let h = &dir.path().canonicalize().unwrap();
    let gone = h.join(K).join("wanted.md");
    for (session, day) in [("one", "2026-12-22"), ("two", "2026-12-21")] {
        say(
            h,
            &format!("p/{session}.jsonl"),
            day,
            &[
                call("a", "Read", json!({"file_path": h.join(K).join("used.md")})),
                call(
                    "b",
                    "Read",
                    json!({"file_path": h.join(K).join("first.md")}),
                ),
                call("c", "Skill", json!({"skill": "trim"})),
                call(session, "Read", json!({"file_path": gone})),
                answer(
                    session,
                    "<tool_use_error>File does not exist. Current directory: x</tool_use_error>",
                ),
            ],
        );
    }
    let (graph, _) = look(h);
    let mut fixes: Vec<_> = graph
        .fix
        .iter()
        .map(|f| (f.kind, f.title.as_str(), f.sessions))
        .collect();
    fixes.sort();
    assert_eq!(
        fixes,
        [
            ("link", "~/notes/garden/not-there.md", 2),
            ("missing", "~/notes/garden/wanted.md", 2),
            ("twin", "first and second", 2),
        ]
    );
    let ask = |kind: &str| {
        let fix = graph.fix.iter().find(|f| f.kind == kind).unwrap();
        fix.ask.as_str()
    };
    assert_eq!(
        ask("link"),
        "In ~/notes/garden/used.md, the link to ~/notes/garden/not-there.md leads nowhere. \
         Find where it moved and fix the link, or remove it."
    );
    assert_eq!(
        ask("missing"),
        "Sessions asked for ~/notes/garden/wanted.md, which doesn't exist (2 sessions in the last \
         30 days). Find what sends them there, then write it or correct the reference."
    );
    assert_eq!(
        ask("twin"),
        "~/notes/garden/first.md and ~/notes/garden/second.md say nearly the same thing (100% of \
         the shorter one). Keep the best one, move into it what is only elsewhere, and make the \
         rest point to it."
    );
    let ill: Vec<_> = graph
        .notes
        .iter()
        .filter(|n| !n.care.is_empty())
        .map(|n| n.label.as_str())
        .collect();
    assert_eq!(ill.len(), 3, "{ill:?}");
    for sound in ["/never.md", "/other.md"] {
        assert!(graph.notes[at(&graph, sound)].care.is_empty());
    }
    assert_eq!(graph.notes[at(&graph, "/never.md")].used.any, [0; 3]);
}

#[test]
fn a_session_that_goes_on_from_another_does_not_count_its_past() {
    let dir = home();
    let h = &dir.path().canonicalize().unwrap();
    let rows = [call(
        "a",
        "Read",
        json!({"file_path": h.join(K).join("used.md")}),
    )];
    say(h, "p/a.jsonl", "2026-12-22", &rows);
    say(h, "p/b.jsonl", "2026-12-22", &rows);
    let (graph, _) = look(h);
    assert_eq!(graph.notes[at(&graph, "/used.md")].used.read, [1; 3]);
}

#[test]
fn a_scan_of_everything_is_not_use() {
    let dir = home();
    let h = &dir.path().canonicalize().unwrap();
    let mut rows = vec![
        call("a", "Read", json!({"file_path": h.join(K).join("used.md")})),
        call(
            "b",
            "Edit",
            json!({"file_path": h.join(K).join("other.md")}),
        ),
    ];
    let many: Vec<String> = (0..BULK).map(|i| format!("/x/{i}.md")).collect();
    rows.push(call(
        "c",
        "Bash",
        json!({"command": format!("cat {}", many.join(" "))}),
    ));
    say(h, "p/a.jsonl", "2026-12-22", &rows);
    let (graph, _) = look(h);
    assert_eq!(graph.notes[at(&graph, "/used.md")].used.any, [0; 3]);
    assert_eq!(
        graph.notes[at(&graph, "/other.md")].used.edit,
        [1; 3],
        "an edit is still an edit"
    );
}

#[test]
fn a_missing_page_counts_once_however_it_is_spelled_and_only_in_the_folders_shown() {
    let dir = home();
    let h = &dir.path().canonicalize().unwrap();
    std::os::unix::fs::symlink(h.join("notes"), h.join("short")).unwrap();
    let gone = "<tool_use_error>File does not exist.</tool_use_error>";
    let wanted = [
        ("one", h.join("notes/garden/wanted.md")),
        ("two", h.join("short/garden/wanted.md")),
        ("three", h.join("notes/.git/wanted.md")),
        ("four", h.join("elsewhere/wanted.md")),
        // It was written since.
        ("five", h.join("notes/garden/used.md")),
    ];
    for (id, path) in wanted {
        let rows = [
            call(id, "Read", json!({"file_path": path})),
            answer(id, gone),
        ];
        say(h, &format!("p/{id}.jsonl"), "2026-12-22", &rows);
    }
    let rows = [
        call("s", "Skill", json!({"skill": "rake"})),
        answer("s", "<tool_use_error>Unknown skill: rake</tool_use_error>"),
    ];
    say(h, "p/six.jsonl", "2026-12-22", &rows);
    let missing = |graph: &Graph| {
        let mut out: Vec<_> = graph
            .fix
            .iter()
            .filter(|f| f.kind == "missing")
            .map(|f| (f.title.clone(), f.sessions))
            .collect();
        out.sort();
        out
    };
    let page = ("~/notes/garden/wanted.md".to_owned(), 2);
    let skill = ("the skill rake".to_owned(), 1);
    assert_eq!(missing(&look(h).0), [skill, page.clone()]);
    // Without the skills nobody can say that one is missing.
    let mut reader = Reader::new(h, &h.join("cache.json"));
    reader.update();
    let mut scanner = Scanner::new(Roots::new(h, &[h.join("notes")], false));
    let mut graph = scanner.scan();
    scanner.weigh(&mut graph, Some(&reader.uses()), moment(NOW).unwrap());
    assert_eq!(missing(&graph), [page]);
}

#[test]
fn links_that_lead_somewhere_or_nowhere_known_are_not_broken() {
    let dir = home();
    let h = &dir.path().canonicalize().unwrap();
    put(h, "notes/top/deep.md", "x");
    put(h, "notes/picture.png", "x");
    put(
        h,
        &format!("{K}/used.md"),
        "[a](../top/deep.md) [b](top/deep.md) [c](../picture.png) [d](../top) [e](../top/deep) \
         [f](https://x.y/z.md) [g](mailto:a@b.c) [h](obsidian://x) [i](tel:123) [j](#here) \
         [k](<{name}.md>) [l](/etc/none.md) [m](never.md#part)",
    );
    let (graph, _) = look(h);
    let links: Vec<_> = graph.fix.iter().filter(|f| f.kind == "link").collect();
    assert!(links.is_empty(), "{links:?}");
}

#[test]
fn the_page_says_whether_the_sessions_were_counted() {
    let dir = home();
    let mut scanner = Scanner::new(Roots::new(dir.path(), &[dir.path().join("notes")], true));
    let mut before = scanner.scan();
    scanner.weigh(&mut before, None, 0);
    let mut after = scanner.scan();
    scanner.weigh(&mut after, Some(&[]), 0);
    assert_eq!((before.counted, after.counted), (false, true));
    assert_ne!(
        before.version, after.version,
        "an open page must hear of it"
    );
}

#[test]
fn the_cache_and_a_second_pass_change_nothing() {
    let dir = home();
    let h = &dir.path().canonicalize().unwrap();
    let read =
        |page: &str, id: &str| [call(id, "Read", json!({"file_path": h.join(K).join(page)}))];
    say(h, "p/a.jsonl", "2026-12-21", &read("used.md", "a"));
    let cache = h.join("cache.json");
    let mut reader = Reader::new(h, &cache);
    assert!(reader.update().bytes > 0);
    let uses = reader.uses();
    let again = reader.update();
    assert_eq!((again.changed, again.bytes), (0, 0));
    reader.save().unwrap();
    let mut next = Reader::new(h, &cache);
    assert_eq!(next.update().bytes, 0, "read from the cache");
    assert_eq!(next.uses(), uses);
    say(h, "p/a.jsonl", "2026-12-22", &read("other.md", "b"));
    assert_eq!(next.update().changed, 1);
    assert_eq!(next.uses().len(), 2);
}

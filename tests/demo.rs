//! The made-up workspace of `--demo`: what is planted in `example/` comes out, and nothing else.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::{at, put};
use icm_brain_dashboard::{Graph, Reader, Roots, Scanner, set_up_demo};

/// Sessions that read, edited and loaded a page in the last 7, 30 and 90 days, as planned when the
/// transcripts were written. A page that is not here was never used.
type Count = (&'static str, [u32; 3], [u32; 3], [u32; 3]);
const USED: [Count; 31] = [
    ("01_gather/CONTEXT.md", [1, 2, 2], [0, 0, 0], [0, 0, 0]),
    (
        "01_gather/output/week-18.md",
        [0, 1, 1],
        [0, 1, 1],
        [0, 0, 0],
    ),
    (
        "01_gather/output/week-19.md",
        [1, 1, 1],
        [1, 1, 1],
        [0, 0, 0],
    ),
    (
        "01_gather/reader-questions.md",
        [1, 2, 2],
        [0, 0, 0],
        [0, 0, 0],
    ),
    ("01_gather/topic-scores.md", [0, 0, 0], [0, 0, 1], [0, 0, 0]),
    (
        "01_gather/weather-notes.md",
        [2, 2, 2],
        [0, 0, 0],
        [0, 0, 0],
    ),
    ("02_draft/CONTEXT.md", [1, 2, 2], [0, 0, 0], [0, 0, 0]),
    ("02_draft/opening-lines.md", [1, 1, 1], [0, 0, 0], [0, 0, 0]),
    (
        "02_draft/output/week-18-draft.md",
        [0, 1, 1],
        [0, 1, 1],
        [0, 0, 0],
    ),
    (
        "02_draft/output/week-19-draft.md",
        [1, 1, 1],
        [2, 2, 2],
        [0, 0, 0],
    ),
    ("02_draft/recipe-box.md", [1, 1, 1], [0, 0, 0], [0, 0, 0]),
    ("02_draft/voice-notes.md", [0, 1, 1], [0, 0, 0], [0, 0, 0]),
    ("03_edit/CONTEXT.md", [1, 2, 2], [0, 0, 0], [0, 0, 0]),
    ("03_edit/checklist.md", [1, 2, 2], [0, 0, 0], [0, 0, 0]),
    (
        "03_edit/output/week-18-final.md",
        [1, 1, 1],
        [0, 1, 1],
        [0, 0, 0],
    ),
    ("04_send/CONTEXT.md", [2, 2, 2], [0, 0, 0], [0, 0, 0]),
    (
        "04_send/output/week-18-sent.md",
        [0, 0, 0],
        [1, 1, 1],
        [0, 0, 0],
    ),
    ("04_send/replies.md", [1, 1, 1], [1, 1, 1], [0, 0, 0]),
    ("04_send/send-log.md", [0, 1, 1], [1, 1, 1], [0, 0, 0]),
    ("04_send/subject-lines.md", [1, 2, 2], [0, 1, 1], [0, 0, 0]),
    ("CLAUDE.md", [0, 0, 1], [0, 0, 1], [0, 0, 0]),
    ("CONTEXT.md", [4, 5, 5], [0, 0, 1], [0, 0, 0]),
    ("plant-check", [0, 0, 0], [0, 0, 0], [0, 1, 1]),
    ("references/audience.md", [1, 2, 2], [0, 0, 1], [0, 0, 0]),
    ("references/house-style.md", [0, 0, 0], [0, 1, 1], [0, 0, 0]),
    ("references/past-topics.md", [1, 1, 1], [0, 0, 0], [0, 0, 0]),
    ("references/plant-names.md", [0, 1, 1], [0, 0, 1], [0, 0, 0]),
    (
        "references/season-calendar.md",
        [2, 3, 3],
        [0, 0, 1],
        [0, 0, 0],
    ),
    ("references/sources.md", [0, 0, 1], [0, 0, 0], [0, 0, 0]),
    ("references/voice.md", [2, 4, 4], [0, 0, 1], [0, 0, 0]),
    ("tidy-draft", [0, 0, 0], [0, 0, 0], [2, 3, 3]),
];

fn demo(home: &Path, now: SystemTime) -> Graph {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("example");
    let workspace = set_up_demo(&example, home, now).unwrap();
    let mut reader = Reader::new(home, &home.join("cache.json"));
    reader.update();
    let mut scanner = Scanner::new(Roots::new(home, &[workspace], true));
    let mut graph = scanner.scan();
    let now = now.duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    scanner.weigh(&mut graph, Some(&reader.uses()), now);
    graph
}

fn check(graph: &Graph) {
    assert_eq!(graph.notes.len(), 37, "32 pages, 2 skills and 3 of memory");
    assert_eq!(
        graph.groups,
        [
            "garden-letter",
            "01_gather",
            "02_draft",
            "03_edit",
            "04_send",
            "references",
            "Skills",
            "Memory"
        ]
    );
    assert_eq!(
        graph.notes[graph.main.unwrap()].id,
        "~/garden-letter/CLAUDE.md"
    );

    let mut left: BTreeMap<usize, &Count> = USED
        .iter()
        .map(|count| {
            let end = match count.0.strip_suffix(".md") {
                Some(_) => format!("garden-letter/{}", count.0),
                None => format!("skills/{}/SKILL.md", count.0),
            };
            (at(graph, &end), count)
        })
        .collect();
    for (i, note) in graph.notes.iter().enumerate() {
        let (_, read, edit, skill) = left.remove(&i).unwrap_or(&("", [0; 3], [0; 3], [0; 3]));
        let used = (&note.used.read, &note.used.edit, &note.used.skill);
        assert_eq!(used, (read, edit, skill), "{}", note.id);
    }

    let fix: Vec<_> = graph
        .fix
        .iter()
        .map(|f| (f.kind, f.title.as_str(), f.sessions))
        .collect();
    assert_eq!(
        fix,
        [
            ("twin", "voice and voice-notes", 4),
            ("missing", "~/garden-letter/references/frost-table.md", 3),
            ("link", "~/garden-letter/references/word-list.md", 2),
        ]
    );
}

#[test]
fn the_demo_shows_what_was_planted() {
    let dir = tempfile::tempdir().unwrap();
    check(&demo(&dir.path().join("demo"), SystemTime::now()));
}

#[test]
fn the_demo_is_the_same_on_any_day_and_at_any_hour() {
    let dir = tempfile::tempdir().unwrap();
    // 1 March 2028, one second before midnight: the days before it cross a leap day.
    for seconds in [1_835_567_999, 1_835_568_000, 1_798_761_600] {
        check(&demo(dir.path(), UNIX_EPOCH + Duration::from_secs(seconds)));
    }
}

#[test]
fn a_second_start_empties_the_folder_first() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("a home with \"quotes\"");
    demo(&home, SystemTime::now());
    put(&home, "garden-letter/mine.md", "x");
    check(&demo(&home, SystemTime::now()));
}

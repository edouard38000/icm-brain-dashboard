//! Rules the reference reader and the page renderer keep on text they don't control.

use std::fs;
use std::path::{Path, PathBuf};

use ephyra::prelude::*;
use icm_brain_dashboard::{Reader, Ref, day, extract, files_of, moment, render};
use serde_json::json;

const PARTS: &[&str] = &[
    "[",
    "]",
    "(",
    ")",
    "[[",
    "]]",
    "`",
    "```",
    "<",
    ">",
    "<script>",
    "|",
    "\n",
    "\n\n",
    " ",
    "#",
    "%",
    "%2",
    "%20",
    "~/",
    "../",
    "/",
    "a.md",
    "é",
    "🧠",
    "---\n",
    "javascript:",
    "http://x",
    "sk-",
    "KEY=",
    "\\",
    "*",
    "&",
];

fn text(g: &mut Source) -> String {
    let n = g.int(0..=40usize);
    (0..n).map(|_| *g.pick(PARTS)).collect()
}

/// Any text at all is read and rendered without a panic, and never yields a live script.
#[ephyra::test(gen = text)]
fn any_text_is_safe(t: String) -> TestResult {
    extract(&t);
    let html = render(&t, |_| None);
    TestResult::check(
        !html.contains("<script") && !html.contains("href=\"javascript"),
        format!("live script in {html}"),
    )
}

fn name(g: &mut Source) -> String {
    let n = g.int(1..=8usize);
    (0..n)
        .map(|_| *g.pick(&['a', 'b', 'Z', '0', '-', '_']))
        .collect()
}

fn dir_and_file(g: &mut Source) -> (String, String) {
    (name(g), name(g))
}

/// A markdown link written into a page is read back as that link.
#[ephyra::test(gen = dir_and_file)]
fn a_written_link_is_read_back(names: (String, String)) -> TestResult {
    let (dir, file) = names;
    let target = format!("{dir}/{file}.md");
    let refs = extract(&format!("see [it]({target}#part) now"));
    TestResult::check(refs.contains(&Ref::Path(target)), format!("{refs:?}"))
}

const SHELL: &[&str] = &[
    "cat ",
    "sed -n 1p ",
    "cd ",
    "for f in ",
    "; do ",
    "done",
    "'",
    "\"",
    "\\",
    "$",
    "${",
    "}",
    "{",
    ",",
    "<<EOF\n",
    "EOF",
    "\n",
    ">",
    ">>",
    "2>&1",
    "|",
    "&&",
    ";",
    "(",
    ")",
    "#",
    "~/",
    "../",
    "/",
    "a.md",
    " ",
    "=",
    "R=",
    "$R",
    "é",
    "🧠",
    "*",
];

fn command(g: &mut Source) -> String {
    let n = g.int(0..=40usize);
    (0..n).map(|_| *g.pick(SHELL)).collect()
}

/// Any text at all is taken apart without a panic, into full paths with no ".." left.
#[ephyra::test(gen = command)]
fn any_command_is_safe(c: String) -> TestResult {
    let files = files_of(&c, Path::new("/w"), Path::new("/h"));
    let whole = |p: &Path| p.is_absolute() && !p.iter().any(|x| x == "..");
    TestResult::check(files.iter().all(|(p, _)| whole(p)), format!("{files:?}"))
}

fn file_name(g: &mut Source) -> String {
    let n = g.int(1..=10usize);
    let name: String = (0..n)
        .map(|_| {
            *g.pick(&[
                'a', 'Z', '0', ' ', '\'', '"', ';', '|', '&', '(', '#', '>', 'é',
            ])
        })
        .collect();
    format!("n{name}.md")
}

/// A page is found whatever its name, when the command quotes it as a shell wants it.
#[ephyra::test(gen = file_name)]
fn a_quoted_name_is_read_back(name: String) -> TestResult {
    let quoted = format!("'{}'", name.replace('\'', "'\\''"));
    let page = Path::new("/w").join(&name);
    let read = files_of(
        &format!("cd /w && cat {quoted} | head"),
        Path::new("/"),
        Path::new("/h"),
    );
    let written = files_of(
        &format!("echo x > {quoted}"),
        Path::new("/w"),
        Path::new("/h"),
    );
    TestResult::check(
        read == [(page.clone(), false)] && written == [(page, true)],
        format!("{read:?} {written:?}"),
    )
}

/// Rows of a transcript, some broken, and a place to cut the file in two.
fn transcript(g: &mut Source) -> (Vec<String>, usize) {
    let n = g.int(1..=12usize);
    let rows = (0..n)
        .map(|i| {
            let id = format!("t{}", g.int(0..=4usize));
            let page = format!("/x/{}.md", g.pick(&["a", "b", "é"]));
            let at = format!("2026-12-01T10:{i:02}:00.000Z");
            let call = |name: &str, input| json!({"type": "assistant", "timestamp": at, "cwd": "/x", "message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}});
            match g.int(0..=5usize) {
                0 => call("Read", json!({"file_path": page})).to_string(),
                1 => call("Bash", json!({"command": format!("cat {page} >> b.md")})).to_string(),
                2 => call("Skill", json!({"skill": "trim"})).to_string(),
                3 => json!({"type": "user", "timestamp": at, "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "File does not exist."}]}}).to_string(),
                4 => command(g).replace('\n', " ") + "\"tool_use\"",
                _ => json!({"type": "custom-title", "customTitle": page}).to_string(),
            }
        })
        .collect::<Vec<_>>();
    let long: usize = rows.iter().map(|r| r.len() + 1).sum();
    (rows, g.int(0..=long))
}

/// A transcript read while it grows says the same as one read when it is done.
#[ephyra::test(gen = transcript)]
fn reading_in_two_parts_is_reading_at_once(t: (Vec<String>, usize)) -> TestResult {
    let (rows, cut) = t;
    let text: Vec<u8> = rows
        .iter()
        .flat_map(|r| format!("{r}\n").into_bytes())
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let home = |name: &str| -> PathBuf {
        let home = dir.path().join(name);
        fs::create_dir_all(home.join(".claude/projects/p")).unwrap();
        home
    };
    let (whole, grown) = (home("whole"), home("grown"));
    let page = |home: &Path| home.join(".claude/projects/p/s.jsonl");
    let reader = |home: &Path| Reader::new(home, &home.join("cache"));
    fs::write(page(&whole), &text).unwrap();
    let mut once = reader(&whole);
    once.update();
    fs::write(page(&grown), &text[..cut]).unwrap();
    let mut twice = reader(&grown);
    twice.update();
    fs::write(page(&grown), &text).unwrap();
    twice.update();
    TestResult::check(
        once.uses() == twice.uses() && once.titles() == twice.titles(),
        format!("{:?}\n{:?}", once.uses(), twice.uses()),
    )
}

/// A time as text, and nothing else, is read as that time.
#[ephyra::test(gen = text)]
fn any_time_is_safe(t: String) -> TestResult {
    let _ = moment(&t);
    TestResult::check(
        moment("2026-12-23T12:18:10.103Z") == Some(1_798_028_290_103)
            && moment("1970-01-01T00:00:00.000Z") == Some(0),
        "a known time",
    )
}

/// A moment within some thousands of years of now.
fn any_moment(g: &mut Source) -> i64 {
    g.int(0..=250_000_000_000_000i64)
}

/// The day of a moment starts at most a day before it, and reads back as itself.
#[ephyra::test(gen = any_moment)]
fn a_day_is_read_back(at: i64) -> TestResult {
    let text = day(at);
    let start = moment(&format!("{text}T00:00:00.000Z"));
    TestResult::check(
        start.is_some_and(|s| (0..86_400_000).contains(&(at - s))),
        format!("{at} gave {text}, which is {start:?}"),
    )
}

#[test]
fn known_days() {
    let days = [
        (0, "1970-01-01"),
        (951_782_399_999, "2000-02-28"),
        (951_782_400_000, "2000-02-29"),
        (1_798_028_290_103, "2026-12-23"),
    ];
    for (at, text) in days {
        assert_eq!(day(at), text);
    }
}

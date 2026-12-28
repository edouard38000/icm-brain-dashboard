//! The made-up workspace of `--demo`, from the templates in `example/`.
//!
//! Transcripts hold full paths and dates, so they are written anew at each start: for this
//! computer, and a few days old.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use walkdir::WalkDir;

use crate::scan::claude_name;
use crate::usage::day;

/// The one workspace in `example/`.
const WORKSPACE: &str = "garden-letter";
/// How far back the days in the templates may go.
const DAYS: i64 = 60;

/// Writes the demo into `home`, which is emptied first, and gives its workspace.
///
/// In the transcripts `{{HOME}}` becomes that folder and `{{day-3}}` the day three days ago.
pub fn set_up(example: &Path, home: &Path, now: SystemTime) -> io::Result<PathBuf> {
    if home.symlink_metadata().is_ok() {
        fs::remove_dir_all(home)?;
    }
    fs::create_dir_all(home)?;
    let home = home.canonicalize()?;
    let workspace = home.join(WORKSPACE);
    copy(&example.join(WORKSPACE), &workspace, now, |_, text| text)?;

    let since = now.duration_since(SystemTime::UNIX_EPOCH);
    let now_ms = since.map_or(0, |d| d.as_millis() as i64);
    let quoted = serde_json::Value::from(home.to_string_lossy()).to_string();
    let path = &quoted[1..quoted.len() - 1];
    let fill = |file: &Path, mut text: String| {
        if file.extension().is_some_and(|e| e == "jsonl") {
            text = text.replace("{{HOME}}", path);
            for ago in 0..=DAYS {
                let date = day(now_ms - ago * 86_400_000);
                text = text.replace(&format!("{{{{day-{ago}}}}}"), &date);
            }
        }
        text
    };
    copy(&example.join("home"), &home, now, fill)?;
    // Claude Code names a project's folder after the full path of the project.
    let projects = home.join(".claude/projects");
    fs::rename(
        projects.join(WORKSPACE),
        projects.join(claude_name(&workspace)),
    )?;
    Ok(workspace)
}

/// Copies the text files under `from`, as if they had changed over the last weeks.
fn copy(
    from: &Path,
    to: &Path,
    now: SystemTime,
    fill: impl Fn(&Path, String) -> String,
) -> io::Result<()> {
    for (i, entry) in WalkDir::new(from)
        .sort_by_file_name()
        .into_iter()
        .enumerate()
    {
        let entry = entry?;
        let place = to.join(entry.path().strip_prefix(from).unwrap_or(entry.path()));
        if entry.file_type().is_dir() {
            fs::create_dir_all(place)?;
            continue;
        }
        fs::write(&place, fill(&place, fs::read_to_string(entry.path())?))?;
        let days = 1 + i as u64 * 7 % 40;
        let changed = now - Duration::from_secs(days * 86_400);
        File::options()
            .write(true)
            .open(&place)?
            .set_modified(changed)?;
    }
    Ok(())
}

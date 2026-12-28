//! What the command line asks for.

use std::ffi::OsString;
use std::path::PathBuf;

/// Shown by `--help`.
pub const HELP: &str = "\
Shows your folders of notes for Claude Code as a table, a brain and a galaxy, with the links
between the notes and what your Claude Code sessions really read. Read only, on this computer only.

Usage: icm-brain-dashboard [options] [folder ...]

Each folder is one workspace. Without a folder it shows the current one.
Your skills (~/.claude/skills) and Claude's memory (~/.claude/projects/*/memory) are added.

Options:
  --no-claude    Leave the skills and the memory out (sessions still count)
  --port N       Serve on port N (default 4777)
  --brain        Open the brain first, not the table
  --galaxy       Open the galaxy first, not the table
  --no-open      Don't open the browser
  --scan         Print everything as JSON and stop
  --home DIR     Use DIR in place of your home folder
  --demo         Show a made-up workspace with made-up sessions
  -h, --help     Show this text
  -V, --version  Show the version";

const PORT: u16 = 4777;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub folders: Vec<PathBuf>,
    pub home: Option<PathBuf>,
    /// Whether the skills and the memory are shown.
    pub claude: bool,
    pub port: u16,
    /// The page to open first, or None to leave the browser alone.
    pub open: Option<&'static str>,
    pub scan: bool,
    pub demo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wish {
    Help,
    Version,
    Run(Args),
}

/// Reads the words after the program's name. The error is a sentence for the user.
pub fn parse(words: impl IntoIterator<Item = OsString>) -> Result<Wish, String> {
    let mut args = Args {
        folders: Vec::new(),
        home: None,
        claude: true,
        port: PORT,
        open: Some(""),
        scan: false,
        demo: false,
    };
    let mut quiet = false;
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        let text = word.to_string_lossy();
        if !text.starts_with('-') {
            args.folders.push(word.into());
            continue;
        }
        match text.as_ref() {
            "-h" | "--help" => return Ok(Wish::Help),
            "-V" | "--version" => return Ok(Wish::Version),
            "--no-claude" => args.claude = false,
            "--no-open" => quiet = true,
            "--brain" => args.open = Some("brain"),
            "--galaxy" => args.open = Some("galaxy"),
            "--scan" => args.scan = true,
            "--demo" => args.demo = true,
            "--port" => {
                let port = words.next().and_then(|w| w.to_str()?.parse().ok());
                args.port = port
                    .filter(|&p| p != 0)
                    .ok_or("--port needs a number from 1 to 65535")?;
            }
            "--home" => args.home = Some(words.next().ok_or("--home needs a folder")?.into()),
            _ => return Err(format!("There is no option {text}")),
        }
    }
    if args.demo && (args.home.is_some() || !args.folders.is_empty()) {
        return Err("--demo brings its own folders: leave out --home and the folders".into());
    }
    if quiet {
        args.open = None;
    }
    Ok(Wish::Run(args))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ephyra::prelude::*;

    fn read(line: &str) -> Result<Wish, String> {
        parse(line.split_whitespace().map(OsString::from))
    }

    fn run(line: &str) -> Args {
        match read(line) {
            Ok(Wish::Run(args)) => args,
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn folders_and_options_come_in_any_order() {
        let args = run("notes --port 5000 --no-claude --galaxy other --home /h");
        assert_eq!(args.folders, [PathBuf::from("notes"), "other".into()]);
        assert_eq!(
            (args.port, args.claude, args.open, args.home),
            (5000, false, Some("galaxy"), Some("/h".into()))
        );
    }

    #[test]
    fn without_options_it_opens_the_table_with_the_skills_and_the_memory() {
        let args = run("");
        assert_eq!(
            (args.port, args.claude, args.open, args.scan, args.demo),
            (4777, true, Some(""), false, false)
        );
        assert_eq!(run("--no-open --brain").open, None);
    }

    #[test]
    fn a_wrong_command_line_is_refused() {
        for line in [
            "--prot 1",
            "--port",
            "--port x",
            "--port 0",
            "--port 70000",
            "--home",
            "--demo notes",
            "--demo --home /h",
        ] {
            assert!(read(line).is_err(), "{line}");
        }
        assert_eq!(read("--help --prot"), Ok(Wish::Help));
        assert_eq!(read("notes -V"), Ok(Wish::Version));
    }

    fn line(g: &mut Source) -> Vec<&'static str> {
        let words = [
            "--port",
            "--home",
            "--demo",
            "--scan",
            "--no-open",
            "--brain",
            "-",
            "--",
            "7",
            "é",
            "",
        ];
        (0..g.int(0..=6usize)).map(|_| *g.pick(&words)).collect()
    }

    /// Every option in the help text is known, and no line of words makes it stop short.
    #[ephyra::test(gen = line)]
    fn any_line_is_run_or_refused(line: Vec<&'static str>) -> TestResult {
        let ok = match parse(line.iter().map(OsString::from)) {
            Ok(Wish::Run(args)) => args.port != 0,
            Ok(_) => false,
            Err(why) => !why.is_empty(),
        };
        TestResult::check(ok, format!("{line:?}"))
    }

    #[test]
    fn the_help_names_every_option_and_no_other() {
        for word in HELP.split_whitespace().filter(|w| w.starts_with("--")) {
            let word = word.trim_end_matches(',');
            let value = match word {
                "--port" => " 1",
                "--home" => " /h",
                _ => "",
            };
            assert!(read(&format!("{word}{value}")).is_ok(), "{word}");
        }
    }
}

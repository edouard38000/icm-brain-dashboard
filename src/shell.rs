//! Which files a shell command reads and writes, as far as its text says.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

/// A part of a command line, quotes already worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word(String),
    /// ">" or ">>": the next word is a file that gets written.
    Into,
    /// ";", "&&", "|", a new line, a bracket: a new command starts.
    End,
}

/// Longest text looked at: a longer one is a program or data, not a command that opens pages.
const LONGEST: usize = 200_000;
const READERS: &[&str] = &[
    "cat", "head", "tail", "less", "more", "bat", "nl", "sed", "awk", "grep", "egrep", "fgrep",
    "rg", "diff", "glow",
];
/// Words that may stand before the command itself.
const BEFORE: &[&str] = &[
    "do", "then", "else", "if", "while", "!", "{", "time", "command", "sudo",
];

/// "path" with its "." and ".." worked out, without touching the disk.
pub(crate) fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// "path" as a full one, from "cwd" when it is relative.
pub(crate) fn full(path: &str, cwd: &Path, home: &Path) -> PathBuf {
    if path == "~" {
        return home.to_owned();
    }
    match path.strip_prefix("~/") {
        Some(rest) => tidy(&home.join(rest)),
        None => tidy(&cwd.join(path)),
    }
}

/// Puts the known variables into "text". Unknown ones stay as written.
fn fill_in(text: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('$') {
        out.push_str(before);
        let braced = after.strip_prefix('{');
        let body = braced.unwrap_or(after);
        let end = body
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(body.len());
        let (name, mut tail) = body.split_at(end);
        if braced.is_some() {
            tail = tail.strip_prefix('}').unwrap_or(tail);
        }
        match vars.get(name) {
            Some(value) => {
                out.push_str(value);
                rest = tail;
            }
            None => {
                out.push('$');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn tokens(command: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    // Ends of the "<<EOF" texts that start after this line.
    let mut texts: Vec<String> = Vec::new();
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                let word = word.get_or_insert_default();
                word.extend(chars.by_ref().take_while(|&c| c != '\''));
            }
            '"' => {
                let word = word.get_or_insert_default();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => word.extend(chars.next()),
                        c => word.push(c),
                    }
                }
            }
            '\\' => match chars.next() {
                Some('\n') | None => {}
                Some(c) => word.get_or_insert_default().push(c),
            },
            '#' if word.is_none() => while chars.next_if(|&c| c != '\n').is_some() {},
            '<' if chars.peek() == Some(&'<') => {
                out.extend(word.take().map(Token::Word));
                chars.next();
                chars.next_if_eq(&'-');
                while chars.next_if_eq(&' ').is_some() {}
                let mut end = String::new();
                while let Some(c) = chars.next_if(|c| !c.is_whitespace() && !";|&)<>".contains(*c))
                {
                    end.push(c);
                }
                let end = end.trim_matches(['\'', '"', '\\']);
                if !end.is_empty() {
                    texts.push(end.to_owned());
                }
            }
            '>' => {
                // "2>" and "&>": the number is not a word of its own.
                if word
                    .as_deref()
                    .is_some_and(|w| w.len() > 1 || !w.chars().all(|c| c.is_ascii_digit()))
                {
                    out.extend(word.take().map(Token::Word));
                }
                word = None;
                chars.next_if_eq(&'>');
                if chars.next_if_eq(&'&').is_none() {
                    out.push(Token::Into);
                }
            }
            '\n' | ';' | '|' | '&' | '(' | ')' => {
                out.extend(word.take().map(Token::Word));
                out.push(Token::End);
                if c == '\n' {
                    for end in std::mem::take(&mut texts) {
                        loop {
                            let mut any = false;
                            let line: String = chars
                                .by_ref()
                                .inspect(|_| any = true)
                                .take_while(|&c| c != '\n')
                                .collect();
                            if !any || line.trim() == end {
                                break;
                            }
                        }
                    }
                }
            }
            c if c.is_whitespace() || c == '<' => out.extend(word.take().map(Token::Word)),
            c => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word.map(Token::Word));
    out.push(Token::End);
    out
}

/// "a{b,c}d" as "abd" and "acd"; one pair of braces is enough here.
fn braces(word: &str) -> Vec<String> {
    let parts = word
        .split_once('{')
        .filter(|(before, _)| !before.ends_with('$'))
        .and_then(|(a, rest)| Some((a, rest.split_once('}')?)))
        .filter(|(_, (middle, _))| middle.contains(','));
    match parts {
        Some((a, (middle, b))) => middle.split(',').map(|m| format!("{a}{m}{b}")).collect(),
        None => vec![word.to_owned()],
    }
}

fn is_name(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The files a command opens, as full paths, and whether it writes them. Only files it names:
/// what a "*" or a script inside it would open stays unknown.
pub fn files_of(command: &str, cwd: &Path, home: &Path) -> Vec<(PathBuf, bool)> {
    let mut out = Vec::new();
    if command.len() > LONGEST {
        return out;
    }
    let mut cwd = cwd.to_owned();
    let mut vars = HashMap::from([("HOME".to_owned(), home.to_string_lossy().into_owned())]);
    // "for f in a b": what $f stands for, one after the other.
    let mut each: Option<(String, Vec<String>)> = None;
    for part in tokens(command).split(|t| *t == Token::End) {
        let mut words: Vec<String> = Vec::new();
        let mut into: Vec<String> = Vec::new();
        let mut next_is_into = false;
        for token in part {
            match token {
                Token::Into => next_is_into = true,
                Token::Word(w) if next_is_into => {
                    into.push(fill_in(w, &vars));
                    next_is_into = false;
                }
                Token::Word(w) => words.push(fill_in(w, &vars)),
                Token::End => unreachable!("split on it"),
            }
        }
        let mut words = &words[..];
        while let Some((first, rest)) = words.split_first() {
            if let Some((name, value)) = first.split_once('=').filter(|(n, _)| is_name(n)) {
                vars.insert(name.to_owned(), value.to_owned());
            } else if !BEFORE.contains(&first.as_str()) {
                break;
            }
            words = rest;
        }
        let paths = |word: &str| -> Vec<PathBuf> {
            let all = match &each {
                Some((name, values)) if word.contains('$') => values
                    .iter()
                    .map(|v| fill_in(word, &HashMap::from([(name.clone(), v.clone())])))
                    .collect(),
                _ => vec![word.to_owned()],
            };
            all.iter()
                .flat_map(|w| braces(w))
                .filter(|w| !w.contains(['*', '$', '?', '\n']) && !w.is_empty())
                .map(|w| full(&w, &cwd, home))
                .collect()
        };
        for w in &into {
            out.extend(paths(w).into_iter().map(|p| (p, true)));
        }
        let Some((first, rest)) = words.split_first() else {
            continue;
        };
        let in_place = rest.iter().any(|w| {
            w.starts_with("-i")
                || w == "--in-place"
                || (first == "perl"
                    && w.starts_with('-')
                    && !w.starts_with("--")
                    && w.contains('i'))
        });
        let mut named = rest.iter().filter(|w| !w.starts_with('-'));
        match first.rsplit('/').next().unwrap_or(first) {
            "cd" => {
                if let Some(to) = rest.first().and_then(|w| paths(w).into_iter().next()) {
                    cwd = to;
                }
            }
            "for" if rest.get(1).is_some_and(|w| w == "in") => {
                each = Some((
                    rest[0].clone(),
                    rest[2..].iter().flat_map(|w| braces(w)).collect(),
                ));
            }
            "tee" => out.extend(named.flat_map(|w| paths(w)).map(|p| (p, true))),
            "cp" | "mv" => {
                out.extend(
                    named
                        .next_back()
                        .into_iter()
                        .flat_map(|w| paths(w))
                        .map(|p| (p, true)),
                );
            }
            "sed" | "perl" if in_place => {
                out.extend(named.flat_map(|w| paths(w)).map(|p| (p, true)));
            }
            name if READERS.contains(&name) => {
                out.extend(named.flat_map(|w| paths(w)).map(|p| (p, false)));
            }
            _ => {}
        }
    }
    out
}

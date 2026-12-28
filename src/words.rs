//! The words of the pages: for the search, and to find pages that say the same.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// A page's words, counted, and its runs of eight words as numbers.
#[derive(Debug, Default)]
pub(crate) struct Words {
    count: HashMap<String, u32>,
    total: usize,
    pub(crate) runs: HashSet<u64>,
}

/// Words that say nothing about what is looked for.
const EMPTY: &[&str] = &[
    "a", "about", "again", "all", "also", "am", "an", "and", "any", "are", "as", "at", "be",
    "been", "but", "by", "can", "could", "did", "do", "does", "for", "from", "get", "give", "had",
    "has", "have", "he", "her", "here", "him", "his", "how", "i", "if", "in", "is", "it", "its",
    "just", "know", "let", "like", "me", "my", "no", "not", "of", "ok", "on", "or", "our", "out",
    "please", "she", "should", "so", "some", "that", "the", "their", "them", "then", "there",
    "they", "this", "to", "u", "up", "us", "was", "we", "were", "what", "when", "where", "which",
    "who", "why", "will", "with", "would", "yes", "you", "your",
];

/// "Subtitles" and "subtitle" are one word here.
fn stem(word: &str) -> String {
    let word = word.to_lowercase();
    match word.strip_suffix('s') {
        Some(one) if one.len() > 2 && !one.ends_with('s') => one.to_owned(),
        _ => word,
    }
}

fn split(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(stem)
}

fn asked(query: &str) -> Vec<String> {
    let all: Vec<_> = split(query).collect();
    let mut useful: Vec<_> = all
        .iter()
        .filter(|w| !EMPTY.contains(&w.as_str()))
        .cloned()
        .collect();
    useful.dedup();
    if useful.is_empty() { all } else { useful }
}

impl Words {
    pub(crate) fn of(text: &str) -> Self {
        let all: Vec<String> = split(text).collect();
        let runs = all
            .windows(8)
            .map(|run| {
                let mut hash = DefaultHasher::new();
                run.hash(&mut hash);
                hash.finish()
            })
            .collect();
        let mut count = HashMap::new();
        for w in &all {
            *count.entry(w.clone()).or_default() += 1;
        }
        Self {
            count,
            total: all.len(),
            runs,
        }
    }

    /// How often "word" is there; a word still being typed counts by its start.
    fn times(&self, word: &str, part: bool) -> f64 {
        let whole = self.count.get(word).copied().unwrap_or(0);
        if whole > 0 || !part || word.len() < 2 {
            return f64::from(whole);
        }
        f64::from(
            self.count
                .iter()
                .filter(|(w, _)| w.starts_with(word))
                .map(|(_, n)| n)
                .sum::<u32>(),
        )
    }
}

pub(crate) struct Index<'a> {
    pub(crate) words: Vec<&'a Words>,
}

impl Index<'_> {
    /// The best eight pages, by BM25 over their text; a word in the name or path weighs more, and
    /// between equals the page that sessions use wins. "of" gives a page's name and its sessions.
    pub(crate) fn search(&self, query: &str, of: impl Fn(usize) -> (String, u32)) -> Vec<usize> {
        let asked = asked(query);
        let pages = self.words.len() as f64;
        let usual = self.words.iter().map(|w| w.total).sum::<usize>() as f64 / pages.max(1.0);
        let names: Vec<(Vec<String>, u32)> = (0..self.words.len())
            .map(|i| {
                let (name, sessions) = of(i);
                (split(&name).collect(), sessions)
            })
            .collect();
        let mut score = vec![0.0; self.words.len()];
        for (place, word) in asked.iter().enumerate() {
            let part = place + 1 == asked.len();
            let times: Vec<f64> = self.words.iter().map(|w| w.times(word, part)).collect();
            let named: Vec<bool> = names
                .iter()
                .map(|(name, _)| {
                    name.iter().any(|n| {
                        n == word || part && word.len() > 1 && n.starts_with(word.as_str())
                    })
                })
                .collect();
            let with = times
                .iter()
                .zip(&named)
                .filter(|(t, n)| **t > 0.0 || **n)
                .count() as f64;
            let rare = (1.0 + (pages - with + 0.5) / (with + 0.5)).ln();
            for (i, s) in score.iter_mut().enumerate() {
                let long = 0.25 + 0.75 * self.words[i].total as f64 / usual.max(1.0);
                *s += rare * times[i] * 2.2 / (times[i] + 1.2 * long);
                if named[i] {
                    *s += rare * 1.6;
                }
            }
        }
        let mut best: Vec<usize> = (0..score.len()).filter(|&i| score[i] > 0.0).collect();
        for &i in &best {
            score[i] *= 1.0 + 0.06 * f64::from(names[i].1).ln_1p();
        }
        best.sort_by(|&a, &b| score[b].total_cmp(&score[a]).then(a.cmp(&b)));
        best.truncate(8);
        best
    }
}

/// The line of "text" that holds most of what was asked, at most 160 letters of it.
pub(crate) fn best_line(text: &str, query: &str) -> String {
    let asked = asked(query);
    let held = |line: &str| {
        let words: HashSet<String> = split(line).collect();
        asked.iter().filter(|a| words.contains(*a)).count()
    };
    let best = text
        .lines()
        .map(|l| (held(l), l))
        .filter(|(n, _)| *n > 0)
        .reduce(|a, b| if b.0 > a.0 { b } else { a });
    let line = best
        .map_or("", |(_, l)| l)
        .trim_matches(|c: char| c.is_whitespace() || "#-*|>".contains(c));
    let first = asked
        .iter()
        .filter_map(|a| line.to_lowercase().find(a.as_str()))
        .min()
        .unwrap_or(0);
    let skip = line
        .to_lowercase()
        .get(..first)
        .map_or(0, |s| s.chars().count())
        .saturating_sub(40);
    line.chars().skip(skip).take(160).collect()
}

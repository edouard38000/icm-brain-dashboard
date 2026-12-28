//! What more than one test file uses.
#![allow(dead_code)]

use std::fs;
use std::path::Path;

use icm_brain_dashboard::Graph;

pub fn put(home: &Path, path: &str, text: &str) {
    let file = home.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// The place of the one note whose path ends like this.
pub fn at(graph: &Graph, end: &str) -> usize {
    let mut found = (0..graph.notes.len()).filter(|&i| graph.notes[i].id.ends_with(end));
    let place = found.next().unwrap_or_else(|| panic!("no note {end}"));
    assert_eq!(found.next(), None, "more than one note {end}");
    place
}

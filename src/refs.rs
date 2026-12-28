//! What a page points at: its markdown links, `[[wiki]]` links and path mentions.

use percent_encoding::percent_decode_str;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

/// One thing a page points at, as written. Whether it is a page is the scanner's to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ref {
    /// A path from a markdown link or a mention, without `#part` and decoded.
    Path(String),
    /// The name inside `[[name]]`.
    Wiki(String),
}

pub(crate) fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
}

/// Whether a link says which program opens it, as "https:" and "mailto:" do.
fn has_scheme(link: &str) -> bool {
    link.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    })
}

/// A link target as a path, or None when it points outside the disk.
pub(crate) fn link_path(target: &str) -> Option<String> {
    let path = target.split('#').next().unwrap_or("");
    if path.is_empty() || path.starts_with("//") || has_scheme(path) {
        return None;
    }
    Some(percent_decode_str(path).decode_utf8_lossy().into_owned())
}

/// Every reference in `text`, repeats included.
pub fn extract(text: &str) -> Vec<Ref> {
    let mut refs = Vec::new();
    for event in Parser::new_ext(text, options()) {
        match event {
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) if link_type != LinkType::Email => {
                refs.extend(link_path(&dest_url).map(Ref::Path));
            }
            Event::Code(code) if code.contains(' ') => refs.push(Ref::Path(code.trim().into())),
            _ => {}
        }
    }
    let mut rest = text;
    while let Some((_, after)) = rest.split_once("[[") {
        let Some((name, tail)) = after.split_once("]]") else {
            break;
        };
        if name.contains('\n') || name.contains("[[") {
            rest = after;
            continue;
        }
        let name = name.split(['|', '#']).next().unwrap_or("").trim();
        if !name.is_empty() {
            refs.push(Ref::Wiki(name.into()));
        }
        rest = tail;
    }
    let stops = |c: char| c.is_whitespace() || "()[]<>{}\"'`,;:|*#“”‘’…".contains(c);
    for word in text.split(stops) {
        // A web address loses its scheme at the colon: what is left starts with "//".
        let word = word
            .trim_start_matches('@')
            .trim_end_matches(['.', '!', '?']);
        if (word.contains('/') || word.ends_with(".md")) && !word.starts_with("//") {
            refs.push(Ref::Path(word.into()));
        }
    }
    refs
}

/// The links a reader could click, and the full paths to pages in "code". Text in code blocks is an
/// example, not a link.
pub(crate) fn links_of(text: &str) -> Vec<String> {
    let mut links = Vec::new();
    for event in Parser::new_ext(text, options()) {
        match event {
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) if link_type != LinkType::Email => {
                links.extend(link_path(&dest_url));
            }
            Event::Code(code) if code.starts_with("~/") && code.ends_with(".md") => {
                links.push(code.trim_end_matches('/').to_owned());
            }
            _ => {}
        }
    }
    links.sort();
    links.dedup();
    links
}

const KEY_STARTS: &[&str] = &[
    "sk-",
    "sk_",
    "ghp_",
    "gho_",
    "github_pat_",
    "xox",
    "AKIA",
    "AIza",
    "hf_",
    "glpat-",
    "eyJ",
];
const KEY_NAMES: &[&str] = &["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD"];

/// Hides what looks like a key or token, so the reader never shows one.
pub fn hide_secrets(text: &str) -> String {
    let is_word = |c: char| c.is_ascii_alphanumeric() || "_-./+=".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
        let (word, tail) = rest.split_at(end);
        let named = word.split_once('=').filter(|(name, value)| {
            let name = name.to_ascii_uppercase();
            value.len() >= 12 && KEY_NAMES.iter().any(|k| name.ends_with(k))
        });
        if let Some((name, _)) = named {
            out.push_str(name);
            out.push_str("=[hidden]");
        } else if word.len() >= 20 && KEY_STARTS.iter().any(|k| word.starts_with(k)) {
            out.push_str("[hidden]");
        } else {
            out.push_str(word);
        }
        let next = tail.chars().next().map_or(0, char::len_utf8);
        out.push_str(&tail[..next]);
        rest = &tail[next..];
    }
    out
}

/// `text` as HTML for the reader. Raw HTML shows as text, pictures as their alt text, and a link
/// stays live only when it is a web address or `note_of` knows the page.
pub fn render(text: &str, note_of: impl Fn(&str) -> Option<usize>) -> String {
    let text = hide_secrets(text);
    let mut in_meta = false;
    let events = Parser::new_ext(&text, options()).filter_map(|event| {
        match &event {
            Event::Start(Tag::MetadataBlock(_)) => in_meta = true,
            Event::End(TagEnd::MetadataBlock(_)) => {
                in_meta = false;
                return None;
            }
            _ => {}
        }
        if in_meta {
            return None;
        }
        Some(match event {
            Event::Html(html) | Event::InlineHtml(html) => Event::Text(html),
            Event::Start(Tag::Image { .. }) => Event::Start(Tag::Emphasis),
            Event::End(TagEnd::Image) => Event::End(TagEnd::Emphasis),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }) => {
                let web = dest_url.starts_with("https://") || dest_url.starts_with("http://");
                let dest_url = match link_path(&dest_url).and_then(|p| note_of(&p)) {
                    Some(note) => format!("#note/{note}").into(),
                    None if web => dest_url,
                    None => "#".into(),
                };
                let link_type = if link_type == LinkType::Email {
                    LinkType::Inline
                } else {
                    link_type
                };
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    id,
                })
            }
            other => other,
        })
    });
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, events);
    html
}

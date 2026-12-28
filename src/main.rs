//! `icm-brain-dashboard`: serves the pages on 127.0.0.1 and opens them in the browser.

mod args;

use std::ffi::OsStr;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use icm_brain_dashboard::{Care, Graph, Reader, Roots, Scanner, Use, hide_secrets, set_up_demo};
use percent_encoding::percent_decode_str;
use serde_json::json;
use std::collections::HashMap;
use tiny_http::{Header, Method, Request, Response, Server};

use args::{Args, Wish};

/// Page requests closer together than this share one scan. No page open means no scans at all.
const FRESH: Duration = Duration::from_secs(2);

/// Sessions write all the time: their transcripts are read on this often, while a page is open.
const SESSIONS: Duration = Duration::from_secs(20);
/// What was read is kept for the next start this often.
const KEEP: Duration = Duration::from_secs(600);

const PAGE: &str = "text/html; charset=utf-8";
const SCRIPT: &str = "text/javascript; charset=utf-8";
const STYLE: &str = "text/css; charset=utf-8";
const JSON: &str = "application/json";
const FONT: &str = "font/woff2";
/// The three pages and their parts, kept inside the program: address, kind, content.
const FILES: [(&str, &str, &[u8]); 12] = [
    ("/", PAGE, include_bytes!("../web/table.html")),
    ("/brain", PAGE, include_bytes!("../web/brain.html")),
    ("/galaxy", PAGE, include_bytes!("../web/galaxy.html")),
    ("/table.js", SCRIPT, include_bytes!("../web/table.js")),
    ("/brain.js", SCRIPT, include_bytes!("../web/brain.js")),
    ("/galaxy.js", SCRIPT, include_bytes!("../web/galaxy.js")),
    ("/notes.js", SCRIPT, include_bytes!("../web/notes.js")),
    ("/gl.js", SCRIPT, include_bytes!("../web/gl.js")),
    ("/style.css", STYLE, include_bytes!("../web/style.css")),
    ("/galaxy.css", STYLE, include_bytes!("../web/galaxy.css")),
    (
        "/jbm-400.woff2",
        FONT,
        include_bytes!("../web/jbm-400.woff2"),
    ),
    (
        "/jbm-700.woff2",
        FONT,
        include_bytes!("../web/jbm-700.woff2"),
    ),
];

struct State {
    scanner: Scanner,
    /// The version of the pages alone, before the sessions were counted in.
    pages: String,
    graph: Option<Graph>,
    care: Care,
    json: String,
    at: Option<Instant>,
    /// None until the transcripts were read once.
    uses: Option<Vec<Use>>,
    titles: HashMap<String, String>,
    /// New uses came in since the last count.
    fresh: bool,
    counted: Option<Instant>,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

impl State {
    fn new(scanner: Scanner) -> Self {
        Self {
            scanner,
            pages: String::new(),
            graph: None,
            care: Care::default(),
            json: String::new(),
            at: None,
            uses: None,
            titles: HashMap::new(),
            fresh: false,
            counted: None,
        }
    }

    fn refresh(&mut self) {
        if self.at.is_some_and(|at| at.elapsed() < FRESH) && !self.fresh {
            return;
        }
        let mut graph = self.scanner.scan();
        // The spans move on with the clock, so an old count goes stale by itself.
        let stale = self.counted.is_none_or(|at| at.elapsed() > KEEP);
        if graph.version != self.pages || self.fresh || stale {
            self.pages.clone_from(&graph.version);
            self.care = self.scanner.weigh(&mut graph, self.uses.as_deref(), now());
            self.json = serde_json::to_string(&graph).expect("a graph is plain data");
            self.graph = Some(graph);
            self.fresh = false;
            self.counted = Some(Instant::now());
        }
        self.at = Some(Instant::now());
    }

    fn version(&self) -> &str {
        self.graph.as_ref().map_or("", |g| &g.version)
    }

    fn visits(&self, note: usize) -> String {
        let rows: Vec<_> = self
            .care
            .visits(note)
            .into_iter()
            .map(|v| {
                let title = self.titles.get(&v.session).map(|t| hide_secrets(t));
                json!({ "title": title, "session": v.session, "at": v.at, "kinds": v.kinds })
            })
            .collect();
        json!(rows).to_string()
    }

    fn search(&self, query: &str) -> String {
        let hits = self.graph.as_ref().map(|g| self.scanner.search(g, query));
        let rows: Vec<_> = hits
            .into_iter()
            .flatten()
            .map(|(note, line)| json!({ "note": note, "line": line }))
            .collect();
        json!(rows).to_string()
    }
}

/// Reads the transcripts on, at the start and then while a page asks for the graph.
fn follow_sessions(mut reader: Reader, state: &Mutex<State>, wanted: &AtomicBool) {
    let mut kept = Instant::now();
    let mut unkept = false;
    let mut first = true;
    loop {
        if first || wanted.swap(false, Ordering::Relaxed) {
            let pass = reader.update();
            if first || pass.changed > 0 {
                let (uses, titles) = (reader.uses(), reader.titles());
                let mut state = state.lock().unwrap();
                (state.uses, state.titles, state.fresh) = (Some(uses), titles, true);
                unkept = true;
            }
            if unkept && (first || kept.elapsed() > KEEP) {
                if let Err(e) = reader.save() {
                    println!("What was read can't be kept for the next start: {e}");
                }
                (kept, unkept) = (Instant::now(), false);
            }
            first = false;
        }
        std::thread::sleep(SESSIONS);
    }
}

type Reply = Response<Cursor<Vec<u8>>>;

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("a header made of ASCII")
}

fn reply(status: u16, kind: &str, body: impl Into<Vec<u8>>) -> Reply {
    Response::from_data(body)
        .with_status_code(status)
        .with_header(header("Content-Type", kind))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("X-Content-Type-Options", "nosniff"))
        .with_header(header(
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
             font-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'",
        ))
}

fn sent<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

fn answer(request: &Request, port: u16, state: &Mutex<State>, wanted: &AtomicBool) -> Reply {
    // Another website can point its own name at 127.0.0.1; it can't change the Host it sends.
    let hosts = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if !sent(request, "Host").is_some_and(|h| hosts.iter().any(|ok| ok == h)) {
        return reply(
            403,
            "text/plain",
            "This page only answers on this computer.",
        );
    }
    let path = request.url().split('?').next().unwrap_or("");
    let note = |prefix: &str| path.strip_prefix(prefix)?.parse::<usize>().ok();
    let missing = || reply(404, "text/plain", "Not found");
    let file = FILES.iter().find(|(address, ..)| *address == path);
    match request.method() {
        Method::Get => match path {
            _ if file.is_some() => {
                let (_, kind, content) = file.expect("just checked");
                reply(200, kind, *content)
            }
            "/api/graph" => {
                wanted.store(true, Ordering::Relaxed);
                let mut state = state.lock().unwrap();
                state.refresh();
                if request
                    .url()
                    .ends_with(&format!("?have={}", state.version()))
                {
                    return reply(204, "text/plain", "");
                }
                reply(200, JSON, state.json.clone())
            }
            "/api/search" => {
                let query = request.url().split_once("?q=").map_or("", |(_, q)| q);
                let query = query.replace('+', " ");
                let query = percent_decode_str(&query).decode_utf8_lossy();
                reply(200, JSON, state.lock().unwrap().search(&query))
            }
            _ if path.starts_with("/api/visits/") => note("/api/visits/")
                .map_or_else(missing, |n| {
                    reply(200, JSON, state.lock().unwrap().visits(n))
                }),
            _ => note("/api/page/")
                .and_then(|n| state.lock().unwrap().scanner.page(n))
                .map_or_else(missing, |html| reply(200, "text/html; charset=utf-8", html)),
        },
        // The extra header makes a browser refuse this from any other website.
        Method::Post if sent(request, "X-Brain").is_some() => {
            let file = note("/api/open/")
                .and_then(|n| state.lock().unwrap().scanner.file(n).map(PathBuf::from));
            match file.map(|f| open(f.as_os_str())) {
                Some(Ok(())) => reply(200, "text/plain", "Opened"),
                Some(Err(why)) => reply(500, "text/plain", why),
                None => missing(),
            }
        }
        _ => reply(405, "text/plain", "Not allowed"),
    }
}

/// Opens a file or an address with the program the system has for it.
fn open(what: &OsStr) -> Result<(), &'static str> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(unix) {
        "xdg-open"
    } else {
        return Err("Opening files is not supported on this system");
    };
    let mut opener = Command::new(program)
        .arg(what)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "The program that opens files could not be started")?;
    // Some openers stay as long as the program they start: after a while that means it worked.
    for _ in 0..40 {
        match opener.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            _ => return Err("No program could open the file"),
        }
    }
    std::thread::spawn(move || opener.wait());
    Ok(())
}

/// The folder for what this program keeps. A home that was given keeps its own.
fn cache_folder(home: &Path, given: bool) -> PathBuf {
    let shared = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from);
    let folder = if cfg!(target_os = "macos") {
        home.join("Library/Caches")
    } else {
        shared
            .filter(|f| f.is_absolute() && !given)
            .unwrap_or_else(|| home.join(".cache"))
    };
    folder.join("icm-brain-dashboard")
}

/// The folders to show, or why they can't be shown.
fn folders(args: &Args, home: &Path) -> Result<Vec<PathBuf>, String> {
    if args.folders.is_empty() {
        let here = std::env::current_dir().map_err(|e| format!("No current folder: {e}"))?;
        // Everything a computer holds is no workspace, and it would be read again and again.
        if here.parent().is_none() || home.canonicalize().is_ok_and(|h| h == here) {
            return Err(
                "Give a folder of notes, such as: icm-brain-dashboard ~/my-workspace".into(),
            );
        }
        return Ok(vec![here]);
    }
    match args.folders.iter().find(|f| !f.is_dir()) {
        Some(wrong) => Err(format!("{} is not a folder", wrong.display())),
        None => Ok(args.folders.clone()),
    }
}

fn main() -> ExitCode {
    let args = match args::parse(std::env::args_os().skip(1)) {
        Ok(Wish::Run(args)) => args,
        Ok(Wish::Help) => {
            println!("{}", args::HELP);
            return ExitCode::SUCCESS;
        }
        Ok(Wish::Version) => {
            println!("icm-brain-dashboard {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Err(why) => {
            eprintln!("{why}\nSee icm-brain-dashboard --help");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, why)) => {
            eprintln!("{why}");
            ExitCode::from(code)
        }
    }
}

/// Does what was asked. The error is the exit code and a sentence for the user.
fn run(args: &Args) -> Result<(), (u8, String)> {
    let mut home = match &args.home {
        Some(home) if !home.is_dir() => {
            return Err((2, format!("{} is not a folder", home.display())));
        }
        Some(home) => home.clone(),
        None => std::env::home_dir().ok_or((2, "No home folder: give one with --home".into()))?,
    };
    // Before anything is written: a second demo would empty the folder of the first.
    let server = if args.scan {
        None
    } else {
        let port = args.port;
        Some(Server::http(("127.0.0.1", port)).map_err(|e| {
            let next = if port == u16::MAX { port - 1 } else { port + 1 };
            let why = format!(
                "Port {port} can't be used ({e}). If the dashboard already runs, it is at \
                 http://127.0.0.1:{port}/. Otherwise pick another one, such as --port {next}"
            );
            (1, why)
        })?)
    };
    let mut cache = cache_folder(&home, args.home.is_some());
    let folders = if args.demo {
        home = cache.join("demo");
        cache = cache_folder(&home, true);
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("example");
        let workspace = set_up_demo(&example, &home, SystemTime::now()).map_err(|e| {
            let example = example.display();
            (1, format!("The demo could not be made from {example}: {e}"))
        })?;
        vec![workspace]
    } else {
        folders(args, &home).map_err(|why| (2, why))?
    };
    let mut scanner = Scanner::new(Roots::new(&home, &folders, args.claude));
    let mut reader = Reader::new(&home, &cache.join("sessions.json"));
    let Some(server) = server else {
        reader.update();
        let mut graph = scanner.scan();
        scanner.weigh(&mut graph, Some(&reader.uses()), now());
        println!(
            "{}",
            serde_json::to_string_pretty(&graph).expect("plain data")
        );
        return Ok(());
    };
    let url = format!("http://127.0.0.1:{}/", args.port);
    println!("The dashboard is at {url}  (Ctrl-C stops it)");
    if let Some(page) = args.open {
        let page = format!("{url}{page}");
        std::thread::spawn(move || {
            if let Err(why) = open(page.as_ref()) {
                println!("{why}: open {page} yourself");
            }
        });
    }
    serve(&server, args.port, scanner, reader);
    Ok(())
}

fn serve(server: &Server, port: u16, scanner: Scanner, reader: Reader) {
    let state = Mutex::new(State::new(scanner));
    let wanted = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| follow_sessions(reader, &state, &wanted));
        for _ in 0..4 {
            s.spawn(|| {
                while let Ok(request) = server.recv() {
                    let answer = answer(&request, port, &state, &wanted);
                    let _ = request.respond(answer);
                }
            });
        }
    });
}

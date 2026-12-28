//! The program itself: its command line, and what it answers to whom.

mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

use common::put;
use serde_json::Value;

/// The program with a home of its own, so that no test reads or writes the real one.
fn program(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_icm-brain-dashboard"));
    command
        .env("HOME", home)
        .env_remove("XDG_CACHE_HOME")
        .current_dir(home);
    command
}

fn run(home: &Path, args: &[&str]) -> Output {
    program(home).args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A running dashboard, stopped when the test ends.
struct Running {
    child: Child,
    port: u16,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Running {
    fn start(home: &Path, args: &[&str]) -> Self {
        // Asking for port 0 gives one that is free.
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .unwrap()
            .port();
        let child = program(home)
            .args(["--no-open", "--port", &port.to_string()])
            .args(args)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let running = Self { child, port };
        for _ in 0..200 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return running;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("it did not start");
    }

    /// The whole answer to one request, head and body.
    fn ask(&self, method: &str, path: &str, host: &str, more: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\n{more}Content-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        text(&answer)
    }

    fn get(&self, path: &str) -> String {
        self.ask("GET", path, &format!("127.0.0.1:{}", self.port), "")
    }
}

#[test]
fn help_and_version_go_out_and_a_wrong_line_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path();
    let help = run(h, &["--help"]);
    assert!(help.status.success());
    assert!(text(&help.stdout).contains("--no-claude"));
    assert!(text(&run(h, &["-V"]).stdout).starts_with("icm-brain-dashboard "));
    // The home folder itself is no workspace unless it is asked for by name.
    for (args, says) in [
        (&["--prot"][..], "There is no option --prot"),
        (&["none"][..], "none is not a folder"),
        (&["--home", "none"][..], "none is not a folder"),
        (&["--scan"][..], "Give a folder of notes"),
    ] {
        let out = run(h, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(text(&out.stderr).contains(says), "{:?}", text(&out.stderr));
    }
}

#[test]
fn the_current_folder_is_the_workspace_and_home_can_be_another() {
    let dir = tempfile::tempdir().unwrap();
    let h = dir.path();
    put(h, "notes/01_plan/a.md", "x");
    put(h, "other/.claude/skills/sow/SKILL.md", "x");
    let out = program(h)
        .current_dir(h.join("notes"))
        .args(["--scan", "--home"])
        .arg(h.join("other"))
        .output()
        .unwrap();
    let graph: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(graph["groups"], serde_json::json!(["01_plan", "Skills"]));
    assert_eq!(graph["counted"], true);
}

#[test]
fn a_taken_port_is_said_and_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "notes/a.md", "x");
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let out = run(dir.path(), &["--port", &port, "--demo"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("--port"));
    let made = dir.path().read_dir().unwrap().count();
    assert_eq!(made, 1, "nothing was written");
}

#[test]
fn it_answers_its_own_pages_only() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "notes/a.md", "# Beans");
    let server = Running::start(dir.path(), &["notes"]);
    for page in ["/", "/brain", "/galaxy"] {
        let answer = server.get(page);
        assert!(answer.starts_with("HTTP/1.1 200"), "{page}: {answer}");
        for part in [
            "default-src 'none'; script-src 'self'",
            "frame-ancestors 'none'",
            "nosniff",
            "no-store",
        ] {
            assert!(answer.contains(part), "{part} on {page}");
        }
    }
    assert!(server.get("/api/graph").contains("\"id\":\"~/notes/a.md\""));
    assert!(server.get("/api/page/0").contains("<h1>Beans</h1>"));
    assert!(server.get("/api/page/1").starts_with("HTTP/1.1 404"));
    assert!(server.get("/../../notes/a.md").starts_with("HTTP/1.1 404"));

    let own = format!("localhost:{}", server.port);
    for host in ["evil.example", "127.0.0.1", "127.0.0.1:1"] {
        let answer = server.ask("GET", "/api/graph", host, "");
        assert!(answer.starts_with("HTTP/1.1 403"), "{host}: {answer}");
    }
    // Another website can't send the header, so it can't open a file.
    let bare = server.ask("POST", "/api/open/0", &own, "");
    assert!(bare.starts_with("HTTP/1.1 405"), "{bare}");
    let gone = server.ask("POST", "/api/open/9", &own, "X-Brain: 1\r\n");
    assert!(gone.starts_with("HTTP/1.1 404"), "{gone}");
}

#[test]
fn the_demo_runs_and_stays_in_the_cache_folder() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["--demo", "--scan"]);
    let graph: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(graph["notes"].as_array().unwrap().len(), 37);
    assert_eq!(graph["workspaces"], serde_json::json!(["garden-letter"]));
    let cache = if cfg!(target_os = "macos") {
        "Library/Caches"
    } else {
        ".cache"
    };
    let made = dir
        .path()
        .join(cache)
        .join("icm-brain-dashboard/demo/garden-letter/CLAUDE.md");
    assert!(made.is_file());
}

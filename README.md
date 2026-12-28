<a id="readme-top"></a>

[![Contributors][contributors-shield]][contributors-url]
[![Forks][forks-shield]][forks-url]
[![Stargazers][stars-shield]][stars-url]
[![Issues][issues-shield]][issues-url]
[![MIT License][license-shield]][license-url]

<br />
<div align="center">
  <img src="docs/brain.png" alt="The notes of the example workspace drawn as a brain" width="640">

  <h3 align="center">ICM Brain Dashboard</h3>

  <p align="center">
    See which of your context files Claude Code really opens.
    <br />
    <br />
    <a href="#try-it-on-the-example">Try the example</a>
    &middot;
    <a href="https://github.com/edouard38000/icm-brain-dashboard/issues">Report a bug</a>
  </p>
</div>

<details>
  <summary>Table of Contents</summary>
  <ol>
    <li>
      <a href="#about-the-project">About The Project</a>
      <ul>
        <li><a href="#what-it-adds-to-icm">What it adds to ICM</a></li>
        <li><a href="#what-it-cannot-tell-you">What it cannot tell you</a></li>
        <li><a href="#built-with">Built With</a></li>
      </ul>
    </li>
    <li>
      <a href="#getting-started">Getting Started</a>
      <ul>
        <li><a href="#prerequisites">Prerequisites</a></li>
        <li><a href="#installation">Installation</a></li>
        <li><a href="#try-it-on-the-example">Try it on the example</a></li>
      </ul>
    </li>
    <li><a href="#usage">Usage</a></li>
    <li><a href="#privacy">Privacy</a></li>
    <li><a href="#roadmap">Roadmap</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#license">License</a></li>
    <li><a href="#contact">Contact</a></li>
    <li><a href="#acknowledgments">Acknowledgments</a></li>
  </ol>
</details>

## About The Project

[ICM][icm-paper] (Interpretable Context Methodology, by Jake Van Clief and David McDermott) runs an AI agent from plain folders. Numbered folders are the stages of the work, `CLAUDE.md` says what the workspace is, `CONTEXT.md` says which files a stage needs, and the agent loads only those. Everything is markdown that a person can open and edit.

That tells you which files the agent **should** read. It doesn't tell you which ones it **did** read.

This dashboard answers that second question. It reads the session transcripts that Claude Code already keeps on your computer, matches them with your folders, and shows what happened to each page.

### What it adds to ICM

| Question | Where the answer comes from |
| --- | --- |
| Which pages does the agent really open? | Reads, edits and skill loads counted in your transcripts, over 7, 30 and 90 days |
| Which pages has no session opened? | Pages in your folders that no transcript mentions |
| Which pages did a session ask for and not find? | Failed reads in the transcripts |
| Which links between pages are broken? | The markdown itself |
| Which pages say nearly the same thing? | Shared runs of eight words between two pages |
| How is the workspace connected? | The links, drawn as a brain, a galaxy or a table |

This matters in ICM more than elsewhere, because the folders *are* the program. A stage that points at a moved file, or a reference page that nothing loads, fails without an error message. The agent works on without it.

For each problem found, the page gives the evidence and a sentence to paste into Claude Code to fix it. The dashboard never edits your notes.

### What it cannot tell you

- Whether a page **helped**. It counts openings, not usefulness.
- Whether a page is **out of date**.
- That a page nobody opened should be deleted. It may be there for a rare case, or for people.
- Whether ICM saves you tokens. It doesn't measure tokens.
- Anything about other agents. It reads Claude Code transcripts only, and Claude Code deletes old ones, so the counts go back only as far as the transcripts you still have.

It is an independent project. It is not affiliated with ICM's authors or endorsed by them. It also works on any folder of markdown notes that isn't organised the ICM way.

### Built With

* [![Rust][Rust]][Rust-url]
* Plain HTML, CSS, JavaScript and WebGL, with no framework and no build step

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Getting Started

### Prerequisites

* [Rust](https://rustup.rs) 1.88 or newer
* Claude Code, if you want the reading counts. Without transcripts you still get the map, the broken links and the near-duplicates.

### Installation

```sh
git clone https://github.com/edouard38000/icm-brain-dashboard.git
cd icm-brain-dashboard
cargo install --path .
```

### Try it on the example

```sh
cargo run --release -- --demo
```

It opens a small made-up ICM workspace with made-up sessions, so you can look around before you point it at your own notes. It contains, on purpose, one broken link, one page that sessions ask for and that does not exist, and two pages that say nearly the same thing.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Usage

Give it one or more workspace folders. With none, it takes the current folder, unless that is your home folder.

```sh
icm-brain-dashboard ~/work/my-newsletter ~/work/my-course
```

It opens `http://127.0.0.1:4777` in your browser. Ctrl+C stops it.

| Option | What it does |
| --- | --- |
| `--brain`, `--galaxy` | Open that view first, not the table |
| `--no-claude` | Leave your skills (`~/.claude/skills`) and Claude's memory pages out of the map. The sessions still count |
| `--port N` | Serve on another port |
| `--no-open` | Don't open the browser |
| `--scan` | Print everything as JSON and stop |
| `--home DIR` | Use another folder in place of your home folder |
| `--demo` | Show the made-up workspace |

The three views show the same numbers:

| View | Best for |
| --- | --- |
| **Table** (`/`) | Ranking: every page with its counts, and filters for used, not used and needing care |
| **Brain** (`/brain`) | Seeing how much of the workspace is used. The most used pages are orange |
| **Galaxy** (`/galaxy`) | Seeing where the trouble is. The most used pages sit in the middle, the ones needing care are red |

<p align="center">
  <img src="docs/table.png" alt="The table, with the number of sessions that opened each page" width="49%">
  <img src="docs/galaxy.png" alt="The galaxy, with the most used pages in the middle" width="49%">
</p>

Click a page to read it and see which sessions used it. **Fix first** lists the problems found, each with its evidence and the sentence to paste into Claude Code.

What the counts mean:

- **Sessions**: how many sessions read, edited or loaded the page. One session counts once.
- **At start**: pages Claude Code gives a session before you ask anything, such as `CLAUDE.md`. They don't count as use.
- A session that opened more than 100 pages was scanning everything, so its reads are left out.
- A page that a script opens by itself isn't seen.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Privacy

Your transcripts and notes stay on your computer.

- The page is served on `127.0.0.1` only, and refuses requests that come through another name.
- It loads nothing from the internet: the font and the scripts are inside the program.
- It writes one file of its own: a cache with paths, times and session titles, in `~/Library/Caches/icm-brain-dashboard` on macOS and `~/.cache/icm-brain-dashboard` on Linux. You can delete it at any time. `--demo` writes its made-up workspace there too.
- Text that looks like a key or a password is hidden where pages and session titles are shown. That is a safety net, not a guarantee.

Before you share a screenshot, remember that it shows the names of your notes.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Roadmap

There is no fixed plan. Ideas and problems are in the [open issues](https://github.com/edouard38000/icm-brain-dashboard/issues).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Contributing

1. Fork the project and create a branch
2. Make your change, with a test
3. Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`
4. Open a pull request

Don't put your own notes or transcripts in a test or an issue: use the example workspace.

### Top contributors

<a href="https://github.com/edouard38000/icm-brain-dashboard/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=edouard38000/icm-brain-dashboard" alt="Contributors" />
</a>

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## License

Distributed under the MIT License. See `LICENSE`. The JetBrains Mono font files in `web/` keep their own licence, the SIL Open Font License: see `web/FONT-LICENSE.txt`.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Contact

Edouard Meyronin. Please use the [issues](https://github.com/edouard38000/icm-brain-dashboard/issues).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

## Acknowledgments

* **ICM**: Jake Van Clief and David McDermott, [Interpretable Context Methodology: Folder Structure as Agentic Architecture][icm-paper], arXiv 2603.16021 (2026), CC BY 4.0. Their tools are at [RinDig/icm-architect](https://github.com/RinDig/icm-architect) (MIT). This project contains none of their code.
* **The look**: the brain and galaxy views are modelled on [a reel by karby, @karbyvisuals](https://www.instagram.com/reels/DhC7ZFvRny1/). The code here was written from scratch.
* [JetBrains Mono](https://www.jetbrains.com/lp/mono/)
* [Best-README-Template](https://github.com/othneildrew/Best-README-Template)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

[icm-paper]: https://arxiv.org/abs/2603.16021
[contributors-shield]: https://img.shields.io/github/contributors/edouard38000/icm-brain-dashboard.svg?style=for-the-badge
[contributors-url]: https://github.com/edouard38000/icm-brain-dashboard/graphs/contributors
[forks-shield]: https://img.shields.io/github/forks/edouard38000/icm-brain-dashboard.svg?style=for-the-badge
[forks-url]: https://github.com/edouard38000/icm-brain-dashboard/network/members
[stars-shield]: https://img.shields.io/github/stars/edouard38000/icm-brain-dashboard.svg?style=for-the-badge
[stars-url]: https://github.com/edouard38000/icm-brain-dashboard/stargazers
[issues-shield]: https://img.shields.io/github/issues/edouard38000/icm-brain-dashboard.svg?style=for-the-badge
[issues-url]: https://github.com/edouard38000/icm-brain-dashboard/issues
[license-shield]: https://img.shields.io/github/license/edouard38000/icm-brain-dashboard.svg?style=for-the-badge
[license-url]: https://github.com/edouard38000/icm-brain-dashboard/blob/main/LICENSE
[Rust]: https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white
[Rust-url]: https://www.rust-lang.org

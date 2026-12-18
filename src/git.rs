//! Everything Clean Gitty knows about a folder comes from the `git` program the
//! user already has. We shell out (like most git GUIs) so behaviour always
//! matches the command line, hooks run, and SSH keys / credential helpers work.

use anyhow::{Context as _, Result, anyhow, bail};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Separators that never appear in commit metadata.
const US: char = '\u{1f}';
const RS: char = '\u{1e}';

#[derive(Clone, Debug, Default)]
pub struct Identity {
    pub name: String,
    pub email: String,
}

/// How to talk to GitHub for this call: a token (https remotes) and/or an identity
/// to stamp on new saves.
#[derive(Clone, Debug, Default)]
pub struct Auth {
    pub token: Option<String>,
    pub identity: Option<Identity>,
}

fn git_cmd(dir: &Path, auth: Option<&Auth>) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .arg("-c")
        .arg("core.quotepath=off")
        .arg("-c")
        .arg("color.ui=false");
    if let Some(auth) = auth {
        if let Some(token) = &auth.token {
            use base64::Engine as _;
            let basic = base64::engine::general_purpose::STANDARD
                .encode(format!("x-access-token:{token}"));
            // Passed through the environment, not argv, so the token never shows in `ps`.
            cmd.env("GIT_CONFIG_COUNT", "1")
                .env("GIT_CONFIG_KEY_0", "http.https://github.com/.extraheader")
                .env("GIT_CONFIG_VALUE_0", format!("AUTHORIZATION: basic {basic}"));
        }
        if let Some(id) = &auth.identity {
            cmd.env("GIT_AUTHOR_NAME", &id.name)
                .env("GIT_AUTHOR_EMAIL", &id.email)
                .env("GIT_COMMITTER_NAME", &id.name)
                .env("GIT_COMMITTER_EMAIL", &id.email);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

fn run_raw(dir: &Path, auth: Option<&Auth>, args: &[&str]) -> Result<Output> {
    git_cmd(dir, auth)
        .args(args)
        .output()
        .with_context(|| "Couldn't run git. Is Git installed on this computer?")
}

fn run(dir: &Path, args: &[&str]) -> Result<String> {
    run_auth(dir, None, args)
}

fn run_auth(dir: &Path, auth: Option<&Auth>, args: &[&str]) -> Result<String> {
    let out = run_raw(dir, auth, args)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = if err.is_empty() {
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        } else {
            err
        };
        Err(anyhow!(msg))
    }
}

pub fn git_available() -> bool {
    Command::new("git").arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    New,
    Edited,
    Deleted,
    Renamed,
    Conflict,
}

impl ChangeKind {
    pub fn word(self) -> &'static str {
        match self {
            ChangeKind::New => "New",
            ChangeKind::Edited => "Edited",
            ChangeKind::Deleted => "Deleted",
            ChangeKind::Renamed => "Renamed",
            ChangeKind::Conflict => "Needs you",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileChange {
    pub path: String,
    pub kind: ChangeKind,
    pub added: u32,
    pub removed: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Commit {
    pub sha: String,
    pub short: String,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub subject: String,
    /// True when this save exists on GitHub (reachable from a remote branch).
    pub on_remote: bool,
    pub parents: Vec<String>,
}

/// A branch that was already combined into the main line.
#[derive(Clone, Debug)]
pub struct Merged {
    pub name: String,
    /// The save on the main line where it came back in.
    pub merge: String,
    /// Where it split off.
    pub fork: Option<String>,
    /// Its own saves, newest first.
    pub commits: Vec<Commit>,
}

#[derive(Clone, Debug)]
pub struct Branch {
    /// Short name, e.g. `feature/login`.
    pub name: String,
    pub is_current: bool,
    pub is_default: bool,
    /// Exists only on GitHub so far.
    pub remote_only: bool,
    pub has_upstream: bool,
    pub ahead: u32,
    pub behind: u32,
    pub tip: Commit,
    /// Saves on this branch that are not on the main branch, newest first.
    pub own: Vec<Commit>,
    /// Where it split off the main branch.
    pub fork: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub path: PathBuf,
    pub is_repo: bool,
    pub current: Option<String>,
    pub detached: bool,
    pub default_branch: String,
    pub has_remote: bool,
    pub github: Option<(String, String)>,
    pub changes: Vec<FileChange>,
    pub branches: Vec<Branch>,
    /// Recent saves on the main branch, newest first.
    pub mainline: Vec<Commit>,
    pub stashes: u32,
    pub merging: bool,
    pub empty: bool,
    /// Branches recently combined into the main line.
    pub merged: Vec<Merged>,
    /// Every save in the last 30 days, on any branch: (time, author email).
    pub activity: Vec<(i64, String)>,
}

impl Snapshot {
    pub fn current_branch(&self) -> Option<&Branch> {
        self.branches.iter().find(|b| b.is_current)
    }
    pub fn local_only_count(&self) -> u32 {
        self.current_branch()
            .map(|b| if b.has_upstream { b.ahead } else { b.own.len() as u32 })
            .unwrap_or(0)
    }
    pub fn behind_count(&self) -> u32 {
        self.current_branch().map(|b| b.behind).unwrap_or(0)
    }
}

pub fn parse_github(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let rest = url
        .strip_prefix("git@github.com:")
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .or_else(|| url.strip_prefix("https://github.com/"))
        .or_else(|| url.strip_prefix("http://github.com/"))
        .or_else(|| {
            // https://user@github.com/owner/repo
            let i = url.find("@github.com/")?;
            Some(&url[i + "@github.com/".len()..])
        })?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = rest.splitn(2, '/');
    let owner = parts.next()?.to_string();
    let repo = parts.next()?.to_string();
    (!owner.is_empty() && !repo.is_empty()).then_some((owner, repo))
}

fn parse_commits(text: &str) -> Vec<Commit> {
    text.split(RS)
        .filter_map(|rec| {
            let rec = rec.trim_matches(|c| c == '\n' || c == '\r');
            if rec.is_empty() {
                return None;
            }
            let f: Vec<&str> = rec.split(US).collect();
            if f.len() < 7 {
                return None;
            }
            Some(Commit {
                sha: f[0].to_string(),
                short: f[1].to_string(),
                author: f[2].to_string(),
                email: f[3].to_string(),
                time: f[4].parse().unwrap_or(0),
                parents: f[5].split_whitespace().map(String::from).collect(),
                subject: f[6..].join("\u{1f}"),
                on_remote: false,
            })
        })
        .collect()
}

const LOG_FMT: &str = "--format=%H%x1f%h%x1f%an%x1f%ae%x1f%ct%x1f%P%x1f%s%x1e";

/// Read everything the UI needs about a folder. Cheap enough to call every few seconds.
pub fn snapshot(dir: &Path) -> Result<Snapshot> {
    let mut snap = Snapshot { path: dir.to_path_buf(), ..Default::default() };
    if !dir.exists() {
        bail!("This folder was moved or deleted.");
    }
    let top = run(dir, &["rev-parse", "--show-toplevel"]);
    if top.is_err() {
        return Ok(snap);
    }
    snap.is_repo = true;

    // --- remote ------------------------------------------------------------
    if let Ok(url) = run(dir, &["remote", "get-url", "origin"]) {
        snap.has_remote = true;
        snap.github = parse_github(&url);
    } else if let Ok(remotes) = run(dir, &["remote"]) {
        if let Some(first) = remotes.lines().next() {
            snap.has_remote = true;
            if let Ok(url) = run(dir, &["remote", "get-url", first]) {
                snap.github = parse_github(&url);
            }
        }
    }

    // --- status ------------------------------------------------------------
    let status = run(dir, &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"])?;
    let mut entries = status.split('\0').peekable();
    let mut changes: Vec<FileChange> = vec![];
    while let Some(e) = entries.next() {
        if e.is_empty() {
            continue;
        }
        if let Some(h) = e.strip_prefix("# branch.head ") {
            if h == "(detached)" {
                snap.detached = true;
            } else {
                snap.current = Some(h.to_string());
            }
        } else if e.starts_with("# branch.oid (initial)") {
            snap.empty = true;
        } else if let Some(rest) = e.strip_prefix("1 ") {
            let f: Vec<&str> = rest.splitn(8, ' ').collect();
            if f.len() == 8 {
                let xy = f[0];
                let kind = if xy.contains('D') {
                    ChangeKind::Deleted
                } else if xy.contains('A') {
                    ChangeKind::New
                } else {
                    ChangeKind::Edited
                };
                changes.push(FileChange { path: f[7].to_string(), kind, added: 0, removed: 0 });
            }
        } else if let Some(rest) = e.strip_prefix("2 ") {
            let f: Vec<&str> = rest.splitn(9, ' ').collect();
            if f.len() == 9 {
                changes.push(FileChange {
                    path: f[8].to_string(),
                    kind: ChangeKind::Renamed,
                    added: 0,
                    removed: 0,
                });
            }
            entries.next(); // original path
        } else if let Some(rest) = e.strip_prefix("u ") {
            if let Some(p) = rest.splitn(10, ' ').nth(9) {
                changes.push(FileChange { path: p.to_string(), kind: ChangeKind::Conflict, added: 0, removed: 0 });
            }
        } else if let Some(p) = e.strip_prefix("? ") {
            changes.push(FileChange { path: p.to_string(), kind: ChangeKind::New, added: 0, removed: 0 });
        }
    }
    // line counts
    if !snap.empty {
        if let Ok(numstat) = run(dir, &["diff", "HEAD", "--numstat", "-z", "--no-renames"]) {
            let mut stats: HashMap<String, (u32, u32)> = HashMap::new();
            for rec in numstat.split('\0') {
                let f: Vec<&str> = rec.splitn(3, '\t').collect();
                if f.len() == 3 {
                    stats.insert(f[2].to_string(), (f[0].parse().unwrap_or(0), f[1].parse().unwrap_or(0)));
                }
            }
            for ch in changes.iter_mut() {
                if let Some((a, r)) = stats.get(&ch.path) {
                    ch.added = *a;
                    ch.removed = *r;
                }
            }
        }
    }
    for ch in changes.iter_mut() {
        if ch.kind == ChangeKind::New && ch.added == 0 {
            let p = dir.join(&ch.path);
            if let Ok(meta) = std::fs::metadata(&p) {
                if meta.len() < 512 * 1024 {
                    if let Ok(text) = std::fs::read_to_string(&p) {
                        ch.added = text.lines().count() as u32;
                    }
                }
            }
        }
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    snap.changes = changes;

    let git_dir = run(dir, &["rev-parse", "--git-dir"]).map(|s| dir.join(s.trim())).ok();
    snap.merging = git_dir.as_ref().map(|g| g.join("MERGE_HEAD").exists()).unwrap_or(false);
    snap.stashes = run(dir, &["stash", "list"]).map(|s| s.lines().count() as u32).unwrap_or(0);

    if snap.empty {
        snap.default_branch = snap.current.clone().unwrap_or_else(|| "main".into());
        return Ok(snap);
    }

    // --- which saves are only on this computer ---------------------------------
    let local_only: HashSet<String> = if snap.has_remote {
        run(dir, &["rev-list", "--branches", "--not", "--remotes", "-n", "2000"])
            .map(|s| s.lines().map(|l| l.to_string()).collect())
            .unwrap_or_default()
    } else {
        HashSet::new()
    };
    // When there is no remote nothing is on GitHub; mark everything local.
    let mark = |mut v: Vec<Commit>, has_remote: bool| {
        if !has_remote {
            for c in v.iter_mut() {
                c.on_remote = false;
            }
        } else {
            for c in v.iter_mut() {
                c.on_remote = !local_only.contains(&c.sha);
            }
        }
        v
    };

    // --- branches --------------------------------------------------------------
    let refs = run(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname)%1f%(refname:short)%1f%(upstream:short)%1f%(upstream:track,nobracket)%1f%(objectname)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    struct RawRef {
        short: String,
        remote: bool,
        upstream: String,
        track: String,
    }
    let mut raw: Vec<RawRef> = vec![];
    for line in refs.lines() {
        let f: Vec<&str> = line.split(US).collect();
        if f.len() < 5 {
            continue;
        }
        let remote = f[0].starts_with("refs/remotes/");
        if remote && f[0].ends_with("/HEAD") {
            continue;
        }
        raw.push(RawRef {
            short: f[1].to_string(),
            remote,
            upstream: f[2].to_string(),
            track: f[3].to_string(),
        });
    }

    // default branch: origin/HEAD, else main/master, else current
    let origin_head = run(dir, &["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"])
        .ok()
        .map(|s| s.trim().trim_start_matches("origin/").to_string());
    let local_names: HashSet<String> = raw.iter().filter(|r| !r.remote).map(|r| r.short.clone()).collect();
    snap.default_branch = origin_head
        .filter(|n| local_names.contains(n) || raw.iter().any(|r| r.remote && r.short.ends_with(&format!("/{n}"))))
        .or_else(|| ["main", "master", "trunk", "develop"].iter().find(|n| local_names.contains(**n)).map(|s| s.to_string()))
        .or_else(|| snap.current.clone())
        .unwrap_or_else(|| "main".into());
    let default_ref = if local_names.contains(&snap.default_branch) {
        snap.default_branch.clone()
    } else {
        format!("origin/{}", snap.default_branch)
    };

    let mainline = run(dir, &["log", "--first-parent", "-n", "40", LOG_FMT, &default_ref]).unwrap_or_default();
    snap.mainline = mark(parse_commits(&mainline), snap.has_remote);

    // Branches already combined into main: follow each merge's second parent
    // back to where it split off.
    for m in snap.mainline.iter().take(18).filter(|c| c.parents.len() >= 2) {
        if snap.merged.len() >= 6 {
            break;
        }
        let (p1, p2) = (&m.parents[0], &m.parents[1]);
        let text = run(dir, &["log", "--first-parent", "-n", "6", LOG_FMT, p2, &format!("^{p1}")]).unwrap_or_default();
        let commits = mark(parse_commits(&text), snap.has_remote);
        if commits.is_empty() {
            continue;
        }
        let fork = run(dir, &["merge-base", p1, p2]).ok().map(|s| s.trim().to_string());
        snap.merged.push(Merged { name: merged_name(&m.subject), merge: m.sha.clone(), fork, commits });
    }

    let act = run(dir, &["log", "--all", "--since=31.days", "-n", "4000", "--format=%ct%x1f%ae"]).unwrap_or_default();
    snap.activity = act
        .lines()
        .filter_map(|l| {
            let (t, e) = l.split_once(US)?;
            Some((t.parse().ok()?, e.to_string()))
        })
        .collect();

    let upstreams: HashSet<String> = raw.iter().filter(|r| !r.remote).map(|r| r.upstream.clone()).collect();
    for r in raw.iter() {
        let (name, remote_only) = if r.remote {
            if upstreams.contains(&r.short) {
                continue; // already shown as its local branch
            }
            let n = r.short.splitn(2, '/').nth(1).unwrap_or(&r.short).to_string();
            if local_names.contains(&n) {
                continue;
            }
            (n, true)
        } else {
            (r.short.clone(), false)
        };
        let refname = r.short.clone();
        let mut ahead = 0;
        let mut behind = 0;
        for part in r.track.split(',') {
            let part = part.trim();
            if let Some(n) = part.strip_prefix("ahead ") {
                ahead = n.parse().unwrap_or(0);
            } else if let Some(n) = part.strip_prefix("behind ") {
                behind = n.parse().unwrap_or(0);
            }
        }
        let is_default = name == snap.default_branch;
        let tip_text = run(dir, &["log", "-n", "1", LOG_FMT, &refname]).unwrap_or_default();
        let Some(tip) = mark(parse_commits(&tip_text), snap.has_remote).into_iter().next() else {
            continue;
        };
        let (own, fork) = if is_default {
            (vec![], None)
        } else {
            let range = format!("{default_ref}..{refname}");
            let own_text = run(dir, &["log", "--first-parent", "-n", "30", LOG_FMT, &range]).unwrap_or_default();
            let fork = run(dir, &["merge-base", &default_ref, &refname]).ok().map(|s| s.trim().to_string());
            (mark(parse_commits(&own_text), snap.has_remote), fork)
        };
        let mut tip = tip;
        if remote_only {
            tip.on_remote = true;
        }
        snap.branches.push(Branch {
            is_current: !remote_only && snap.current.as_deref() == Some(name.as_str()),
            is_default,
            remote_only,
            has_upstream: !r.upstream.is_empty(),
            ahead,
            behind,
            tip,
            own,
            fork,
            name,
        });
    }
    // Order: main first, then current, then by most recent activity.
    snap.branches.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then(b.is_current.cmp(&a.is_current))
            .then(b.tip.time.cmp(&a.tip.time))
    });
    Ok(snap)
}

/// The full text of what changed and is uncommitted, trimmed to `limit` bytes.
pub fn commit_files(dir: &Path, sha: &str) -> Vec<FileChange> {
    let out = run(dir, &["show", "--format=", "--numstat", "-z", "--no-renames", sha]).unwrap_or_default();
    out.split('\0')
        .filter_map(|rec| {
            let f: Vec<&str> = rec.trim_start_matches('\n').splitn(3, '\t').collect();
            (f.len() == 3).then(|| FileChange {
                path: f[2].to_string(),
                kind: ChangeKind::Edited,
                added: f[0].parse().unwrap_or(0),
                removed: f[1].parse().unwrap_or(0),
            })
        })
        .collect()
}

pub fn commit_message(dir: &Path, sha: &str) -> String {
    run(dir, &["log", "-n", "1", "--format=%B", sha]).unwrap_or_default().trim().to_string()
}

// ---- actions ---------------------------------------------------------------

pub fn init(dir: &Path) -> Result<()> {
    run(dir, &["init", "-b", "main"]).map(|_| ())
}

pub fn save(dir: &Path, auth: &Auth, message: &str) -> Result<()> {
    if message.trim().is_empty() {
        bail!("Write a short note about what you changed first.");
    }
    run(dir, &["add", "-A"])?;
    run_auth(dir, Some(auth), &["commit", "-m", message]).map(|_| ())
}

pub fn send(dir: &Path, auth: &Auth) -> Result<String> {
    let out = run_raw(dir, Some(auth), &["push", "-u", "origin", "HEAD"])?;
    if out.status.success() {
        Ok("Pushed.".into())
    } else {
        Err(anyhow!(explain(&String::from_utf8_lossy(&out.stderr))))
    }
}

pub fn get_latest(dir: &Path, auth: &Auth, merge: bool) -> Result<String> {
    let args: &[&str] = if merge { &["pull", "--no-rebase", "--no-edit"] } else { &["pull", "--ff-only"] };
    let out = run_raw(dir, Some(auth), args)?;
    if out.status.success() {
        Ok("You're up to date.".into())
    } else {
        Err(anyhow!(explain(&String::from_utf8_lossy(&out.stderr))))
    }
}

pub fn fetch(dir: &Path, auth: &Auth) -> Result<()> {
    let out = run_raw(dir, Some(auth), &["fetch", "--all", "--prune", "--quiet"])?;
    if out.status.success() { Ok(()) } else { Err(anyhow!(explain(&String::from_utf8_lossy(&out.stderr)))) }
}

pub fn switch(dir: &Path, name: &str) -> Result<()> {
    let out = run_raw(dir, None, &["switch", name])?;
    if out.status.success() {
        Ok(())
    } else {
        Err(anyhow!(explain(&String::from_utf8_lossy(&out.stderr))))
    }
}

/// "Merge branch 'login' into main" → "login".
fn merged_name(subject: &str) -> String {
    let s = subject.trim();
    if let Some(rest) = s.strip_prefix("Merge pull request ") {
        if let Some((_, from)) = rest.split_once(" from ") {
            let from = from.split_whitespace().next().unwrap_or(from);
            return from.split_once('/').map(|(_, b)| b).unwrap_or(from).to_string();
        }
    }
    for p in ["Merge branch '", "Merge remote-tracking branch '"] {
        if let Some(rest) = s.strip_prefix(p) {
            if let Some((name, _)) = rest.split_once('\'') {
                return name.to_string();
            }
        }
    }
    "merged work".into()
}

/// Bring every save from `branch` into `into` (git merge), leaving you on `into`.
pub fn combine(dir: &Path, auth: &Auth, branch: &str, into: &str) -> Result<String> {
    switch(dir, into)?;
    let out = run_raw(dir, Some(auth), &["merge", "--no-ff", "--no-edit", branch])?;
    if out.status.success() {
        return Ok(format!("“{branch}” is now part of {into}."));
    }
    let err = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if err.contains("CONFLICT") {
        bail!("Some files were changed on both. Open them, keep what you want, then commit.");
    }
    Err(anyhow!(explain(&err)))
}

pub fn new_branch(dir: &Path, name: &str, from: Option<&str>) -> Result<()> {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .filter(|c| c.is_alphanumeric() || "-_/.".contains(*c))
        .collect();
    if clean.is_empty() {
        bail!("Give the new branch a name.");
    }
    match from {
        Some(sha) => run(dir, &["switch", "-c", &clean, sha]).map(|_| ()),
        None => run(dir, &["switch", "-c", &clean]).map(|_| ()),
    }
}

pub fn undo_last_save(dir: &Path) -> Result<()> {
    run(dir, &["reset", "--soft", "HEAD~1"]).map(|_| ())
}

pub fn set_aside(dir: &Path) -> Result<()> {
    run(dir, &["stash", "push", "--include-untracked", "-m", "Stashed by Clean Gitty"]).map(|_| ())
}

pub fn bring_back(dir: &Path) -> Result<()> {
    run(dir, &["stash", "pop"]).map(|_| ())
}

/// Turn git's error text into one plain sentence.
pub fn explain(stderr: &str) -> String {
    let s = stderr.to_lowercase();
    if s.contains("non-fast-forward") || s.contains("fetch first") || s.contains("rejected") {
        "GitHub has newer commits than you. Pull first, then push.".into()
    } else if s.contains("not possible to fast-forward") || s.contains("diverging") || s.contains("divergent") {
        "You and GitHub both have new commits. Choose “Merge them” to combine them.".into()
    } else if s.contains("authentication failed") || s.contains("could not read username") || s.contains("403") || s.contains("permission") {
        "GitHub said no. Check that the right account is picked for this project.".into()
    } else if s.contains("would be overwritten") || s.contains("please commit your changes or stash") {
        "You have uncommitted changes that would be lost. Commit or stash them first.".into()
    } else if s.contains("could not resolve host") || s.contains("unable to access") {
        "Couldn't reach GitHub. Check your internet connection.".into()
    } else if s.contains("conflict") {
        "Some files were changed in two places. Open them, pick what to keep, then commit.".into()
    } else if s.contains("no upstream") || s.contains("does not appear to be a git repository") {
        "This project isn't connected to GitHub yet.".into()
    } else {
        stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("Something went wrong.").trim().trim_start_matches("fatal: ").trim_start_matches("error: ").to_string()
    }
}

pub fn folder_name(path: &Path) -> String {
    path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn github_urls() {
        assert_eq!(parse_github("git@github.com:a/b.git"), Some(("a".into(), "b".into())));
        assert_eq!(parse_github("https://github.com/a/b"), Some(("a".into(), "b".into())));
        assert_eq!(parse_github("https://x@github.com/a/b.git"), Some(("a".into(), "b".into())));
        assert_eq!(parse_github("https://gitlab.com/a/b"), None);
    }
}

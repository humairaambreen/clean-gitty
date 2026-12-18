//! App state and everything the buttons do. Drawing lives in `ui.rs`.

use crate::git::{self, Auth, Identity, Snapshot};
use crate::github;
use crate::input::{InputEvent, TextInput};
use crate::store::{self, Account, Project, Settings};
use crate::suggest;
use crate::theme::{Theme, ThemeMode};
use crate::motion::Morph;
use gpui::{App, AppContext, ClipboardItem, Context, Entity, PathPromptOptions, Pixels, Point, ScrollHandle, Subscription, Task, Window, WindowAppearance};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct ProjectState {
    pub path: PathBuf,
    pub snap: Option<Snapshot>,
    pub error: Option<String>,
    pub loading: bool,
    pub last_fetch: Option<Instant>,
}

#[derive(Clone, PartialEq)]
pub enum Focus {
    Changes,
    Commit(String),
    Branch(String),
    Pull(u64),
    Issue(u64),
}

#[derive(Clone, PartialEq)]
pub enum Sheet {
    Settings,
    NewBranch,
    NewIssue,
}

#[derive(Clone)]
pub enum Offer {
    SetAsideAndSwitch(String),
    Combine,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ToastKind {
    Good,
    Bad,
    Info,
}

#[derive(Clone)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub id: u64,
}

pub struct CleanGitty {
    pub settings: Settings,
    pub tokens: HashMap<String, String>,
    pub avatars: HashMap<String, Option<PathBuf>>,
    pub projects: Vec<ProjectState>,
    pub selected: Option<usize>,
    pub focus: Focus,
    pub sheet: Option<Sheet>,
    pub account_menu: bool,
    pub busy: Option<String>,
    pub toast: Option<Toast>,
    pub offer: Option<Offer>,
    pub message: Entity<TextInput>,
    /// A save's note, shown selectable (read-only).
    pub note: Entity<TextInput>,
    pub branch_name: Entity<TextInput>,
    pub token_input: Entity<TextInput>,
    pub account_error: Option<String>,
    pub adding_account: bool,
    pub git_ok: bool,
    /// Loaded details for a save: (full message, files).
    pub details: HashMap<String, (String, Vec<git::FileChange>)>,
    /// Floating panels: projects (left) and activity (right).
    pub left: Morph,
    pub right: Morph,
    /// The save/branch card that grows out of the map.
    pub pop: Morph,
    pub pop_at: Point<Pixels>,
    /// Save a new branch starts from (None = where you are).
    pub branch_from: Option<String>,
    /// Map shape and when it last changed, for the draw-in sweep.
    pub map_sig: u64,
    pub map_born: Instant,
    pub map_scroll: ScrollHandle,
    pub page_scroll: ScrollHandle,
    pub panel_scroll: ScrollHandle,
    /// A save or branch the person asked to see on the map, and when.
    pub find: Option<(Focus, Instant)>,
    pub find_pending: bool,
    pub pulls: HashMap<PathBuf, Vec<github::Pull>>,
    pub issues: HashMap<PathBuf, Vec<github::Issue>>,
    /// Sidebar sections shown in full instead of a few rows.
    pub more: HashSet<String>,
    lists_at: Option<(PathBuf, Instant)>,
    /// Demo mode: a marker frame painted when the scripted tour starts.
    pub flash: Option<Instant>,
    pub comments: HashMap<(PathBuf, u64), Vec<github::Comment>>,
    pub repo_labels: HashMap<PathBuf, Vec<(String, String)>>,
    pub label_edit: bool,
    pub assign_edit: bool,
    pub editing: bool,
    /// A two-step action waiting for its second click (merging).
    pub confirm: Option<String>,
    pub repo_assignees: HashMap<PathBuf, Vec<String>>,
    pub comment_input: Entity<TextInput>,
    pub issue_title: Entity<TextInput>,
    pub issue_body: Entity<TextInput>,
    pub born: Instant,
    lookups: HashSet<String>,
    toast_seq: u64,
    _subs: Vec<Subscription>,
    _tasks: Vec<Task<()>>,
}

impl CleanGitty {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Settings::load();
        let message = cx.new(|cx| {
            let mut t = TextInput::new(cx, "What did you change?", true);
            t.min_lines = 3;
            t
        });
        let note = cx.new(|cx| {
            let mut t = TextInput::new(cx, "", true);
            t.read_only = true;
            t
        });
        let branch_name = cx.new(|cx| TextInput::new(cx, "e.g. new-homepage", false));
        let comment_input = cx.new(|cx| {
            let mut t = TextInput::new(cx, "Write a comment", true);
            t.min_lines = 2;
            t
        });
        let issue_title = cx.new(|cx| TextInput::new(cx, "A short summary", false));
        let issue_body = cx.new(|cx| {
            let mut t = TextInput::new(cx, "What's going on? (optional)", true);
            t.min_lines = 6;
            t
        });
        let token_input = cx.new(|cx| {
            let mut t = TextInput::new(cx, "Paste a GitHub token (ghp_… or github_pat_…)", false);
            t.masked = true;
            t
        });

        let mut subs = vec![];
        subs.push(cx.observe_window_appearance(window, |_, _, cx| cx.notify()));
        subs.push(cx.subscribe_in(&message, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::Submitted = ev {
                this.save(window, cx);
            }
        }));
        subs.push(cx.subscribe_in(&branch_name, window, |this, _, ev: &InputEvent, _window, cx| {
            if let InputEvent::Submitted = ev {
                this.create_branch(cx);
            }
        }));
        subs.push(cx.subscribe_in(&issue_title, window, |this, _, ev: &InputEvent, _window, cx| {
            if let InputEvent::Submitted = ev {
                this.create_issue(cx);
            }
        }));
        subs.push(cx.subscribe_in(&comment_input, window, |this, _, ev: &InputEvent, _window, cx| {
            if let InputEvent::Submitted = ev {
                this.post_comment(cx);
            }
        }));
        subs.push(cx.subscribe_in(&token_input, window, |this, _, ev: &InputEvent, _window, cx| {
            if let InputEvent::Submitted = ev {
                this.add_token_account(cx);
            }
        }));

        let projects = settings
            .projects
            .iter()
            .map(|p| ProjectState { path: p.path.clone(), snap: None, error: None, loading: false, last_fetch: None })
            .collect::<Vec<_>>();
        let selected = settings
            .selected
            .as_ref()
            .and_then(|s| projects.iter().position(|p| &p.path == s))
            .or(if projects.is_empty() { None } else { Some(0) });

        let mut this = Self {
            settings,
            tokens: HashMap::new(),
            avatars: HashMap::new(),
            projects,
            selected,
            focus: Focus::Changes,
            sheet: None,
            account_menu: false,
            busy: None,
            toast: None,
            offer: None,
            message,
            note,
            branch_name,
            token_input,
            account_error: None,
            adding_account: false,
            git_ok: git::git_available(),
            details: HashMap::new(),
            left: Morph::new(false),
            right: Morph::new(false),
            pop: Morph::new(false),
            pop_at: Point::default(),
            branch_from: None,
            map_sig: 0,
            map_born: Instant::now(),
            map_scroll: ScrollHandle::new(),
            page_scroll: ScrollHandle::new(),
            panel_scroll: ScrollHandle::new(),
            find: None,
            find_pending: false,
            pulls: HashMap::new(),
            issues: HashMap::new(),
            more: HashSet::new(),
            lists_at: None,
            flash: None,
            comments: HashMap::new(),
            repo_labels: HashMap::new(),
            label_edit: false,
            assign_edit: false,
            editing: false,
            confirm: None,
            repo_assignees: HashMap::new(),
            comment_input,
            issue_title,
            issue_body,
            born: Instant::now(),
            lookups: HashSet::new(),
            toast_seq: 0,
            _subs: subs,
            _tasks: vec![],
        };
        // Debug builds only: CLEAN_GITTY_OPEN=left,right opens panels at launch (for screenshots).
        #[cfg(debug_assertions)]
        if let Ok(v) = std::env::var("CLEAN_GITTY_OPEN") {
            this.left = Morph::new(v.contains("left"));
            this.right = Morph::new(v.contains("right"));
        }
        if store::demo_dir().is_some() {
            this.demo_seed();
            this.demo_play(window, cx);
        }
        this.load_tokens(cx);
        for i in 0..this.projects.len() {
            this.refresh(i, cx);
        }
        for a in this.settings.accounts.clone() {
            this.ensure_avatar(&a.login, cx);
        }
        this.start_loop(cx);
        this
    }

    // ---- theme ---------------------------------------------------------------

    pub fn theme(&self, window: &Window) -> Theme {
        let dark = match self.settings.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        };
        if dark { Theme::dark() } else { Theme::light() }
    }

    pub fn set_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.settings.theme = mode;
        self.settings.save();
        cx.notify();
    }

    // ---- background loop --------------------------------------------------------

    fn start_loop(&mut self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            let mut tick: u64 = 0;
            loop {
                cx.background_executor().timer(Duration::from_millis(2000)).await;
                tick += 1;
                let alive = this
                    .update(cx, |this, cx| {
                        if let Some(i) = this.selected {
                            this.refresh(i, cx);
                            // Quietly check GitHub for news every 3 minutes.
                            let stale = this.projects[i].last_fetch.map(|t| t.elapsed() > Duration::from_secs(180)).unwrap_or(true);
                            if stale && this.busy.is_none() {
                                this.fetch(i, false, cx);
                            }
                        }
                        if tick % 10 == 0 {
                            for i in 0..this.projects.len() {
                                if Some(i) != this.selected {
                                    this.refresh(i, cx);
                                }
                            }
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        });
        self._tasks.push(task);
    }

    pub fn refresh(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(p) = self.projects.get_mut(idx) else { return };
        if p.loading {
            return;
        }
        p.loading = true;
        let path = p.path.clone();
        cx.spawn(async move |this, cx| {
            let p2 = path.clone();
            let snap = cx.background_executor().spawn(async move { git::snapshot(&p2) }).await;
            this.update(cx, |this, cx| {
                if let Some(p) = this.projects.iter_mut().find(|p| p.path == path) {
                    p.loading = false;
                    match snap {
                        Ok(mut s) => {
                            if store::demo_dir().is_some() {
                                s.github = Some(("lumen-labs".into(), "lumen".into()));
                            }
                            p.snap = Some(s);
                            p.error = None;
                        }
                        Err(e) => p.error = Some(e.to_string()),
                    }
                }
                this.after_snapshot(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// (owner, repo, token, project path) of the project on screen, if it's on GitHub.
    fn repo_ctx(&self) -> Option<(String, String, Option<String>, PathBuf)> {
        let i = self.selected?;
        let snap = self.projects.get(i)?.snap.as_ref()?;
        let (owner, repo) = snap.github.clone()?;
        let token = self.project_account(i).and_then(|a| self.tokens.get(&a.login).cloned());
        Some((owner, repo, token, snap.path.clone()))
    }

    /// Fetch pull requests and issues for the project on screen.
    pub fn load_lists(&mut self, cx: &mut Context<Self>) {
        if store::demo_dir().is_some() {
            return;
        }
        let Some((owner, repo, token, path)) = self.repo_ctx() else { return };
        self.lists_at = Some((path.clone(), Instant::now()));
        {
            let (owner, repo, token, path) = (owner.clone(), repo.clone(), token.clone(), path.clone());
            cx.spawn(async move |this, cx| {
                let found = cx.background_executor().spawn(async move { github::list_issues(&owner, &repo, token.as_deref()) }).await;
                this.update(cx, |this, cx| {
                    if let Ok(v) = found {
                        this.issues.insert(path, v);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { github::list_pulls(&owner, &repo, token.as_deref()) }).await;
            this.update(cx, |this, cx| {
                if let Ok(v) = found {
                    this.pulls.insert(path, v);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn load_comments(&mut self, number: u64, cx: &mut Context<Self>) {
        if store::demo_dir().is_some() {
            return;
        }
        let Some((owner, repo, token, path)) = self.repo_ctx() else { return };
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { github::list_comments(&owner, &repo, number, token.as_deref()) }).await;
            this.update(cx, |this, cx| {
                if let Ok(v) = found {
                    this.comments.insert((path, number), v);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn open_thread(&mut self, number: u64, cx: &mut Context<Self>) {
        self.label_edit = false;
        self.assign_edit = false;
        self.editing = false;
        self.confirm = None;
        self.comment_input.update(cx, |c, cx| c.set_text("", cx));
        self.load_comments(number, cx);
    }

    /// Post what's typed in the comment box on the open issue or pull request.
    pub fn post_comment(&mut self, cx: &mut Context<Self>) {
        let number = match self.focus {
            Focus::Issue(n) | Focus::Pull(n) => n,
            _ => return,
        };
        let text = self.comment_input.read(cx).text();
        if text.trim().is_empty() {
            return;
        }
        let Some((owner, repo, token, path)) = self.repo_ctx() else { return };
        self.comment_input.update(cx, |c, cx| c.set_text("", cx));
        if store::demo_dir().is_some() {
            self.comments.entry((path, number)).or_default().push(github::Comment { author: "nova-reyes".into(), body: text.trim().to_string(), time: crate::demo::unix_now() });
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { github::add_comment(&owner, &repo, number, text.trim(), token.as_deref()) }).await;
            this.update(cx, |this, cx| match r {
                Ok(()) => {
                    this.load_comments(number, cx);
                    this.load_lists(cx);
                }
                Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
            })
            .ok();
        })
        .detach();
    }

    pub fn set_issue_open(&mut self, number: u64, open: bool, cx: &mut Context<Self>) {
        let Some((owner, repo, token, path)) = self.repo_ctx() else { return };
        if let Some(i) = self.issues.get_mut(&path).and_then(|v| v.iter_mut().find(|i| i.number == number)) {
            i.state = if open { "open".into() } else { "closed".into() };
        }
        cx.notify();
        if store::demo_dir().is_some() {
            self.show_toast(if open { format!("Issue #{number} reopened.") } else { format!("Issue #{number} closed.") }, ToastKind::Good, cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { github::set_issue_open(&owner, &repo, number, open, token.as_deref()) }).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(()) => this.show_toast(if open { format!("Issue #{number} reopened.") } else { format!("Issue #{number} closed.") }, ToastKind::Good, cx),
                    Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
                }
                this.load_lists(cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_label_edit(&mut self, cx: &mut Context<Self>) {
        self.label_edit = !self.label_edit;
        cx.notify();
        let Some((owner, repo, token, path)) = self.repo_ctx() else { return };
        if self.label_edit && !self.repo_labels.contains_key(&path) {
            cx.spawn(async move |this, cx| {
                let r = cx.background_executor().spawn(async move { github::repo_labels(&owner, &repo, token.as_deref()) }).await;
                this.update(cx, |this, cx| {
                    match r {
                        Ok(v) => {
                            this.repo_labels.insert(path, v);
                        }
                        Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    /// Add or remove one label on an issue.
    pub fn toggle_label(&mut self, number: u64, name: String, color: String, cx: &mut Context<Self>) {
        let Some((owner, repo, token, path)) = self.repo_ctx() else { return };
        let Some(issue) = self.issues.get_mut(&path).and_then(|v| v.iter_mut().find(|i| i.number == number)) else { return };
        if let Some(p) = issue.labels.iter().position(|l| l.0 == name) {
            issue.labels.remove(p);
        } else {
            issue.labels.push((name, color));
        }
        let names: Vec<String> = issue.labels.iter().map(|l| l.0.clone()).collect();
        cx.notify();
        if store::demo_dir().is_some() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { github::set_labels(&owner, &repo, number, &names, token.as_deref()) }).await;
            this.update(cx, |this, cx| {
                if let Err(e) = r {
                    this.show_toast(e.to_string(), ToastKind::Bad, cx);
                    this.load_lists(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Run a GitHub call in the background for the project on screen, then react.
    fn gh<T: Send + 'static>(
        &mut self,
        job: impl FnOnce(String, String, Option<String>) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, anyhow::Result<T>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if store::demo_dir().is_some() {
            return;
        }
        let Some((owner, repo, token, _)) = self.repo_ctx() else {
            self.show_toast("This project isn't on GitHub.", ToastKind::Info, cx);
            return;
        };
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { job(owner, repo, token) }).await;
            this.update(cx, |this, cx| done(this, r, cx)).ok();
        })
        .detach();
    }

    pub fn toggle_assign_edit(&mut self, cx: &mut Context<Self>) {
        self.assign_edit = !self.assign_edit;
        cx.notify();
        let Some((_, _, _, path)) = self.repo_ctx() else { return };
        if self.assign_edit && !self.repo_assignees.contains_key(&path) {
            self.gh(
                |o, r, t| github::repo_assignees(&o, &r, t.as_deref()),
                move |this, r, cx| {
                    match r {
                        Ok(v) => {
                            this.repo_assignees.insert(path, v);
                        }
                        Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
                    }
                    cx.notify();
                },
                cx,
            );
        }
    }

    pub fn toggle_assignee(&mut self, number: u64, login: String, cx: &mut Context<Self>) {
        let Some((_, _, _, path)) = self.repo_ctx() else { return };
        let Some(issue) = self.issues.get_mut(&path).and_then(|v| v.iter_mut().find(|i| i.number == number)) else { return };
        if let Some(p) = issue.assignees.iter().position(|a| *a == login) {
            issue.assignees.remove(p);
        } else {
            issue.assignees.push(login);
        }
        let list = issue.assignees.clone();
        cx.notify();
        self.gh(
            move |o, r, t| github::set_assignees(&o, &r, number, &list, t.as_deref()),
            |this, r, cx| {
                if let Err(e) = r {
                    this.show_toast(e.to_string(), ToastKind::Bad, cx);
                    this.load_lists(cx);
                }
            },
            cx,
        );
    }

    pub fn start_edit_issue(&mut self, number: u64, cx: &mut Context<Self>) {
        let Some((_, _, _, path)) = self.repo_ctx() else { return };
        let Some(i) = self.issues.get(&path).and_then(|v| v.iter().find(|i| i.number == number)).cloned() else { return };
        self.issue_title.update(cx, |c, cx| c.set_text(i.title, cx));
        self.issue_body.update(cx, |c, cx| c.set_text(i.body, cx));
        self.editing = true;
        cx.notify();
    }

    pub fn save_edit_issue(&mut self, number: u64, cx: &mut Context<Self>) {
        let title = self.issue_title.read(cx).text().trim().to_string();
        let body = self.issue_body.read(cx).text().trim().to_string();
        if title.is_empty() {
            return;
        }
        let Some((_, _, _, path)) = self.repo_ctx() else { return };
        if let Some(i) = self.issues.get_mut(&path).and_then(|v| v.iter_mut().find(|i| i.number == number)) {
            i.title = title.clone();
            i.body = body.clone();
        }
        self.editing = false;
        cx.notify();
        self.gh(
            move |o, r, t| github::update_issue(&o, &r, number, &title, &body, t.as_deref()),
            |this, r, cx| {
                if let Err(e) = r {
                    this.show_toast(e.to_string(), ToastKind::Bad, cx);
                }
                this.load_lists(cx);
            },
            cx,
        );
    }

    /// Merging asks twice: the first click arms it, the second does it.
    pub fn merge_pull(&mut self, number: u64, method: &'static str, cx: &mut Context<Self>) {
        let key = format!("merge-{method}");
        if self.confirm.as_deref() != Some(&key) {
            self.confirm = Some(key);
            cx.notify();
            return;
        }
        self.confirm = None;
        if store::demo_dir().is_some() {
            if let Some((_, _, _, path)) = self.repo_ctx() {
                if let Some(p) = self.pulls.get_mut(&path).and_then(|v| v.iter_mut().find(|p| p.number == number)) {
                    p.state = "merged".into();
                }
            }
            self.show_toast(format!("Pull request #{number} merged."), ToastKind::Good, cx);
            return;
        }
        self.gh(
            move |o, r, t| github::merge_pull(&o, &r, number, method, t.as_deref()),
            move |this, r, cx| {
                match r {
                    Ok(()) => this.show_toast(format!("Pull request #{number} merged. Fetch to see it on the map."), ToastKind::Good, cx),
                    Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
                }
                this.load_lists(cx);
            },
            cx,
        );
    }

    pub fn set_pull_open(&mut self, number: u64, open: bool, cx: &mut Context<Self>) {
        let Some((_, _, _, path)) = self.repo_ctx() else { return };
        if let Some(p) = self.pulls.get_mut(&path).and_then(|v| v.iter_mut().find(|p| p.number == number)) {
            p.state = if open { "open".into() } else { "closed".into() };
        }
        cx.notify();
        self.gh(
            move |o, r, t| github::set_pull_open(&o, &r, number, open, t.as_deref()),
            move |this, r, cx| {
                match r {
                    Ok(()) => this.show_toast(if open { format!("Pull request #{number} reopened.") } else { format!("Pull request #{number} closed.") }, ToastKind::Good, cx),
                    Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
                }
                this.load_lists(cx);
            },
            cx,
        );
    }

    /// Approve, ask for changes or just comment, using what's in the comment box.
    pub fn review_pull(&mut self, number: u64, event: &'static str, cx: &mut Context<Self>) {
        let body = self.comment_input.read(cx).text().trim().to_string();
        if event == "REQUEST_CHANGES" && body.is_empty() {
            self.show_toast("Write what needs to change in the comment box first.", ToastKind::Info, cx);
            return;
        }
        self.comment_input.update(cx, |c, cx| c.set_text("", cx));
        if store::demo_dir().is_some() {
            self.show_toast(if event == "APPROVE" { "Approved." } else { "Review sent." }, ToastKind::Good, cx);
            return;
        }
        self.gh(
            move |o, r, t| github::review_pull(&o, &r, number, event, &body, t.as_deref()),
            move |this, r, cx| {
                match r {
                    Ok(()) => this.show_toast(if event == "APPROVE" { "Approved." } else { "Review sent." }, ToastKind::Good, cx),
                    Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
                }
                this.load_comments(number, cx);
            },
            cx,
        );
    }

    pub fn open_new_issue(&mut self, cx: &mut Context<Self>) {
        self.issue_title.update(cx, |c, cx| c.set_text("", cx));
        self.issue_body.update(cx, |c, cx| c.set_text("", cx));
        self.sheet = Some(Sheet::NewIssue);
        cx.notify();
    }

    pub fn create_issue(&mut self, cx: &mut Context<Self>) {
        let title = self.issue_title.read(cx).text();
        if title.trim().is_empty() {
            return;
        }
        let body = self.issue_body.read(cx).text();
        let Some((owner, repo, token, path)) = self.repo_ctx() else { return };
        self.sheet = None;
        cx.notify();
        if store::demo_dir().is_some() {
            let list = self.issues.entry(path).or_default();
            let n = list.iter().map(|i| i.number).max().unwrap_or(40) + 1;
            list.insert(0, github::Issue { number: n, title: title.trim().to_string(), body: body.trim().to_string(), author: "nova-reyes".into(), state: "open".into(), labels: vec![], assignees: vec![], comments: 0, updated: crate::demo::unix_now(), url: String::new() });
            self.show_toast(format!("Issue #{n} created."), ToastKind::Good, cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { github::create_issue(&owner, &repo, title.trim(), body.trim(), token.as_deref()) }).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(n) => {
                        this.show_toast(format!("Issue #{n} created."), ToastKind::Good, cx);
                        this.load_lists(cx);
                    }
                    Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    fn after_snapshot(&mut self, cx: &mut Context<Self>) {
        // Learn who wrote what so every branch can show a face.
        let Some(i) = self.selected else { return };
        let Some(snap) = self.projects[i].snap.clone() else { return };
        // Pull requests and issues change slowly: look again at most every 90 seconds.
        if self.lists_at.as_ref().map(|(p, t)| *p != snap.path || t.elapsed() > Duration::from_secs(90)).unwrap_or(true) {
            self.load_lists(cx);
        }
        let mut wanted: Vec<(String, String, String)> = vec![]; // (email, name, sha)
        for b in snap.branches.iter() {
            wanted.push((b.tip.email.clone(), b.tip.author.clone(), b.tip.sha.clone()));
            for c in b.own.iter().take(4) {
                wanted.push((c.email.clone(), c.author.clone(), c.sha.clone()));
            }
        }
        for c in snap.mainline.iter().take(10) {
            wanted.push((c.email.clone(), c.author.clone(), c.sha.clone()));
        }
        let token = self.project_account(i).and_then(|a| self.tokens.get(&a.login).cloned());
        for (email, _name, sha) in wanted {
            if let Some(login) = self.login_for(&email) {
                self.ensure_avatar(&login, cx);
                continue;
            }
            if store::demo_dir().is_some() {
                continue;
            }
            let Some((owner, repo)) = snap.github.clone() else { continue };
            if self.lookups.contains(&email) || self.lookups.len() > 200 || sha.is_empty() {
                continue;
            }
            self.lookups.insert(email.clone());
            let token = token.clone();
            cx.spawn(async move |this, cx| {
                let login = cx
                    .background_executor()
                    .spawn(async move { github::author_of(&owner, &repo, &sha, token.as_deref()) })
                    .await;
                if let Some(login) = login {
                    this.update(cx, |this, cx| {
                        this.settings.known_authors.insert(email.to_lowercase(), login.clone());
                        this.settings.save();
                        this.ensure_avatar(&login, cx);
                        cx.notify();
                    })
                    .ok();
                }
            })
            .detach();
        }
    }

    pub fn login_for(&self, email: &str) -> Option<String> {
        let e = email.to_lowercase();
        if let Some(l) = self.settings.known_authors.get(&e) {
            return Some(l.clone());
        }
        if let Some(l) = github::login_from_email(&e) {
            return Some(l);
        }
        self.settings.accounts.iter().find(|a| a.email.to_lowercase() == e).map(|a| a.login.clone())
    }

    pub fn ensure_avatar(&mut self, login: &str, cx: &mut Context<Self>) {
        if store::demo_dir().is_some() {
            return;
        }
        let key = login.to_lowercase();
        if self.avatars.contains_key(&key) {
            return;
        }
        self.avatars.insert(key.clone(), None);
        let login = login.to_string();
        cx.spawn(async move |this, cx| {
            let path = cx.background_executor().spawn(async move { github::ensure_avatar(&login) }).await;
            this.update(cx, |this, cx| {
                this.avatars.insert(key, path);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn avatar_for_login(&self, login: &str) -> Option<PathBuf> {
        self.avatars.get(&login.to_lowercase()).cloned().flatten()
    }

    // ---- projects ------------------------------------------------------------------

    pub fn current(&self) -> Option<&ProjectState> {
        self.selected.and_then(|i| self.projects.get(i))
    }

    pub fn snap(&self) -> Option<&Snapshot> {
        self.current().and_then(|p| p.snap.as_ref())
    }

    pub fn select_project(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.projects.len() {
            return;
        }
        self.selected = Some(idx);
        self.focus = Focus::Changes;
        self.offer = None;
        self.account_menu = false;
        self.settings.selected = Some(self.projects[idx].path.clone());
        self.settings.save();
        self.refresh(idx, cx);
        cx.notify();
    }

    pub fn add_folders(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else { return };
            this.update(cx, |this, cx| {
                for p in paths {
                    this.add_folder(p, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn add_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(i) = self.projects.iter().position(|p| p.path == path) {
            self.select_project(i, cx);
            return;
        }
        self.settings.projects.push(Project { path: path.clone(), account: None });
        self.projects.push(ProjectState { path, snap: None, error: None, loading: false, last_fetch: None });
        let idx = self.projects.len() - 1;
        self.select_project(idx, cx);
    }

    pub fn remove_project(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.projects.len() {
            return;
        }
        self.projects.remove(idx);
        self.settings.projects.remove(idx);
        self.selected = if self.projects.is_empty() { None } else { Some(idx.min(self.projects.len() - 1)) };
        self.settings.selected = self.selected.map(|i| self.projects[i].path.clone());
        self.settings.save();
        cx.notify();
    }

    pub fn focus_commit(&mut self, sha: String, cx: &mut Context<Self>) {
        self.focus = Focus::Commit(sha.clone());
        self.account_menu = false;
        cx.notify();
        if self.details.contains_key(&sha) {
            return;
        }
        let Some(path) = self.current().map(|p| p.path.clone()) else { return };
        cx.spawn(async move |this, cx| {
            let s2 = sha.clone();
            let d = cx
                .background_executor()
                .spawn(async move { (git::commit_message(&path, &s2), git::commit_files(&path, &s2)) })
                .await;
            this.update(cx, |this, cx| {
                this.details.insert(sha, d);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn focus_branch(&mut self, name: String, cx: &mut Context<Self>) {
        self.focus = Focus::Branch(name);
        self.account_menu = false;
        cx.notify();
    }

    /// Open the card for a save, growing out of the point that was clicked.
    pub fn open_commit(&mut self, sha: String, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.pop_at = at;
        self.pop.set(true);
        self.focus_commit(sha, cx);
    }

    pub fn open_issue(&mut self, number: u64, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.pop_at = at;
        self.pop.set(true);
        self.focus = Focus::Issue(number);
        self.account_menu = false;
        self.open_thread(number, cx);
        cx.notify();
    }

    pub fn toggle_more(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.more.remove(key) {
            self.more.insert(key.to_string());
        }
        cx.notify();
    }

    pub fn open_pull(&mut self, number: u64, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.pop_at = at;
        self.pop.set(true);
        self.focus = Focus::Pull(number);
        self.account_menu = false;
        self.open_thread(number, cx);
        cx.notify();
    }

    pub fn open_branch(&mut self, name: String, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.pop_at = at;
        self.pop.set(true);
        self.focus_branch(name, cx);
    }

    /// Scroll to the map and light up a save or a branch there for a few seconds.
    pub fn show_on_map(&mut self, what: Focus, cx: &mut Context<Self>) {
        self.pop.set(false);
        let at = Instant::now();
        self.find = Some((what, at));
        self.find_pending = true;
        self.page_scroll.set_offset(gpui::point(gpui::px(0.), gpui::px(0.)));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(4200)).await;
            this.update(cx, |this, cx| {
                if this.find.as_ref().map(|f| f.1) == Some(at) {
                    this.find = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Shrink the card back into where it came from. Focus resets once it's gone.
    pub fn close_pop(&mut self, cx: &mut Context<Self>) {
        self.pop.set(false);
        cx.notify();
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        if self.account_menu {
            self.account_menu = false;
            cx.notify();
        } else if self.sheet.is_some() {
            self.sheet = None;
            cx.notify();
        } else if self.pop.is_open() {
            self.close_pop(cx);
        } else if self.right.is_open() {
            self.right.set(false);
            cx.notify();
        } else if self.left.is_open() {
            self.left.set(false);
            cx.notify();
        }
    }

    pub fn copy(&mut self, text: String, what: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_toast(format!("Copied {what}."), ToastKind::Info, cx);
    }

    /// Bring a branch's saves into main.
    pub fn combine_into_main(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(snap) = self.snap().cloned() else { return };
        if !snap.changes.is_empty() {
            self.show_toast("Commit or stash your changes first, then merge.", ToastKind::Bad, cx);
            return;
        }
        let into = snap.default_branch.clone();
        let src = match snap.branches.iter().find(|b| b.name == name) {
            Some(b) if b.remote_only => format!("origin/{}", b.name),
            _ => name.clone(),
        };
        self.close_pop(cx);
        self.run_git(
            "Merging…",
            move |path, auth| git::combine(&path, &auth, &src, &into),
            move |this, r, cx| match r {
                Ok(msg) => this.show_toast(msg, ToastKind::Good, cx),
                Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
            },
            cx,
        );
    }

    // ---- accounts -------------------------------------------------------------------

    fn load_tokens(&mut self, cx: &mut Context<Self>) {
        let logins: Vec<String> = self.settings.accounts.iter().map(|a| a.login.clone()).collect();
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { logins.into_iter().filter_map(|l| store::load_token(&l).map(|t| (l, t))).collect::<Vec<_>>() })
                .await;
            this.update(cx, |this, cx| {
                this.tokens.extend(found);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The account used for the project at `idx`: chosen one, else the repo
    /// owner's, else the first.
    pub fn project_account(&self, idx: usize) -> Option<&Account> {
        let chosen = self.settings.projects.get(idx).and_then(|p| p.account.clone());
        if let Some(login) = chosen {
            if let Some(a) = self.settings.accounts.iter().find(|a| a.login == login) {
                return Some(a);
            }
        }
        let owner = self.projects.get(idx).and_then(|p| p.snap.as_ref()).and_then(|s| s.github.as_ref()).map(|g| g.0.to_lowercase());
        if let Some(owner) = owner {
            if let Some(a) = self.settings.accounts.iter().find(|a| a.login.to_lowercase() == owner) {
                return Some(a);
            }
        }
        self.settings.accounts.first()
    }

    pub fn set_project_account(&mut self, login: Option<String>, cx: &mut Context<Self>) {
        if let Some(i) = self.selected {
            self.settings.projects[i].account = login;
            self.settings.save();
        }
        self.account_menu = false;
        cx.notify();
    }

    fn auth_for(&self, idx: usize) -> Auth {
        match self.project_account(idx) {
            Some(a) => Auth {
                token: self.tokens.get(&a.login).cloned(),
                identity: Some(Identity { name: a.display_name().to_string(), email: a.email.clone() }),
            },
            None => Auth::default(),
        }
    }

    pub fn add_token_account(&mut self, cx: &mut Context<Self>) {
        let token = self.token_input.read(cx).text().trim().to_string();
        if token.is_empty() {
            self.account_error = Some("Paste a token first.".into());
            cx.notify();
            return;
        }
        self.add_accounts(vec![token], cx);
    }

    pub fn import_gh_accounts(&mut self, cx: &mut Context<Self>) {
        self.adding_account = true;
        self.account_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move { github::gh_cli_accounts() }).await;
            this.update(cx, |this, cx| {
                this.adding_account = false;
                if found.is_empty() {
                    this.account_error = Some("No GitHub CLI accounts found. Run “gh auth login” first, or paste a token.".into());
                    cx.notify();
                } else {
                    this.add_accounts(found.into_iter().map(|(_, t)| t).collect(), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn add_accounts(&mut self, tokens: Vec<String>, cx: &mut Context<Self>) {
        self.adding_account = true;
        self.account_error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move {
                    tokens
                        .into_iter()
                        .map(|t| {
                            let acc = github::whoami(&t)?;
                            let stored = store::store_token(&acc.login, &t).is_ok();
                            Ok::<_, anyhow::Error>((acc, t, stored))
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            this.update(cx, |this, cx| {
                this.adding_account = false;
                let mut added = vec![];
                for r in results {
                    match r {
                        Ok((acc, token, stored)) => {
                            if !stored {
                                this.account_error = Some("Signed in, but the token couldn't be saved. You'll need to sign in again next time.".into());
                            }
                            this.tokens.insert(acc.login.clone(), token);
                            this.settings.accounts.retain(|a| a.login != acc.login);
                            added.push(acc.login.clone());
                            this.ensure_avatar(&acc.login, cx);
                            this.settings.accounts.push(acc);
                        }
                        Err(e) => this.account_error = Some(e.to_string()),
                    }
                }
                this.settings.save();
                if !added.is_empty() {
                    this.token_input.update(cx, |t, cx| t.set_text("", cx));
                    let who = added.iter().map(|l| format!("@{l}")).collect::<Vec<_>>().join(", ");
                    this.show_toast(format!("Signed in as {who}"), ToastKind::Good, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn remove_account(&mut self, login: &str, cx: &mut Context<Self>) {
        store::forget_token(login);
        self.tokens.remove(login);
        self.settings.accounts.retain(|a| a.login != login);
        for p in self.settings.projects.iter_mut() {
            if p.account.as_deref() == Some(login) {
                p.account = None;
            }
        }
        self.settings.save();
        cx.notify();
    }

    // ---- git actions -------------------------------------------------------------------

    fn run_git<T: Send + 'static>(
        &mut self,
        label: &str,
        job: impl FnOnce(PathBuf, Auth) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, anyhow::Result<T>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.selected else { return };
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(label.to_string());
        self.offer = None;
        cx.notify();
        let path = self.projects[idx].path.clone();
        let auth = self.auth_for(idx);
        cx.spawn(async move |this, cx| {
            let result = cx.background_executor().spawn(async move { job(path, auth) }).await;
            this.update(cx, |this, cx| {
                this.busy = None;
                if let Some(p) = this.projects.get_mut(idx) {
                    p.loading = false;
                }
                done(this, result, cx);
                this.refresh(idx, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn save(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let mut msg = self.message.read(cx).text();
        if msg.trim().is_empty() {
            // Like GitHub Desktop: an empty note saves with the suggested one.
            msg = self.suggestion().map(|s| suggest::title(&s)).unwrap_or_default();
        }
        if msg.trim().is_empty() {
            self.show_toast("Write a short note first.", ToastKind::Info, cx);
            return;
        }
        let has_changes = self.snap().map(|s| !s.changes.is_empty()).unwrap_or(false);
        if !has_changes {
            self.show_toast("Nothing to commit — no files have changed.", ToastKind::Info, cx);
            return;
        }
        self.run_git(
            "Committing…",
            move |path, auth| git::save(&path, &auth, &msg),
            |this, r, cx| match r {
                Ok(()) => {
                    this.message.update(cx, |m, cx| m.set_text("", cx));
                    this.show_toast("Committed. Push it to GitHub when you're ready.", ToastKind::Good, cx);
                }
                Err(e) => this.show_toast(git::explain(&e.to_string()), ToastKind::Bad, cx),
            },
            cx,
        );
    }

    /// The suggested note for what's changed right now.
    pub fn suggestion(&self) -> Option<Vec<git::FileChange>> {
        let snap = self.snap()?;
        (!snap.changes.is_empty()).then(|| snap.changes.clone())
    }

    /// Fill the box with the suggested note.
    pub fn use_suggestion(&mut self, cx: &mut Context<Self>) {
        let Some(changes) = self.suggestion() else { return };
        let text = suggest::message(&changes);
        self.message.update(cx, |m, cx| m.set_text(text, cx));
    }

    pub fn send(&mut self, cx: &mut Context<Self>) {
        self.run_git(
            "Pushing…",
            |path, auth| git::send(&path, &auth),
            |this, r, cx| match r {
                Ok(m) => this.show_toast(m, ToastKind::Good, cx),
                Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
            },
            cx,
        );
    }

    pub fn get_latest(&mut self, merge: bool, cx: &mut Context<Self>) {
        self.run_git(
            if merge { "Merging…" } else { "Pulling…" },
            move |path, auth| {
                let _ = git::fetch(&path, &auth);
                git::get_latest(&path, &auth, merge)
            },
            |this, r, cx| match r {
                Ok(m) => this.show_toast(m, ToastKind::Good, cx),
                Err(e) => {
                    let msg = e.to_string();
                    if msg.contains("Merge them") {
                        this.offer = Some(Offer::Combine);
                    }
                    this.show_toast(msg, ToastKind::Bad, cx)
                }
            },
            cx,
        );
    }

    pub fn fetch(&mut self, idx: usize, loud: bool, cx: &mut Context<Self>) {
        let Some(p) = self.projects.get_mut(idx) else { return };
        let has_remote = p.snap.as_ref().map(|s| s.has_remote).unwrap_or(false);
        if !has_remote {
            return;
        }
        p.last_fetch = Some(Instant::now());
        let path = p.path.clone();
        let auth = self.auth_for(idx);
        if loud {
            self.busy = Some("Checking GitHub…".into());
            cx.notify();
        }
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { git::fetch(&path, &auth) }).await;
            this.update(cx, |this, cx| {
                if loud {
                    this.busy = None;
                    match r {
                        Ok(()) => this.show_toast("Checked GitHub.", ToastKind::Good, cx),
                        Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
                    }
                }
                if let Some(p) = this.projects.get_mut(idx) {
                    p.loading = false;
                }
                this.refresh(idx, cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn switch_branch(&mut self, name: String, cx: &mut Context<Self>) {
        let n2 = name.clone();
        self.run_git(
            "Switching…",
            move |path, _| git::switch(&path, &n2),
            move |this, r, cx| match r {
                Ok(()) => {
                    this.focus = Focus::Changes;
                    this.show_toast(format!("You're now on “{name}”."), ToastKind::Good, cx)
                }
                Err(e) => {
                    let msg = e.to_string();
                    if msg.contains("uncommitted changes") {
                        this.offer = Some(Offer::SetAsideAndSwitch(name));
                    }
                    this.show_toast(msg, ToastKind::Bad, cx)
                }
            },
            cx,
        );
    }

    pub fn set_aside_and_switch(&mut self, name: String, cx: &mut Context<Self>) {
        let n2 = name.clone();
        self.run_git(
            "Stashing your changes…",
            move |path, _| {
                git::set_aside(&path)?;
                git::switch(&path, &n2)
            },
            move |this, r, cx| match r {
                Ok(()) => {
                    this.focus = Focus::Changes;
                    this.show_toast(format!("Changes stashed. You're on “{name}”."), ToastKind::Good, cx)
                }
                Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
            },
            cx,
        );
    }

    pub fn set_aside(&mut self, cx: &mut Context<Self>) {
        self.run_git(
            "Stashing…",
            |path, _| git::set_aside(&path),
            |this, r, cx| match r {
                Ok(()) => this.show_toast("Changes stashed. Pop the stash any time.", ToastKind::Good, cx),
                Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
            },
            cx,
        );
    }

    pub fn bring_back(&mut self, cx: &mut Context<Self>) {
        self.run_git(
            "Bringing changes back…",
            |path, _| git::bring_back(&path),
            |this, r, cx| match r {
                Ok(()) => this.show_toast("Your set-aside changes are back.", ToastKind::Good, cx),
                Err(e) => this.show_toast(git::explain(&e.to_string()), ToastKind::Bad, cx),
            },
            cx,
        );
    }

    pub fn undo_last_save(&mut self, cx: &mut Context<Self>) {
        let Some(snap) = self.snap() else { return };
        if snap.local_only_count() == 0 {
            self.show_toast("Your last commit is already on GitHub, so it can't be undone here.", ToastKind::Info, cx);
            return;
        }
        let last_msg = snap.current_branch().map(|b| b.tip.subject.clone()).unwrap_or_default();
        self.run_git(
            "Undoing…",
            |path, _| git::undo_last_save(&path),
            move |this, r, cx| match r {
                Ok(()) => {
                    this.message.update(cx, |m, cx| m.set_text(last_msg, cx));
                    this.show_toast("Undone. Your changes are back, uncommitted.", ToastKind::Good, cx)
                }
                Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
            },
            cx,
        );
    }

    pub fn start_tracking(&mut self, cx: &mut Context<Self>) {
        self.run_git(
            "Initializing…",
            |path, _| git::init(&path),
            |this, r, cx| match r {
                Ok(()) => this.show_toast("Repository initialized. Make your first commit.", ToastKind::Good, cx),
                Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
            },
            cx,
        );
    }

    pub fn open_new_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_new_branch_from(None, window, cx)
    }

    pub fn open_new_branch_from(&mut self, from: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.branch_from = from;
        self.sheet = Some(Sheet::NewBranch);
        self.branch_name.update(cx, |b, cx| b.set_text("", cx));
        let fh = self.branch_name.read(cx).handle().clone();
        window.focus(&fh, cx);
        cx.notify();
    }

    pub fn create_branch(&mut self, cx: &mut Context<Self>) {
        let name = self.branch_name.read(cx).text();
        if name.trim().is_empty() {
            return;
        }
        self.sheet = None;
        let n2 = name.clone();
        let from = self.branch_from.take();
        self.pop.set(false);
        self.run_git(
            "Making a new branch…",
            move |path, _| git::new_branch(&path, &n2, from.as_deref()),
            move |this, r, cx| match r {
                Ok(()) => this.show_toast(format!("New branch “{}” made. You're on it now.", name.trim()), ToastKind::Good, cx),
                Err(e) => this.show_toast(e.to_string(), ToastKind::Bad, cx),
            },
            cx,
        );
    }

    // ---- toasts --------------------------------------------------------------------------

    pub fn show_toast(&mut self, text: impl Into<String>, kind: ToastKind, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        let id = self.toast_seq;
        self.toast = Some(Toast { text: text.into(), kind, id });
        cx.notify();
        let secs = if kind == ToastKind::Bad { 7 } else { 4 };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(secs)).await;
            this.update(cx, |this, cx| {
                if this.toast.as_ref().map(|t| t.id) == Some(id) {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}

pub fn quit(_: &crate::Quit, cx: &mut App) {
    cx.quit();
}

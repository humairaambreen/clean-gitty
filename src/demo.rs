//! Demo mode, used to film the app. Set `CLEAN_GITTY_DEMO=<folder>`: settings live in that folder,
//! nothing touches the network, pull requests / issues are made-up, and the app plays the tour in
//! `<folder>/timeline.json` once `<folder>/go` appears. Nothing here runs in normal use.

use crate::app::{CleanGitty, Focus};
use crate::github::{Comment, Issue, Pull};
use crate::store;
use crate::theme::ThemeMode;
use gpui::{Context, Window, point, px};
use serde_json::Value;
use std::time::{Duration, Instant};

pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn ago(days: f32) -> i64 {
    unix_now() - (days * 86400.) as i64
}

impl CleanGitty {
    /// Fill in made-up pull requests, issues and comments for the demo project.
    pub fn demo_seed(&mut self) {
        let Some(path) = self.projects.first().map(|p| p.path.clone()) else { return };
        let pr = |number, title: &str, body: &str, author: &str, state: &str, draft, head: &str, d: f32| Pull {
            number,
            title: title.into(),
            body: body.into(),
            author: author.into(),
            state: state.into(),
            draft,
            head: head.into(),
            base: "main".into(),
            updated: ago(d),
            url: String::new(),
        };
        self.pulls.insert(
            path.clone(),
            vec![
                pr(41, "Add the Aurora theme with adaptive contrast", "## What changed\n\n- A new **Aurora** theme with softer gradients\n- Contrast adapts to the wallpaper behind the window\n- `theme.css` now exposes `--aurora-*` tokens\n\nScreenshots in the thread. Tested on light and dark.", "mira-okafor", "open", false, "feature/aurora-theme", 0.3),
                pr(40, "Move storage to a transactional layer", "Wraps every write in a transaction so a crash never leaves half a note.\n\n- [ ] migration for old vaults\n- [x] benchmarks", "kai-tanaka", "open", true, "refactor/storage-layer", 1.2),
                pr(39, "Quick capture shortcut", "Press `Ctrl+Space` anywhere to jot a note without opening the app.", "nova-reyes", "open", false, "feature/quick-capture", 0.6),
                pr(38, "Fix sync timeout on slow networks", "Retries with backoff instead of failing after 5 seconds.", "kai-tanaka", "merged", false, "fix/sync-timeout", 9.),
                pr(37, "Getting started guide", "Adds a short guide for first-time users.", "leo-brandt", "merged", false, "docs/getting-started", 14.),
            ],
        );
        let is = |number, title: &str, body: &str, author: &str, state: &str, labels: &[(&str, &str)], who: &[&str], comments, d: f32| Issue {
            number,
            title: title.into(),
            body: body.into(),
            author: author.into(),
            state: state.into(),
            labels: labels.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            assignees: who.iter().map(|s| s.to_string()).collect(),
            comments,
            updated: ago(d),
            url: String::new(),
        };
        self.issues.insert(
            path.clone(),
            vec![
                is(44, "Search misses notes with accents", "Searching for `cafe` should also find **café**.\n\n1. Create a note titled “Café ideas”\n2. Search for `cafe`\n3. Nothing shows up", "mira-okafor", "open", &[("bug", "d73a4a")], &["leo-brandt"], 2, 0.4),
                is(43, "Dark mode flashes white on launch", "A white frame shows for a moment before the theme loads.", "leo-brandt", "open", &[("bug", "d73a4a"), ("design", "7057ff")], &[], 0, 1.5),
                is(42, "Export notes as Markdown", "Let people export one note or the whole vault as `.md` files.", "nova-reyes", "open", &[("enhancement", "a2eeef")], &["kai-tanaka"], 1, 3.),
                is(36, "Crash when attaching very large images", "Fixed in 0.9.2.", "kai-tanaka", "closed", &[("bug", "d73a4a")], &[], 3, 12.),
            ],
        );
        let c = |author: &str, body: &str, d: f32| Comment { author: author.into(), body: body.into(), time: ago(d) };
        self.comments.insert((path.clone(), 41), vec![c("kai-tanaka", "Looks great. The gradient on the sidebar is lovely.", 0.25), c("leo-brandt", "Can we check contrast on the dimmed text? It feels a little low.", 0.2), c("mira-okafor", "Good catch, bumped it to 4.5:1 in the last commit.", 0.1)]);
        self.comments.insert((path.clone(), 44), vec![c("leo-brandt", "I can reproduce this. Unicode normalisation, I think.", 0.35), c("mira-okafor", "Happy to review a fix whenever it's ready.", 0.3)]);
        self.repo_labels.insert(path.clone(), vec![("bug".into(), "d73a4a".into()), ("enhancement".into(), "a2eeef".into()), ("design".into(), "7057ff".into()), ("docs".into(), "0075ca".into()), ("good first issue".into(), "008672".into()), ("help wanted".into(), "e4e669".into())]);
        self.repo_assignees.insert(path, ["nova-reyes", "kai-tanaka", "mira-okafor", "leo-brandt"].iter().map(|s| s.to_string()).collect());
    }

    /// Wait for `<demo>/go`, then play `<demo>/timeline.json`.
    pub fn demo_play(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dir) = store::demo_dir() else { return };
        cx.spawn_in(window, async move |this, cx| {
            while !dir.join("go").exists() {
                cx.background_executor().timer(Duration::from_millis(50)).await;
            }
            let script: Vec<Value> = std::fs::read_to_string(dir.join("timeline.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
            let start = Instant::now();
            for step in script {
                let at = step["t"].as_f64().unwrap_or(0.);
                let wait = at - start.elapsed().as_secs_f64();
                if wait > 0. {
                    cx.background_executor().timer(Duration::from_secs_f64(wait)).await;
                }
                if this.update_in(cx, |this, window, cx| this.demo_do(&step, window, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn demo_commit_sha(&self, query: &str) -> Option<String> {
        let snap = self.snap()?;
        snap.mainline
            .iter()
            .chain(snap.branches.iter().flat_map(|b| b.own.iter().chain(std::iter::once(&b.tip))))
            .chain(snap.merged.iter().flat_map(|m| m.commits.iter()))
            .find(|c| c.subject.contains(query))
            .map(|c| c.sha.clone())
    }

    fn demo_glide(&mut self, which: &'static str, to: f32, dur: f32, cx: &mut Context<Self>) {
        let from = match which {
            "page" => -f32::from(self.page_scroll.offset().y),
            "panel" => -f32::from(self.panel_scroll.offset().y),
            _ => -f32::from(self.map_scroll.offset().x),
        };
        // `to` below zero means "as far as it goes".
        let to = if to >= 0. {
            to
        } else {
            match which {
                "page" => f32::from(self.page_scroll.max_offset().y),
                "panel" => f32::from(self.panel_scroll.max_offset().y),
                _ => f32::from(self.map_scroll.max_offset().x),
            }
        };
        cx.spawn(async move |this, cx| {
            let t0 = Instant::now();
            loop {
                let k = (t0.elapsed().as_secs_f32() / dur.max(0.01)).min(1.);
                let e = crate::motion::ease_out_cubic(k);
                let v = from + (to - from) * e;
                let ok = this
                    .update(cx, |this, cx| {
                        if which == "page" {
                            this.page_scroll.set_offset(point(px(0.), px(-v)));
                        } else if which == "panel" {
                            this.panel_scroll.set_offset(point(px(0.), px(-v)));
                        } else {
                            this.map_scroll.set_offset(point(px(-v), px(0.)));
                        }
                        cx.notify();
                    })
                    .is_ok();
                if !ok || k >= 1. {
                    break;
                }
                cx.background_executor().timer(Duration::from_millis(16)).await;
            }
        })
        .detach();
    }

    fn demo_type(&mut self, target: &str, text: String, cps: f32, cx: &mut Context<Self>) {
        let input = match target {
            "comment" => self.comment_input.clone(),
            "title" => self.issue_title.clone(),
            "body" => self.issue_body.clone(),
            _ => self.message.clone(),
        };
        cx.spawn(async move |this, cx| {
            let chars: Vec<char> = text.chars().collect();
            for n in 1..=chars.len() {
                let s: String = chars[..n].iter().collect();
                let ok = this.update(cx, |_, cx| input.update(cx, |i, cx| i.set_text(s, cx))).is_ok();
                if !ok {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs_f32(1. / cps.max(1.))).await;
            }
        })
        .detach();
    }

    fn demo_do(&mut self, a: &Value, window: &mut Window, cx: &mut Context<Self>) {
        let at = || point(px(a["x"].as_f64().unwrap_or(640.) as f32), px(a["y"].as_f64().unwrap_or(300.) as f32));
        let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
        let n = a["n"].as_u64().unwrap_or(0);
        match a["do"].as_str().unwrap_or("") {
            "flash" => {
                self.flash = Some(Instant::now());
                cx.notify();
            }
            "right" => {
                self.right.set(a["on"].as_bool().unwrap_or(true));
                cx.notify();
            }
            "left" => {
                self.left.set(a["on"].as_bool().unwrap_or(true));
                cx.notify();
            }
            "theme" => self.set_theme(if s("mode") == "light" { ThemeMode::Light } else { ThemeMode::Dark }, cx),
            "commit" => {
                if let Some(sha) = self.demo_commit_sha(&s("q")) {
                    self.open_commit(sha, at(), cx);
                }
            }
            "branch" => self.open_branch(s("name"), at(), cx),
            "pull" => self.open_pull(n, at(), cx),
            "issue" => self.open_issue(n, at(), cx),
            "close_pop" => self.close_pop(cx),
            "show_map" => match s("kind").as_str() {
                "branch" => self.show_on_map(Focus::Branch(s("name")), cx),
                _ => {
                    if let Some(sha) = self.demo_commit_sha(&s("q")) {
                        self.show_on_map(Focus::Commit(sha), cx)
                    }
                }
            },
            "scroll_page" => self.demo_glide("page", a["to"].as_f64().unwrap_or(0.) as f32, a["dur"].as_f64().unwrap_or(1.) as f32, cx),
            "scroll_map" => self.demo_glide("map", a["to"].as_f64().unwrap_or(0.) as f32, a["dur"].as_f64().unwrap_or(1.) as f32, cx),
            "scroll_panel" => self.demo_glide("panel", a["to"].as_f64().unwrap_or(0.) as f32, a["dur"].as_f64().unwrap_or(1.) as f32, cx),
            "redraw" => {
                self.map_born = Instant::now();
                self.map_scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            }
            "pick_account" => self.set_project_account(Some(s("login")), cx),
            "account_menu" => {
                self.account_menu = a["on"].as_bool().unwrap_or(true);
                cx.notify();
            }
            "type" => self.demo_type(&s("target"), s("text"), a["cps"].as_f64().unwrap_or(24.) as f32, cx),
            "focus" => {
                let h = match s("target").as_str() {
                    "comment" => self.comment_input.read(cx).handle().clone(),
                    _ => self.message.read(cx).handle().clone(),
                };
                window.focus(&h, cx);
                cx.notify();
            }
            "suggest" => self.use_suggestion(cx),
            "commit_now" => self.save(window, cx),
            "push" => self.send(cx),
            "label_edit" => self.toggle_label_edit(cx),
            "assign_edit" => self.toggle_assign_edit(cx),
            "toggle_label" => self.toggle_label(n, s("name"), s("color"), cx),
            "toggle_assignee" => self.toggle_assignee(n, s("login"), cx),
            "merge" => self.merge_pull(n, if s("method") == "squash" { "squash" } else if s("method") == "rebase" { "rebase" } else { "merge" }, cx),
            "approve" => self.review_pull(n, "APPROVE", cx),
            "close_issue" => self.set_issue_open(n, false, cx),
            "post_comment" => self.post_comment(cx),
            "new_issue" => self.open_new_issue(cx),
            "create_issue" => self.create_issue(cx),
            "more" => self.toggle_more(&s("key"), cx),
            "dismiss" => self.dismiss(cx),
            _ => {}
        }
    }
}

//! Small, blocking GitHub REST helpers. Always called from a background thread.

use crate::store::{Account, cache_dir};
use anyhow::{Result, anyhow};
use serde::Deserialize;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

const UA: &str = "clean-gitty";

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build()
        .into()
}

#[derive(Deserialize)]
struct ApiUser {
    login: String,
    id: u64,
    name: Option<String>,
    email: Option<String>,
    avatar_url: String,
}

#[derive(Deserialize)]
struct ApiEmail {
    email: String,
    primary: bool,
    verified: bool,
}

/// Check a token and learn who it belongs to.
pub fn whoami(token: &str) -> Result<Account> {
    let mut resp = agent()
        .get("https://api.github.com/user")
        .header("Authorization", &format!("Bearer {token}"))
        .header("User-Agent", UA)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|_| anyhow!("Couldn't reach GitHub. Check your internet connection."))?;
    match resp.status().as_u16() {
        200 => {}
        401 => return Err(anyhow!("GitHub didn't accept that token. Copy it again and paste the whole thing.")),
        s => return Err(anyhow!("GitHub answered with an error ({s}).")),
    }
    let user: ApiUser = resp.body_mut().read_json()?;
    let mut account = Account {
        name: user.name.unwrap_or_default(),
        email: user.email.unwrap_or_default(),
        login: user.login,
        id: user.id,
        avatar_url: user.avatar_url,
    };
    if account.email.is_empty() {
        if let Ok(mut r) = agent()
            .get("https://api.github.com/user/emails")
            .header("Authorization", &format!("Bearer {token}"))
            .header("User-Agent", UA)
            .call()
        {
            if r.status().as_u16() == 200 {
                if let Ok(list) = r.body_mut().read_json::<Vec<ApiEmail>>() {
                    if let Some(e) = list.iter().find(|e| e.primary && e.verified) {
                        account.email = e.email.clone();
                    }
                }
            }
        }
    }
    if account.email.is_empty() {
        account.email = account.noreply_email();
    }
    Ok(account)
}

/// Accounts the GitHub CLI (`gh`) is already signed in to, with their tokens.
pub fn gh_cli_accounts() -> Vec<(String, String)> {
    let Ok(out) = Command::new("gh").args(["auth", "status", "--hostname", "github.com"]).output() else {
        return vec![];
    };
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let mut logins = vec![];
    for line in text.lines() {
        // "✓ Logged in to github.com account octocat (keyring)"
        if let Some(i) = line.find(" account ") {
            let rest = &line[i + " account ".len()..];
            if let Some(login) = rest.split_whitespace().next() {
                logins.push(login.to_string());
            }
        }
    }
    logins
        .into_iter()
        .filter_map(|login| {
            let out = Command::new("gh")
                .args(["auth", "token", "--hostname", "github.com", "--user", &login])
                .output()
                .ok()?;
            let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
            (out.status.success() && !token.is_empty()).then_some((login, token))
        })
        .collect()
}

/// A token the GitHub CLI already holds for this account, if `gh` is installed.
pub fn gh_token(login: &str) -> Option<String> {
    let out = Command::new("gh").args(["auth", "token", "--hostname", "github.com", "--user", login]).output().ok()?;
    let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !token.is_empty()).then_some(token)
}

pub fn avatar_path(login: &str) -> PathBuf {
    cache_dir().join("avatars").join(format!("{}.png", login.to_lowercase()))
}

/// Download (once a day at most) and return the local avatar file.
pub fn ensure_avatar(login: &str) -> Option<PathBuf> {
    let path = avatar_path(login);
    if let Ok(meta) = std::fs::metadata(&path) {
        let fresh = meta.modified().ok().and_then(|m| m.elapsed().ok()).map(|e| e < Duration::from_secs(86400)).unwrap_or(false);
        if fresh && meta.len() > 0 {
            return Some(path);
        }
    }
    let url = format!("https://avatars.githubusercontent.com/{login}?s=96");
    let mut resp = agent().get(&url).header("User-Agent", UA).call().ok()?;
    if resp.status().as_u16() != 200 {
        return path.exists().then_some(path);
    }
    let bytes = resp.body_mut().read_to_vec().ok()?;
    std::fs::create_dir_all(path.parent()?).ok()?;
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

/// `1234+octocat@users.noreply.github.com` → `octocat`.
pub fn login_from_email(email: &str) -> Option<String> {
    let local = email.strip_suffix("@users.noreply.github.com")?;
    Some(local.rsplit('+').next()?.to_string())
}

#[derive(Deserialize)]
struct ApiCommit {
    author: Option<ApiLogin>,
}
#[derive(Deserialize)]
struct ApiLogin {
    login: String,
}

/// Ask GitHub which account made a given save.
pub fn author_of(owner: &str, repo: &str, sha: &str, token: Option<&str>) -> Option<String> {
    let mut req = agent()
        .get(&format!("https://api.github.com/repos/{owner}/{repo}/commits/{sha}"))
        .header("User-Agent", UA)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut resp = req.call().ok()?;
    if resp.status().as_u16() != 200 {
        return None;
    }
    resp.body_mut().read_json::<ApiCommit>().ok()?.author.map(|a| a.login)
}


/// A pull request, as much as the app shows.
#[derive(Clone, Debug)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: String,
    /// "open", "merged" or "closed".
    pub state: String,
    pub draft: bool,
    pub head: String,
    pub base: String,
    pub updated: i64,
    pub url: String,
}

#[derive(Deserialize)]
struct ApiRef {
    #[serde(rename = "ref")]
    name: String,
}

#[derive(Deserialize)]
struct ApiPull {
    number: u64,
    title: String,
    body: Option<String>,
    state: String,
    draft: Option<bool>,
    merged_at: Option<String>,
    html_url: String,
    updated_at: String,
    user: Option<ApiLogin>,
    head: ApiRef,
    base: ApiRef,
}

/// "2026-12-18T10:20:30Z" to unix seconds.
fn iso_to_unix(s: &str) -> i64 {
    let n = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
    let (y, m, d, hh, mm, ss) = (n(0, 4), n(5, 7), n(8, 10), n(11, 13), n(14, 16), n(17, 19));
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe - 719468) * 86400 + hh * 3600 + mm * 60 + ss
}

/// The latest pull requests of a repository, open ones first.
pub fn list_pulls(owner: &str, repo: &str, token: Option<&str>) -> Result<Vec<Pull>> {
    let mut req = agent()
        .get(&format!("https://api.github.com/repos/{owner}/{repo}/pulls?state=all&per_page=30&sort=updated&direction=desc"))
        .header("User-Agent", UA)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut resp = req.call().map_err(|_| anyhow!("Couldn't reach GitHub."))?;
    if resp.status().as_u16() != 200 {
        return Err(anyhow!("GitHub answered {}.", resp.status().as_u16()));
    }
    let api: Vec<ApiPull> = resp.body_mut().read_json()?;
    let mut out: Vec<Pull> = api
        .into_iter()
        .map(|p| Pull {
            number: p.number,
            title: p.title,
            body: p.body.unwrap_or_default().replace('\r', ""),
            author: p.user.map(|u| u.login).unwrap_or_default(),
            state: if p.merged_at.is_some() { "merged".into() } else { p.state },
            draft: p.draft.unwrap_or(false),
            head: p.head.name,
            base: p.base.name,
            updated: iso_to_unix(&p.updated_at),
            url: p.html_url,
        })
        .collect();
    out.sort_by_key(|p| p.state != "open");
    Ok(out)
}


/// An issue, as much as the app shows.
#[derive(Clone, Debug)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: String,
    /// "open" or "closed".
    pub state: String,
    pub labels: Vec<(String, String)>,
    pub assignees: Vec<String>,
    pub comments: u64,
    pub updated: i64,
    pub url: String,
}

#[derive(Deserialize)]
struct ApiLabel {
    name: String,
    color: String,
}

#[derive(Deserialize)]
struct ApiIssue {
    number: u64,
    title: String,
    body: Option<String>,
    state: String,
    html_url: String,
    updated_at: String,
    comments: u64,
    user: Option<ApiLogin>,
    #[serde(default)]
    labels: Vec<ApiLabel>,
    #[serde(default)]
    assignees: Vec<ApiLogin>,
    pull_request: Option<serde_json::Value>,
}

/// The latest issues of a repository (pull requests filtered out), open ones first.
pub fn list_issues(owner: &str, repo: &str, token: Option<&str>) -> Result<Vec<Issue>> {
    let mut req = agent()
        .get(&format!("https://api.github.com/repos/{owner}/{repo}/issues?state=all&per_page=40&sort=updated&direction=desc"))
        .header("User-Agent", UA)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut resp = req.call().map_err(|_| anyhow!("Couldn't reach GitHub."))?;
    if resp.status().as_u16() != 200 {
        return Err(anyhow!("GitHub answered {}.", resp.status().as_u16()));
    }
    let api: Vec<ApiIssue> = resp.body_mut().read_json()?;
    let mut out: Vec<Issue> = api
        .into_iter()
        .filter(|i| i.pull_request.is_none())
        .map(|i| Issue {
            number: i.number,
            title: i.title,
            body: i.body.unwrap_or_default().replace('\r', ""),
            author: i.user.map(|u| u.login).unwrap_or_default(),
            state: i.state,
            labels: i.labels.into_iter().map(|l| (l.name, l.color)).collect(),
            assignees: i.assignees.into_iter().map(|a| a.login).collect(),
            comments: i.comments,
            updated: iso_to_unix(&i.updated_at),
            url: i.html_url,
        })
        .collect();
    out.sort_by_key(|i| i.state != "open");
    Ok(out)
}


// ---- writing to GitHub ------------------------------------------------------------------

fn authed<B>(r: ureq::RequestBuilder<B>, token: Option<&str>) -> ureq::RequestBuilder<B> {
    let r = r.header("User-Agent", UA).header("Accept", "application/vnd.github+json");
    match token {
        Some(t) => r.header("Authorization", &format!("Bearer {t}")),
        None => r,
    }
}

fn explain(status: u16) -> anyhow::Error {
    match status {
        401 => anyhow!("GitHub didn't accept this account's sign-in."),
        403 | 404 => anyhow!("This account isn't allowed to do that on this project."),
        410 => anyhow!("Issues are turned off for this project."),
        405 | 409 => anyhow!("GitHub can't do that right now (conflicts, failing checks or branch protection may be in the way)."),
        422 => anyhow!("GitHub refused that. Check the text and try again."),
        s => anyhow!("GitHub answered with an error ({s})."),
    }
}

fn write(method: &str, url: &str, token: Option<&str>, body: serde_json::Value) -> Result<ureq::http::Response<ureq::Body>> {
    if token.is_none() {
        return Err(anyhow!("Sign in to GitHub (top right, your account) to do that."));
    }
    let a = agent();
    let resp = match method {
        "PATCH" => authed(a.patch(url), token).send_json(&body),
        "PUT" => authed(a.put(url), token).send_json(&body),
        _ => authed(a.post(url), token).send_json(&body),
    }
    .map_err(|_| anyhow!("Couldn't reach GitHub. Check your internet connection."))?;
    match resp.status().as_u16() {
        200 | 201 => Ok(resp),
        s => Err(explain(s)),
    }
}

/// A comment on an issue or pull request.
#[derive(Clone, Debug)]
pub struct Comment {
    pub author: String,
    pub body: String,
    pub time: i64,
}

#[derive(Deserialize)]
struct ApiComment {
    body: Option<String>,
    created_at: String,
    user: Option<ApiLogin>,
}

pub fn list_comments(owner: &str, repo: &str, number: u64, token: Option<&str>) -> Result<Vec<Comment>> {
    let mut req = agent()
        .get(&format!("https://api.github.com/repos/{owner}/{repo}/issues/{number}/comments?per_page=50"))
        .header("User-Agent", UA)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut resp = req.call().map_err(|_| anyhow!("Couldn't reach GitHub."))?;
    if resp.status().as_u16() != 200 {
        return Err(explain(resp.status().as_u16()));
    }
    let api: Vec<ApiComment> = resp.body_mut().read_json()?;
    Ok(api
        .into_iter()
        .map(|c| Comment { author: c.user.map(|u| u.login).unwrap_or_default(), body: c.body.unwrap_or_default().replace('\r', ""), time: iso_to_unix(&c.created_at) })
        .collect())
}

pub fn add_comment(owner: &str, repo: &str, number: u64, body: &str, token: Option<&str>) -> Result<()> {
    write("POST", &format!("https://api.github.com/repos/{owner}/{repo}/issues/{number}/comments"), token, serde_json::json!({ "body": body })).map(|_| ())
}

pub fn set_issue_open(owner: &str, repo: &str, number: u64, open: bool, token: Option<&str>) -> Result<()> {
    write("PATCH", &format!("https://api.github.com/repos/{owner}/{repo}/issues/{number}"), token, serde_json::json!({ "state": if open { "open" } else { "closed" } })).map(|_| ())
}

#[derive(Deserialize)]
struct ApiNumber {
    number: u64,
}

pub fn create_issue(owner: &str, repo: &str, title: &str, body: &str, token: Option<&str>) -> Result<u64> {
    let mut resp = write("POST", &format!("https://api.github.com/repos/{owner}/{repo}/issues"), token, serde_json::json!({ "title": title, "body": body }))?;
    Ok(resp.body_mut().read_json::<ApiNumber>()?.number)
}

pub fn repo_labels(owner: &str, repo: &str, token: Option<&str>) -> Result<Vec<(String, String)>> {
    let mut req = agent()
        .get(&format!("https://api.github.com/repos/{owner}/{repo}/labels?per_page=100"))
        .header("User-Agent", UA)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut resp = req.call().map_err(|_| anyhow!("Couldn't reach GitHub."))?;
    if resp.status().as_u16() != 200 {
        return Err(explain(resp.status().as_u16()));
    }
    let api: Vec<ApiLabel> = resp.body_mut().read_json()?;
    Ok(api.into_iter().map(|l| (l.name, l.color)).collect())
}

pub fn set_labels(owner: &str, repo: &str, number: u64, labels: &[String], token: Option<&str>) -> Result<()> {
    write("PUT", &format!("https://api.github.com/repos/{owner}/{repo}/issues/{number}/labels"), token, serde_json::json!({ "labels": labels })).map(|_| ())
}


pub fn update_issue(owner: &str, repo: &str, number: u64, title: &str, body: &str, token: Option<&str>) -> Result<()> {
    write("PATCH", &format!("https://api.github.com/repos/{owner}/{repo}/issues/{number}"), token, serde_json::json!({ "title": title, "body": body })).map(|_| ())
}

pub fn set_assignees(owner: &str, repo: &str, number: u64, logins: &[String], token: Option<&str>) -> Result<()> {
    write("PATCH", &format!("https://api.github.com/repos/{owner}/{repo}/issues/{number}"), token, serde_json::json!({ "assignees": logins })).map(|_| ())
}

/// People who can be assigned to issues in this repository.
pub fn repo_assignees(owner: &str, repo: &str, token: Option<&str>) -> Result<Vec<String>> {
    let mut req = agent()
        .get(&format!("https://api.github.com/repos/{owner}/{repo}/assignees?per_page=100"))
        .header("User-Agent", UA)
        .header("Accept", "application/vnd.github+json");
    if let Some(t) = token {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut resp = req.call().map_err(|_| anyhow!("Couldn't reach GitHub."))?;
    if resp.status().as_u16() != 200 {
        return Err(explain(resp.status().as_u16()));
    }
    let api: Vec<ApiLogin> = resp.body_mut().read_json()?;
    Ok(api.into_iter().map(|u| u.login).collect())
}

/// `method` is "merge", "squash" or "rebase".
pub fn merge_pull(owner: &str, repo: &str, number: u64, method: &str, token: Option<&str>) -> Result<()> {
    write("PUT", &format!("https://api.github.com/repos/{owner}/{repo}/pulls/{number}/merge"), token, serde_json::json!({ "merge_method": method })).map(|_| ())
}

pub fn set_pull_open(owner: &str, repo: &str, number: u64, open: bool, token: Option<&str>) -> Result<()> {
    write("PATCH", &format!("https://api.github.com/repos/{owner}/{repo}/pulls/{number}"), token, serde_json::json!({ "state": if open { "open" } else { "closed" } })).map(|_| ())
}

/// `event` is "APPROVE", "REQUEST_CHANGES" or "COMMENT".
pub fn review_pull(owner: &str, repo: &str, number: u64, event: &str, body: &str, token: Option<&str>) -> Result<()> {
    write("POST", &format!("https://api.github.com/repos/{owner}/{repo}/pulls/{number}/reviews"), token, serde_json::json!({ "event": event, "body": body })).map(|_| ())
}

#[cfg(test)]
mod live {
    //! Runs against a real scratch repository: `GH_TEST_REPO=owner/name GH_TEST_USER=login cargo test live -- --ignored --nocapture`
    use super::*;

    #[test]
    #[ignore]
    fn issues_and_pulls_round_trip() {
        let repo_full = std::env::var("GH_TEST_REPO").unwrap();
        let user = std::env::var("GH_TEST_USER").unwrap();
        let (o, r) = repo_full.split_once('/').unwrap();
        let tok = gh_token(&user).expect("token");
        let t = Some(tok.as_str());

        // issues
        let n = create_issue(o, r, "Test issue", "first body", t).unwrap();
        println!("created #{n}");
        add_comment(o, r, n, "hello from the test", t).unwrap();
        let cs = list_comments(o, r, n, t).unwrap();
        assert_eq!(cs.len(), 1);
        assert_eq!(cs[0].body, "hello from the test");
        let labels = repo_labels(o, r, t).unwrap();
        assert!(!labels.is_empty(), "repo has default labels");
        set_labels(o, r, n, &[labels[0].0.clone()], t).unwrap();
        let people = repo_assignees(o, r, t).unwrap();
        assert!(people.iter().any(|p| p.eq_ignore_ascii_case(&user)));
        set_assignees(o, r, n, &[user.clone()], t).unwrap();
        update_issue(o, r, n, "Test issue (edited)", "second body", t).unwrap();
        let list = list_issues(o, r, t).unwrap();
        let i = list.iter().find(|i| i.number == n).unwrap();
        assert_eq!(i.title, "Test issue (edited)");
        assert_eq!(i.body, "second body");
        assert_eq!(i.labels.len(), 1);
        assert_eq!(i.assignees.len(), 1);
        assert_eq!(i.state, "open");
        set_issue_open(o, r, n, false, t).unwrap();
        assert_eq!(list_issues(o, r, t).unwrap().iter().find(|i| i.number == n).unwrap().state, "closed");
        set_issue_open(o, r, n, true, t).unwrap();
        assert_eq!(list_issues(o, r, t).unwrap().iter().find(|i| i.number == n).unwrap().state, "open");
        // pull requests never show up as issues
        assert!(list_issues(o, r, t).unwrap().iter().all(|i| i.title != "Test PR"));

        // pull requests
        let pulls = list_pulls(o, r, t).unwrap();
        let p = pulls.iter().find(|p| p.title == "Test PR").expect("pr").number;
        assert_eq!(pulls.iter().find(|x| x.number == p).unwrap().state, "open");
        add_comment(o, r, p, "pr comment", t).unwrap();
        review_pull(o, r, p, "COMMENT", "looks fine", t).unwrap();
        // approving your own pull request is refused by GitHub; that must surface as an error
        assert!(review_pull(o, r, p, "APPROVE", "", t).is_err());
        set_pull_open(o, r, p, false, t).unwrap();
        assert_eq!(list_pulls(o, r, t).unwrap().iter().find(|x| x.number == p).unwrap().state, "closed");
        set_pull_open(o, r, p, true, t).unwrap();
        merge_pull(o, r, p, "squash", t).unwrap();
        assert_eq!(list_pulls(o, r, t).unwrap().iter().find(|x| x.number == p).unwrap().state, "merged");
    }
}

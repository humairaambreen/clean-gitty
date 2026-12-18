#!/usr/bin/env python3
"""Builds a made-up project ("lumen") with made-up people, for filming the app. Nothing real in it.
usage: make_demo.py <folder>"""
import json, os, random, shutil, subprocess, sys, time

root = os.path.abspath(sys.argv[1])
shutil.rmtree(root, ignore_errors=True)
os.makedirs(root)
repo, origin = os.path.join(root, "lumen"), os.path.join(root, "origin.git")
random.seed(7)
NOW = int(time.time())
P = {
    "nova": ("Nova Reyes", "nova@lumen.example"),
    "kai": ("Kai Tanaka", "kai@lumen.example"),
    "mira": ("Mira Okafor", "mira@lumen.example"),
    "leo": ("Leo Brandt", "leo@lumen.example"),
}

def git(*args, who=None, days=None, cwd=None, check=True):
    env = dict(os.environ, GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_SYSTEM="/dev/null", GIT_TERMINAL_PROMPT="0")
    if who:
        n, e = P[who]
        env.update(GIT_AUTHOR_NAME=n, GIT_AUTHOR_EMAIL=e, GIT_COMMITTER_NAME=n, GIT_COMMITTER_EMAIL=e)
    if days is not None:
        d = f"{NOW - int(days * 86400)} +0000"
        env.update(GIT_AUTHOR_DATE=d, GIT_COMMITTER_DATE=d)
    return subprocess.run(["git", *args], cwd=cwd or repo, env=env, check=check, capture_output=True, text=True).stdout.strip()

LINES = ["const store = createStore()", "export function open(note) {", "  return render(note.title)", "}", "// keep this in sync with the sidebar", "const delay = 250", "if (!ready) return null", "emit('changed', id)", "state.notes.push(note)", "await flush()", ".card { padding: 16px }", ".card:hover { opacity: .9 }", "--accent: #6ea8ff;", "function debounce(fn, ms) {", "  let t; return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms) }", "}", "log.info('saved', note.id)", "return notes.filter(n => !n.archived)"]

def edit(files, add=6, drop=0):
    for f in files:
        p = os.path.join(repo, f)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        old = open(p).read().splitlines() if os.path.exists(p) else []
        if drop and len(old) > drop:
            old = old[: len(old) - drop]
        old += [random.choice(LINES) + f"  // {random.randint(100, 999)}" for _ in range(add)]
        open(p, "w").write("\n".join(old) + "\n")

def commit(who, days, msg, files, add=6, drop=0):
    edit(files, add, drop)
    git("add", "-A")
    git("commit", "-m", msg, who=who, days=days)

def merge(branch, who, days, msg):
    git("merge", "--no-ff", branch, "-m", msg, who=who, days=days)

git("init", "-q", "-b", "main", cwd=root) if False else None
os.makedirs(repo)
git("init", "-q", "-b", "main")
git("config", "user.name", P["nova"][0]); git("config", "user.email", P["nova"][1]); git("config", "gc.auto", "0")
src = ["src/app.ts", "src/store.ts", "src/editor.ts", "src/sync.ts", "src/theme.css", "src/search.ts", "README.md"]

main_msgs = [("nova", 25, "Start the Lumen notes app", src[:3]), ("kai", 24, "Add local storage for notes", ["src/store.ts"]), ("nova", 23, "Build the note editor", ["src/editor.ts"]), ("mira", 22, "Add base theme and typography", ["src/theme.css"]), ("kai", 21, "Add search across titles", ["src/search.ts"]), ("nova", 20, "Show word count in the editor", ["src/editor.ts"])]
for w, d, m, f in main_msgs:
    commit(w, d, m, f)

git("checkout", "-q", "-b", "docs/getting-started")
for d, m in [(19.5, "Draft the getting started guide"), (19, "Add screenshots to the guide"), (18.5, "Explain keyboard shortcuts"), (18, "Proofread the guide")]:
    commit("leo", d, m, ["README.md"], add=4)
git("checkout", "-q", "main")
commit("kai", 17.5, "Debounce autosave", ["src/store.ts"])
merge("docs/getting-started", "nova", 17, "Merge pull request #37 from lumen-labs/docs/getting-started")

git("checkout", "-q", "-b", "fix/sync-timeout")
for d, m in [(15.5, "Retry sync with backoff"), (15, "Show sync errors in the status bar"), (14.5, "Add a test for slow networks")]:
    commit("kai", d, m, ["src/sync.ts"])
git("checkout", "-q", "main")
commit("mira", 14, "Polish the sidebar spacing", ["src/theme.css"])
merge("fix/sync-timeout", "nova", 13.5, "Merge pull request #38 from lumen-labs/fix/sync-timeout")
for w, d, m, f in [("nova", 13, "Pin notes to the top", ["src/app.ts", "src/store.ts"]), ("leo", 12, "Add empty state for new vaults", ["src/app.ts"]), ("kai", 11, "Speed up note search", ["src/search.ts"]), ("mira", 10, "Tune the dark theme colors", ["src/theme.css"])]:
    commit(w, d, m, f)

git("checkout", "-q", "-b", "refactor/storage-layer", "main~2")
for d, m, f in [(11.5, "Introduce a storage interface", ["src/store.ts"]), (10.5, "Move notes into transactions", ["src/store.ts"]), (9.5, "Add a write-ahead log", ["src/store.ts", "src/sync.ts"]), (8, "Migrate old vaults on open", ["src/store.ts"]), (6.5, "Cover migrations with tests", ["src/store.ts"]), (4.5, "Document the storage format", ["README.md"])]:
    commit("kai", d, m, f)

git("checkout", "-q", "main")
git("checkout", "-q", "-b", "feature/aurora-theme", "main~1")
for d, m in [(8, "Sketch the Aurora palette"), (7, "Add gradient tokens"), (6, "Make the sidebar translucent"), (5, "Adapt contrast to the wallpaper"), (3.5, "Raise dimmed text contrast"), (2.5, "Add the theme picker")]:
    commit("mira", d, m, ["src/theme.css", "src/app.ts"], add=5)

git("checkout", "-q", "main")
commit("leo", 7, "Fix tab order in the editor toolbar", ["src/editor.ts"])
commit("nova", 5.5, "Release 0.9.2", ["README.md"], add=2)

git("checkout", "-q", "-b", "feature/quick-capture", "main")
commit("nova", 4, "Add the quick capture window", ["src/app.ts", "src/editor.ts"])
commit("nova", 2.2, "Register a global shortcut", ["src/app.ts"])

# the remote: everything pushed so far
subprocess.run(["git", "init", "-q", "--bare", "-b", "main", origin], check=True)
git("remote", "add", "origin", origin)
git("push", "-q", "origin", "--all")
git("branch", "--set-upstream-to=origin/feature/quick-capture", "feature/quick-capture")
# one more commit that exists only on this computer
commit("nova", 0.4, "Remember the last capture position", ["src/app.ts"])

# unsaved work: a mix of edits, a delete and new files
edit(["src/app.ts"], add=38, drop=3)
edit(["src/editor.ts"], add=14)
edit(["src/theme.css"], add=52, drop=6)
edit(["src/search.ts"], add=9, drop=9)
edit(["README.md"], add=5)
edit(["src/store.ts"], add=22, drop=2)
for f, n in [("src/capture.ts", 44), ("src/shortcuts.ts", 18), ("docs/capture.md", 12)]:
    edit([f], add=n)
os.remove(os.path.join(repo, "src/sync.ts"))

os.makedirs(os.path.join(root, "config"))
json.dump({"projects": [{"path": repo, "account": "nova-reyes"}], "accounts": [{"login": "nova-reyes", "name": "Nova Reyes", "id": 1, "email": P["nova"][1], "avatar_url": ""}, {"login": "nova-studio", "name": "Nova Studio", "id": 2, "email": "studio@lumen.example", "avatar_url": ""}, {"login": "nova-oss", "name": "Nova Open Source", "id": 3, "email": "oss@lumen.example", "avatar_url": ""}], "theme": "Dark", "selected": repo, "known_authors": {P[k][1]: n for k, n in [("nova","nova-reyes"),("kai","kai-tanaka"),("mira","mira-okafor"),("leo","leo-brandt")]}}, open(os.path.join(root, "config", "settings.json"), "w"))
print("ok", repo)

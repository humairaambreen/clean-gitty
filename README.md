<p align="center">
  <img src="assets/icon-1024.png" width="120" alt="Clean Gitty, a sleepy cat">
</p>

<h1 align="center">Clean Gitty</h1>

<p align="center"><b>See your work, clearly.</b><br>
A calm desktop app for Git and GitHub. It draws your history as a map you can actually read.</p>

<p align="center">
  <a href="promo/clean-gitty-promo.mp4"><b>▶ Watch the 72-second tour</b></a>
  &nbsp;·&nbsp;
  <a href="../../releases/latest"><b>Download</b></a>
</p>

<p align="center">
  <img src="docs/screenshots/map.jpg" alt="The branch map" width="900">
</p>

---

## Why this exists

Git history is a maze. Branches, hashes, conflicts, "detached HEAD", a push that gets
rejected for reasons the terminal explains in a language nobody speaks. Most Git apps
either hide everything behind buttons or show you the same wall of hashes with a nicer font.

Clean Gitty tries something different. It draws your repo like a transit map, uses plain
words, and keeps the real `git` command one hover away so you learn as you go. It is
made to be readable by someone who has never opened a terminal, and still quick for someone
who lives in one.

Everything you see in the screenshots and in the video is dummy data.

## Switch profiles, not tabs

This is the part most Git apps don't have.

If you have a personal GitHub account, a work one and an open-source one, you already know the
pain: commit with the wrong name once and it's in the history forever. Clean Gitty lets you add
as many accounts as you like and **pick which one each project uses**, from a menu in the top bar.

<p align="center">
  <img src="docs/screenshots/profiles.jpg" alt="Switching between three profiles" width="780">
</p>

- One click switches the profile for the current project. The name in the top bar changes with it.
- Each profile has its own name, email and token, so commits, pushes and pull requests go out as
  the right person.
- Each project remembers its profile. Open it next week and it's still the right one.
- Or choose **Pick automatically** and it uses the account that owns the repo.
- Add profiles by pasting a token, or import everyone you're already signed into with the GitHub CLI
  (`gh auth login`). Imported accounts are read from `gh`, so there is **no keychain prompt**.

## Download

Grab the latest build from the [Releases page](../../releases/latest).

| Your computer | File | Notes |
| --- | --- | --- |
| macOS (Apple Silicon) | `Clean-Gitty-macos-arm64.zip` | Unzip, drag to Applications. The app isn't signed, so the first time use **right-click → Open**. |
| Windows 10/11 (64-bit) | `Clean-Gitty-windows-x64.zip` | Unzip and run `clean-gitty.exe`. |
| Linux (64-bit) | `Clean-Gitty-linux-x64.tar.gz` | Needs Git, Vulkan and Wayland/X11. Extract and run `./clean-gitty`. |

You need [Git](https://git-scm.com) installed. Nothing else.

> The Windows and Linux builds come from GitHub Actions and have not been tried on real machines yet.
> If something is off, please open an issue.

Prefer building it yourself? Skip to [Build from source](#build-from-source).

## Everything it does

### The map

- Your history drawn as lines. **Main is the top line**, branches curve down where they split off and
  run to the right, so the newest work is always on the right edge.
- Branches that were already merged curve back up into main where they joined.
- Each branch shows the **face and name** of whoever worked on it last. Your branch is blue.
- **Three states you can read at a glance:**
  - solid circle: pushed to GitHub
  - hollow circle: committed, only on this computer
  - dashed ring and dashed line: changes you haven't committed yet
- **A soft wave follows your latest pushed work**, so you can see where the remote really is.
- **Show on map** buttons on commit cards, branch cards and the sidebar branch rows. Click, and the
  map scrolls there and lights the spot up.

### Commit and push

- A list of everything you've changed, with a small +/− bar per file and totals up top.
- **A suggested commit message** is already in the box ("Update README.md, capture.md and 8 more").
  Leave it empty and it commits with the suggestion. It's rule-based. No AI, nothing leaves your machine.
- One **Commit** button, one **Push** button that shows how many commits are waiting.
- **Undo last commit**, allowed only while it hasn't been pushed.
- **Pull**, **New branch** and a refresh button are in the top bar.
- Notes get light formatting where it helps: the title, `code`, links, bullets and trailers like
  `Co-authored-by`. (GitHub doesn't render Markdown in commit messages, and neither does this.)

<p align="center">
  <img src="docs/screenshots/message.jpg" alt="Uncommitted files and the commit box" width="780">
</p>

### Commit and branch cards

- Click any commit and a card opens right where you clicked: who made it, when, the full message,
  the short hash with a copy button, and every file it touched.
- **Create branch here** starts a branch from that exact commit.
- Branch cards show the commits that branch is ahead by, with the same show-on-map shortcut.
- Cards keep their header and buttons fixed. Only the list inside scrolls.

<p align="center">
  <img src="docs/screenshots/commit.jpg" alt="A commit card" width="780">
</p>

### Pull requests

- Open pull requests show in the sidebar with a status dot (open, draft, merged, closed).
- Click one for its card: title, author, `head → main`, the description, and the whole comment thread.
- **Approve** or **Request changes**.
- **Merge**, **Squash** or **Rebase**. Each asks for a second click to confirm, so you can't do it by accident.
- **Close** and **Reopen**.
- **Check out** the branch locally, **Show on map**, or **Open in browser**.
- Write a comment right in the card.

<p align="center">
  <img src="docs/screenshots/pr.jpg" alt="A pull request card" width="780">
</p>

### Issues

- Issues show in the sidebar, open ones first.
- **Create** an issue with the **+** next to *Issues*: a title and a description.
- **Label** it, using the repo's real labels.
- **Assign** people from the repo's real list.
- **Edit** the title and body, **close** it, **reopen** it, and comment on it.

<p align="center">
  <img src="docs/screenshots/issue.jpg" alt="An issue card with labels" width="780">
</p>

### The sidebar

- **Activity:** commits over the last 30 days as a smooth chart.
- **People:** everyone who's committed, with a tiny activity line each.
- **Pull requests**, **Issues** and **Branches**, a few of each, with **View all** to expand.

### Projects

- Add as many repositories as you want and switch between them from the panel on the left.
- A repo that isn't initialised yet gets an **Initialize repository** button.

### When Git gets in your way

Every one of these is a real Git error, turned into one plain sentence with a button that fixes it.

| What happens | What you see |
| --- | --- |
| "Your local changes would be overwritten" when switching branch | **Stash changes** and switch in one click |
| Push rejected, non-fast-forward | "Pull first", then **Merge them** if needed |
| Committed too early | **Undo last commit** |
| Detached HEAD, merge in progress | A plain banner that says what to do |
| Cryptic Git or GitHub errors | One sentence, no exit codes |
| Wrong account | Switch the profile (see above) |

Every button shows its real command in a tooltip (`git push`, `git stash`, …) so it quietly teaches Git
as you go.

### Looks

- **Dark and light**, both pure and quiet: black or white page, thin lines, colour only where it means something.
- **Glass panels** with real backdrop blur, a progressive blur under the top bar, no shadows and no borders.
- Smooth cards that grow out of what you click, and `Esc` closes whatever is on top.
- A very sleepy cat for an icon.

<p align="center">
  <img src="docs/screenshots/light.jpg" alt="Light theme" width="780">
</p>

### Privacy

- **No keychain prompts.** Accounts imported from the GitHub CLI are read from `gh`. Tokens you paste are
  kept in an owner-only file in the app's config folder.
- **No analytics, no AI, no accounts of ours.** The app talks to Git on your machine and to GitHub's API with
  your own token, and nothing else.
- Network lists (pull requests, issues) refresh at most every 90 seconds per project, so it won't burn
  through your rate limit.

## Signing in

Settings → GitHub accounts, then either:

1. **Make a token on GitHub.** The button opens GitHub with the right scopes already filled in
   (`repo`, `read:user`, `user:email`, `workflow`). Paste it and press Add.
2. **Use GitHub CLI accounts.** Imports every account you've signed into with `gh auth login`.

Add as many as you like. That's your list of profiles.

## Build from source

You need [Rust](https://rustup.rs) and Git. The repo pins its toolchain in `rust-toolchain.toml`.

```sh
git clone <this repo>
cd clean-gitty
cargo run --release
```

- **macOS:** only the Command Line Tools are needed. Shaders compile at runtime, so no full Xcode.
  `sh scripts/bundle.sh` builds `target/Clean Gitty.app` with the cat icon.
- **Windows:** the MSVC toolchain.
- **Linux:** the usual GPUI packages (Vulkan, Wayland/X11, `libxkbcommon`, fontconfig).

### Try it with dummy data

`tools/make_demo.py` builds a fake repo with fake people, and the app can run against it so you can click
around without touching your real projects:

```sh
python3 tools/make_demo.py /tmp/cg-demo
CLEAN_GITTY_DEMO=/tmp/cg-demo ./target/release/clean-gitty
```

In demo mode nothing goes to the network, and settings live in that folder.

### About the blur

Upstream GPUI can only blur the desktop behind the whole window. Blur for panels *inside* the window comes
from [sonorahq/gpui](https://github.com/sonorahq/gpui), a fork with the same 0.3.0 API plus `backdrop_blur`.
`Cargo.toml` pins it to one commit under `[patch.crates-io]`. Delete that block to go back to upstream GPUI;
the panels then show as solid glass without the blur.

## Where things live

```
src/
  main.rs     window, fonts, keys, Dock icon
  app.rs      state and every action (commit, push, pull, switch, pull requests, issues…)
  ui.rs       all drawing
  motion.rs   spring/morph timing for cards
  graph.rs    lays branches out as a transit map
  git.rs      talks to the git program
  github.rs   GitHub API: who am I, avatars, pull requests, issues, gh import
  suggest.rs  suggested commit messages
  input.rs    text field (wrapping, selection, IME, clipboard)
  store.rs    settings and tokens
  theme.rs    light and dark palettes
  assets.rs   icons, logo and bundled fonts
  demo.rs     scripted demo mode used for the video
tools/        demo repo generator and the scripts behind the promo video
```

Fonts: Geist and Geist Mono by Vercel, SIL Open Font License (`assets/fonts/OFL.txt`).

## License

MIT.

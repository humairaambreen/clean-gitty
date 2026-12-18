# Clean Gitty

A desktop app for Git and GitHub, written in Rust. It draws your repository as a branch map, and you can switch between GitHub accounts per project.

<video src="https://github.com/humairaambreen/clean-gitty/raw/main/promo/clean-gitty-promo.webm" poster="docs/img/map.jpg" controls muted loop width="100%"></video>

Full quality: [`clean-gitty-promo.mp4`](promo/clean-gitty-promo.mp4) (21 MB) or [`.webm`](promo/clean-gitty-promo.webm) (12 MB).

The app is under 25 MB.

## Download

Builds are on the [Releases page](../../releases/latest).

| System | File | Notes |
| --- | --- | --- |
| macOS (Apple Silicon) | `Clean-Gitty-macos-arm64.zip` | Unzip and drag to Applications. It isn't signed, so the first time, right-click and choose Open. |
| Windows 10/11, 64-bit | `Clean-Gitty-windows-x64.zip` | Unzip and run `clean-gitty.exe`. |
| Linux, 64-bit | `Clean-Gitty-linux-x64.tar.gz` | Extract and run `./clean-gitty`. Needs Vulkan and Wayland or X11. |

You need [Git](https://git-scm.com) installed. The Windows and Linux builds come from GitHub Actions and haven't been tested on real machines yet, so open an issue if something is broken.

## Switching profiles

Most Git apps assume you have one GitHub account. If you have a personal one, a work one and an open-source one, that's how you end up committing with the wrong name.

In Clean Gitty you add as many accounts as you want and choose which one each project uses, from the account menu in the top bar.

- One click changes the profile for the current project, and the name in the top bar changes with it.
- Each profile has its own name, email and token. Commits, pushes, pull requests and issues go out as that account.
- Each project remembers its profile.
- "Pick automatically" uses the account that owns the repo.
- Add accounts by pasting a token, or import everything you're signed into with the GitHub CLI (`gh auth login`). Imported accounts are read from `gh`, so there's no keychain prompt.

<img src="docs/img/profiles.jpg" alt="The profile menu" width="760">

## What it does

**Branch map**
- Main is the top line. Branches curve down where they split off and run to the right, so the newest work is on the right edge.
- Merged branches curve back up into main where they joined.
- Each branch shows the avatar and name of whoever worked on it last. Your branch is blue.
- Solid circle: pushed. Hollow circle: committed but only on this computer. Dashed ring and dashed line: changes you haven't committed.
- A light wave runs along the latest pushed work.
- "Show on map" on commit cards, branch cards and the sidebar branch rows scrolls to that spot and highlights it.

<img src="docs/img/map.jpg" alt="The branch map" width="760">

**Committing and pushing**
- Lists every changed file with a +/- bar and totals.
- Suggests a commit message ("Update README.md, capture.md and 8 more"). If you leave the box empty it commits with the suggestion. The suggestions are rule-based, with no AI and nothing sent anywhere.
- Commit, Push (shows how many commits are waiting), Pull, New branch and refresh.
- Undo last commit, only while it hasn't been pushed.
- Create a branch from any commit.
- Stash changes when switching branches would overwrite your work.
- Commit notes get light formatting: title, `code`, links, bullets and trailers such as `Co-authored-by`.

<img src="docs/img/message.jpg" alt="Changed files and the commit box" width="760">

**Commit and branch cards**
- Click a commit for its author, time, full message, short hash with a copy button, and each file it changed.
- Branch cards show how far ahead the branch is.
- The header and buttons stay fixed and only the list scrolls.

<img src="docs/img/commit.jpg" alt="A commit card" width="760">

**Pull requests**
- Listed in the sidebar with a status dot for open, draft, merged and closed.
- The card shows the title, author, head and base branch, description and the full comment thread.
- Approve, request changes, comment.
- Merge, squash or rebase, each with a second click to confirm.
- Close and reopen.
- Check out the branch, show it on the map, or open it in the browser.

<img src="docs/img/pr.jpg" alt="A pull request card" width="760">

**Issues**
- Create an issue with the + next to Issues.
- Add or remove labels from the repo's real label list.
- Assign people from the repo's real assignee list.
- Edit the title and description, comment, close and reopen.

<img src="docs/img/issue.jpg" alt="An issue card with labels" width="760">

**Sidebar**
- Activity: commits over the last 30 days.
- People: everyone who has committed, with a small activity line.
- Pull requests, Issues and Branches, a few of each, with "View all" to expand.

<img src="docs/img/sidebar.jpg" alt="The activity sidebar" width="760">

**Projects**
- Add several repositories and switch between them from the panel on the left.
- A folder that isn't a repository yet gets an Initialize repository button.

**When Git complains**

| What Git says | What you see |
| --- | --- |
| Local changes would be overwritten | A button to stash and switch |
| Push rejected, non-fast-forward | "Pull first", then a merge button if needed |
| Committed too early | Undo last commit |
| Detached HEAD, merge in progress | A banner saying what to do |
| Other Git or GitHub errors | One plain sentence |

Every button shows the real command in its tooltip (`git push`, `git stash` and so on).

**Looks**
- Dark and light themes.
- Panels with real backdrop blur and a progressive blur under the top bar. No shadows, no borders.
- Cards grow out of the thing you click. Esc closes whatever is on top.

**Privacy**
- No keychain prompts. Tokens you paste are kept in an owner-only file in the app's config folder.
- No analytics and no AI. The app talks to Git on your machine and to the GitHub API with your own token.
- Pull request and issue lists refresh at most every 90 seconds per project to stay under the rate limit.

## Signing in

Settings, then GitHub accounts:

1. Create a token on GitHub. The button opens GitHub with the scopes already filled in (`repo`, `read:user`, `user:email`, `workflow`). Paste it and press Add.
2. Or import the accounts from the GitHub CLI.

## Build from source

You need [Rust](https://rustup.rs) and Git. The toolchain is pinned in `rust-toolchain.toml`.

```sh
cargo run --release
```

- macOS: the Command Line Tools are enough. `sh scripts/bundle.sh` builds `target/Clean Gitty.app`.
- Windows: MSVC toolchain.
- Linux: the usual GPUI packages (Vulkan, Wayland/X11, libxkbcommon, fontconfig).

### Demo mode

`tools/make_demo.py` builds a fake repository with fake people. The app can run against it, which is how the video was made:

```sh
python3 tools/make_demo.py /tmp/cg-demo
CLEAN_GITTY_DEMO=/tmp/cg-demo ./target/release/clean-gitty
```

Demo mode makes no network calls and keeps its settings inside that folder.

### Blur

Upstream GPUI can only blur the desktop behind the whole window. Blur for panels inside the window comes from [sonorahq/gpui](https://github.com/sonorahq/gpui), a fork with the same 0.3.0 API plus `backdrop_blur`. `Cargo.toml` pins one commit under `[patch.crates-io]`. Delete that block to use upstream GPUI; panels then render as solid glass.

## Source layout

```
src/
  main.rs     window, fonts, keys, Dock icon
  app.rs      state and every action
  ui.rs       drawing
  motion.rs   card animation timing
  graph.rs    branch map layout
  git.rs      runs git
  github.rs   GitHub API, avatars, pull requests, issues, gh import
  suggest.rs  commit message suggestions
  input.rs    text field
  store.rs    settings and tokens
  theme.rs    palettes
  assets.rs   icons, logo, fonts
  demo.rs     scripted demo mode
tools/        demo repo generator and the scripts behind the video
```

Fonts are Geist and Geist Mono by Vercel, under the SIL Open Font License (`assets/fonts/OFL.txt`).

## License

MIT

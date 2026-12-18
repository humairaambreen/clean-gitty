//! Drawing. One clean page: the map first, everything else below it.
//! Projects and activity float above it as glass panels that grow out of
//! their corner buttons; a save's card grows out of the save you clicked.

use crate::app::{CleanGitty, Focus, Offer, Sheet, ToastKind};
use crate::git::{ChangeKind, Commit, FileChange, Snapshot};
use crate::graph::{self, NodeKind};
use crate::motion::lerp;
use crate::theme::{FONT, MONO, R_BTN, R_CARD, R_PANEL, Theme, ThemeMode, name_color};
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, ClickEvent, Context, Div, ElementId,
    FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    PathBuilder, Pixels, Point, Render, SharedString, SpringAnimation, SpringConfig, Stateful,
    StatefulInteractiveElement, Styled, StyledImage as _, Window, canvas, deferred, div, img, point, prelude::FluentBuilder, px,
    svg,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Small building blocks

fn icon(name: &str, size: f32, color: Hsla) -> gpui::Svg {
    svg().path(SharedString::from(format!("icons/{name}.svg"))).size(px(size)).flex_none().text_color(color)
}

fn label(text: impl Into<SharedString>, t: &Theme) -> Div {
    div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(t.ink_3).child(text.into())
}

/// Every floating surface: a light real GPU backdrop blur and nothing else. No
/// tint, no border, no shadow, so you see straight through it.
fn glass(_t: &Theme) -> Div {
    div().backdrop_blur(px(28.))
}

#[derive(Clone, Copy, PartialEq)]
enum Btn {
    Primary,
    Secondary,
    Ghost,
    /// See-through, for buttons that sit on glass.
    Glass,
}

fn button(id: impl Into<ElementId>, text: impl Into<SharedString>, kind: Btn, t: &Theme) -> Stateful<Div> {
    let tt = *t;
    let text: SharedString = text.into();
    let (bg, fg) = match kind {
        Btn::Primary => (t.ink, t.bg),
        Btn::Secondary => (t.surface_2, t.ink),
        Btn::Ghost => (gpui::transparent_black(), t.ink_2),
        Btn::Glass => (t.wash, t.ink),
    };
    let b = div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(32.))
        .px(px(12.))
        .rounded(px(R_BTN))
        .bg(bg)
        .text_color(fg)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .whitespace_nowrap()
        .active(|s| s.opacity(0.8))
        .child(text);
    match kind {
        Btn::Primary => b.hover(|s| s.opacity(0.86)),
        Btn::Secondary => b.hover(move |s| s.bg(tt.hover)),
        Btn::Ghost => b.hover(move |s| s.bg(tt.hover).text_color(tt.ink)),
        Btn::Glass => b.hover(move |s| s.bg(tt.ink.opacity(0.14))),
    }
}

fn icon_button(id: impl Into<ElementId>, name: &str, t: &Theme) -> Stateful<Div> {
    let tt = *t;
    div()
        .id(id.into())
        .size(px(30.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(R_BTN))
        .cursor_pointer()
        .hover(move |s| s.bg(tt.wash))
        .active(|s| s.opacity(0.7))
        .child(icon(name, 17., t.ink_2))
}

fn disabled(b: Stateful<Div>, off: bool) -> Stateful<Div> {
    if off { b.opacity(0.4).cursor_default() } else { b }
}

fn avatar(path: Option<PathBuf>, name: &str, size: f32, t: &Theme) -> AnyElement {
    match path {
        Some(p) => img(p).size(px(size)).flex_none().rounded_full().object_fit(ObjectFit::Cover).bg(t.surface_2).into_any_element(),
        None => {
            let initials: String = name
                .split(|c: char| c.is_whitespace() || c == '-' || c == '_' || c == '.')
                .filter(|s| !s.is_empty())
                .take(2)
                .filter_map(|s| s.chars().next())
                .collect::<String>()
                .to_uppercase();
            let initials = if initials.is_empty() { "?".to_string() } else { initials };
            let c = name_color(name, t);
            div()
                .size(px(size))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(c.opacity(0.16))
                .text_color(c)
                .text_size(px((size * 0.4).max(8.)))
                .font_weight(FontWeight::SEMIBOLD)
                .child(initials)
                .into_any_element()
        }
    }
}

fn pill(text: impl Into<SharedString>, fg: Hsla, bg: Hsla) -> Div {
    div()
        .flex_none()
        .px(px(7.))
        .h(px(20.))
        .flex()
        .items_center()
        .rounded_full()
        .bg(bg)
        .text_color(fg)
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

pub fn ago(unix: i64) -> String {
    let s = (now() - unix).max(0);
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{}m ago", s / 60),
        3600..=86399 => format!("{}h ago", s / 3600),
        86400..=172799 => "yesterday".into(),
        _ if s < 86400 * 30 => format!("{}d ago", s / 86400),
        _ if s < 86400 * 365 => format!("{}mo ago", s / (86400 * 30)),
        _ => format!("{}y ago", s / (86400 * 365)),
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Saves per day for the last `days` days, oldest first.
fn day_counts(times: impl Iterator<Item = i64>, days: usize) -> Vec<f32> {
    let n = now();
    let mut v = vec![0f32; days];
    for t in times {
        let d = ((n - t).max(0) / 86400) as usize;
        if d < days {
            v[days - 1 - d] += 1.;
        }
    }
    v
}

/// A small smooth line chart with a soft fill under it.
fn sparkline(vals: Vec<f32>, w: f32, h: f32, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            if vals.len() < 2 {
                return;
            }
            let max = vals.iter().cloned().fold(1f32, f32::max);
            let o = b.origin;
            let pts: Vec<Point<Pixels>> = vals
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let x = i as f32 / (vals.len() - 1) as f32 * w;
                    let y = h - 1.5 - v / max * (h - 4.);
                    point(o.x + px(x), o.y + px(y))
                })
                .collect();
            let trace = |b: &mut PathBuilder| {
                for i in 1..pts.len() {
                    let mid = point((pts[i - 1].x + pts[i].x) / 2., (pts[i - 1].y + pts[i].y) / 2.);
                    b.curve_to(mid, pts[i - 1]);
                }
                b.line_to(pts[pts.len() - 1]);
            };
            let mut fill = PathBuilder::fill();
            fill.move_to(point(o.x, o.y + px(h)));
            fill.line_to(pts[0]);
            trace(&mut fill);
            fill.line_to(point(o.x + px(w), o.y + px(h)));
            fill.close();
            if let Ok(p) = fill.build() {
                window.paint_path(p, color.opacity(0.12));
            }
            let mut line = PathBuilder::stroke(px(1.5));
            line.move_to(pts[0]);
            trace(&mut line);
            if let Ok(p) = line.build() {
                window.paint_path(p, color);
            }
        },
    )
    .w(px(w))
    .h(px(h))
    .flex_none()
}

/// Thin bar: green share added, red share removed.
fn diffbar(added: u32, removed: u32, w: f32, t: &Theme) -> Div {
    let total = (added + removed).max(1) as f32;
    div()
        .w(px(w))
        .h(px(4.))
        .flex_none()
        .flex()
        .rounded_full()
        .overflow_hidden()
        .bg(t.line)
        .child(div().h_full().w(px(w * added as f32 / total)).bg(t.synced))
        .child(div().h_full().w(px(w * removed as f32 / total)).bg(t.danger))
}

/// One thin bar per changed file, tallest first: green = added, red = removed.
fn change_bars(changes: &[FileChange], t: &Theme) -> Div {
    const H: f32 = 44.;
    let mut v: Vec<(u32, u32)> = changes.iter().map(|f| (f.added, f.removed)).collect();
    v.sort_by(|a, b| (b.0 + b.1).cmp(&(a.0 + a.1)));
    v.truncate(14);
    let max = v.first().map(|x| x.0 + x.1).unwrap_or(1).max(1) as f32;
    div().flex().items_end().gap(px(3.)).h(px(H)).children(v.into_iter().map(|(a, r)| {
        let tot = (a + r).max(1) as f32;
        let h = (H * (a + r) as f32 / max).max(5.);
        div()
            .w(px(5.))
            .h(px(h))
            .flex()
            .flex_col()
            .rounded_full()
            .overflow_hidden()
            .child(div().w_full().flex_none().h(px(h * r as f32 / tot)).bg(t.danger))
            .child(div().w_full().flex_1().bg(t.synced))
    }))
}

fn fade_in(id: impl Into<ElementId>, el: Div) -> impl IntoElement {
    el.with_animation(id, Animation::new(Duration::from_millis(260)).with_easing(gpui::ease_out_quint()), |el, d| el.opacity(d).mt(px((1.0 - d) * 6.0)))
}

fn file_row(i: usize, f: &FileChange, t: &Theme) -> impl IntoElement {
    let tt = *t;
    let (dir, name) = match f.path.rfind('/') {
        Some(ix) => (f.path[..=ix].to_string(), f.path[ix + 1..].to_string()),
        None => (String::new(), f.path.clone()),
    };
    let kind = match f.kind {
        ChangeKind::Edited => None,
        k => Some((k.word().to_lowercase(), if k == ChangeKind::Deleted { t.danger } else if k == ChangeKind::Conflict { t.unsaved } else { t.ink_3 })),
    };
    div()
        .id(("file", i))
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .h(px(34.))
        .rounded(px(R_BTN))
        .hover(move |s| s.bg(tt.wash))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_size(px(13.))
                .whitespace_nowrap()
                .child(div().text_color(t.ink_3).flex_shrink(1.).min_w_0().overflow_hidden().text_ellipsis_start().child(dir))
                .child(div().text_color(t.ink).flex_none().child(name)),
        )
        .when_some(kind, |d, (w, c)| d.child(div().flex_none().text_size(px(11.5)).text_color(c).child(w)))
        .child(
            div()
                .flex()
                .flex_none()
                .gap(px(6.))
                .font_family(MONO)
                .text_size(px(11.5))
                .when(f.added > 0, |d| d.child(div().text_color(t.synced).child(format!("+{}", f.added))))
                .when(f.removed > 0, |d| d.child(div().text_color(t.danger).child(format!("−{}", f.removed)))),
        )
        .when(f.added + f.removed > 0, |d| d.child(diffbar(f.added, f.removed, 28., t)))
}

struct Tip {
    text: SharedString,
    sub: Option<SharedString>,
    t: Theme,
}

impl Render for Tip {
    fn render(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let t = &self.t;
        div()
            .font_family(FONT)
            .max_w(px(320.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(8.))
            .backdrop_blur(px(28.))
            .bg(if t.dark { gpui::white().opacity(0.12) } else { gpui::black().opacity(0.10) })
            .text_color(t.ink)
            .text_size(px(12.5))
            .child(self.text.clone())
            .when_some(self.sub.clone(), |d, s| d.child(div().font_family(MONO).text_size(px(11.)).opacity(0.6).mt(px(2.)).child(s)))
    }
}

fn tooltip(text: impl Into<SharedString>, sub: Option<String>, t: &Theme) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    let text = text.into();
    let sub = sub.map(SharedString::from);
    let t = *t;
    move |_w, cx| cx.new(|_| Tip { text: text.clone(), sub: sub.clone(), t }).into()
}

/// A top-bar action: no border, no fill, just an icon and a word.
fn bar_button(id: impl Into<ElementId>, name: &str, text: &str, count: Option<u32>, hot: bool, t: &Theme) -> Stateful<Div> {
    let tt = *t;
    let color = if hot { t.accent } else { t.ink_2 };
    div()
        .id(id.into())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .h(px(30.))
        .px(px(10.))
        .rounded(px(R_BTN))
        .cursor_pointer()
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color)
        .whitespace_nowrap()
        .hover(move |s| s.bg(tt.wash).text_color(if hot { tt.accent } else { tt.ink }))
        .active(|s| s.opacity(0.7))
        .child(icon(name, 15., color))
        .child(text.to_string())
        .when_some(count, |d, n| d.child(div().text_size(px(12.)).child(n.to_string())))
}

/// A progressive blur at the top of `height`. Layers are stacked and each one is
/// shorter than the last, all anchored at the top, so the blur adds up: strongest
/// at the top (`hold` is the share of the height that gets all of it), easing off
/// below. Every layer is tall, so none of them bands, and each edge only changes
/// the blur by one small step.
fn blur_strips(height: f32, n: usize, max_blur: f32, tint: Hsla, hold: f32, strength: f32) -> Div {
    let hold_h = (height * hold).round();
    // Longest layer = gentlest blur, shortest = strongest, so the bottom edge of every
    // layer is only a tiny step. Radii add up (in quadrature) to about `max_blur`.
    let b = max_blur * 3f32.sqrt() / (n as f32).powf(1.5);
    div()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(height))
        .children((0..n).map(move |k| {
            let f = k as f32 / n as f32;
            let h = hold_h + (height - hold_h) * (1. - f).powf(1.3);
            div().absolute().top_0().left_0().w_full().h(px(h)).backdrop_blur(px(b * (1. + k as f32)))
        }))
        // A soft wash on top: it hides the dark edges blur drags in from outside the
        // box, and fades out so the blur never ends on a visible line.
        .child(div().absolute().top_0().left_0().w_full().h(px(hold_h)).bg(tint.opacity(strength)))
        .child(div().absolute().top(px(hold_h)).left_0().w_full().h(px(height - hold_h)).bg(gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(tint.opacity(strength), 0.),
            gpui::linear_color_stop(tint.opacity(0.), 1.),
        )))
}

fn top_blur(t: &Theme) -> Div {
    blur_strips(TOP + 64., 14, 22., t.bg, TOP / (TOP + 64.) * 0.9, 0.5)
}

/// The three states a save can be in, as a small shape: full circle = on
/// GitHub, half circle = only on this computer, dashed ring = uncommitted.
fn glyph(kind: NodeKind, size: f32, color: Hsla, hole: Hsla) -> Div {
    let d = div().size(px(size)).flex_none().relative().rounded_full().overflow_hidden().border_2().border_color(color);
    match kind {
        NodeKind::OnGitHub => d.bg(color),
        NodeKind::OnlyHere => d.bg(hole).child(div().absolute().top_0().left_0().h_full().w(px(size / 2. - 2.)).bg(color)),
        NodeKind::NotSaved => d.border_dashed().bg(hole),
    }
}

fn card(t: &Theme) -> Div {
    div().rounded(px(R_CARD)).bg(t.surface_2)
}

// ---------------------------------------------------------------------------
// Morphing

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn at(p: Point<Pixels>, size: f32) -> Self {
        Rect { x: f32::from(p.x) - size / 2., y: f32::from(p.y) - size / 2., w: size, h: size }
    }
}

/// A glass shell that grows from `from` into `to`. The content is pinned to
/// its final place, so the shell reveals it instead of squashing it.
fn morph(from: Rect, to: Rect, r_from: f32, r_to: f32, p: f32, t: &Theme, content: AnyElement) -> Div {
    let q = p.max(0.);
    let r = Rect { x: lerp(from.x, to.x, q), y: lerp(from.y, to.y, q), w: lerp(from.w, to.w, q).max(1.), h: lerp(from.h, to.h, q).max(1.) };
    let alpha = ((p - 0.3) / 0.45).clamp(0., 1.);
    glass(t)
        .bg(if t.dark { gpui::white().opacity(0.06) } else { gpui::black().opacity(0.06) })
        .absolute()
        .left(px(r.x))
        .top(px(r.y))
        .w(px(r.w))
        .h(px(r.h))
        .rounded(px(lerp(r_from, r_to, q.min(1.))))
        .overflow_hidden()
        .occlude()
        .child(div().absolute().left(px(to.x - r.x)).top(px(to.y - r.y)).w(px(to.w)).h(px(to.h)).opacity(alpha).child(content))
}

/// Light styling for a save's note: bold title, dim trailer lines, `code`, links, bullets.
/// (GitHub itself doesn't render Markdown in commit messages, so this only styles
/// the text in place, which keeps it selectable.)
fn note_spans(text: &str, t: &Theme, title: bool) -> Vec<crate::input::Span> {
    use crate::input::Span;
    let sp = |range: std::ops::Range<usize>, color: Option<Hsla>, bold: bool, mono: bool| Span { range, color, bold, mono };
    let mut out = vec![];
    let lines: Vec<&str> = text.split('\n').collect();
    let is_trailer = |l: &str| {
        l.split_once(": ").is_some_and(|(k, _)| k.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    };
    let trailer_from = lines.iter().rposition(|l| l.trim().is_empty()).map(|i| i + 1).filter(|i| *i > 1 && *i < lines.len() && lines[*i..].iter().all(|l| is_trailer(l)));
    let mut pos = 0;
    for (n, l) in lines.iter().enumerate() {
        if (n == 0 && title) || l.starts_with('#') {
            out.push(sp(pos..pos + l.len(), None, true, false));
        } else if trailer_from.is_some_and(|f| n >= f) {
            out.push(sp(pos..pos + l.len(), Some(t.ink_3), false, false));
        } else {
            let tl = l.trim_start();
            let ind = l.len() - tl.len();
            if tl.starts_with("- ") || tl.starts_with("* ") {
                out.push(sp(pos + ind..pos + ind + 1, Some(t.ink_3), false, false));
            }
        }
        let b = l.as_bytes();
        let mut i = 0;
        while i < l.len() {
            if b[i] == b'`' {
                if let Some(j) = l[i + 1..].find('`') {
                    out.push(sp(pos + i..pos + i + j + 2, Some(t.ink), false, true));
                    i += j + 2;
                    continue;
                }
            }
            i += 1;
        }
        for key in ["https://", "http://"] {
            let mut from = 0;
            while let Some(k) = l[from..].find(key) {
                let st = from + k;
                let e = l[st..].find(char::is_whitespace).map(|x| st + x).unwrap_or(l.len());
                let e = st + l[st..e].trim_end_matches(['.', ',', ')', ';']).len();
                out.push(sp(pos + st..pos + e, Some(t.accent), false, false));
                from = e.max(st + 1);
            }
        }
        pos += l.len() + 1;
    }
    out
}

fn find_commit(snap: &Snapshot, sha: &str) -> Option<Commit> {
    snap.mainline
        .iter()
        .chain(snap.branches.iter().flat_map(|b| b.own.iter().chain(std::iter::once(&b.tip))))
        .chain(snap.merged.iter().flat_map(|m| m.commits.iter()))
        .find(|c| c.sha == sha)
        .cloned()
}

// ---------------------------------------------------------------------------

const TOP: f32 = 52.;
const ROW: f32 = 52.;
const LEFT_W: f32 = 272.;
const RIGHT_W: f32 = 304.;

/// macOS: room for the traffic lights on the left. Elsewhere: room for our own
/// minimize / maximize / close buttons on the right (the window has no native frame).
const LEFT_INSET: f32 = if cfg!(target_os = "macos") { 84. } else { 12. };
const WIN_CTRL_W: f32 = if cfg!(target_os = "macos") { 0. } else { 3. * 46. };

fn left_toggle_rect() -> Rect {
    Rect { x: LEFT_INSET, y: 11., w: 30., h: 30. }
}
fn right_toggle_rect(vw: f32) -> Rect {
    Rect { x: vw - 12. - 30. - WIN_CTRL_W, y: 11., w: 30., h: 30. }
}

/// One caption button. The window control area makes Windows treat it as the real thing
/// (hover, click, snap layouts); the hit test is answered by the OS, not a click handler.
#[cfg(not(target_os = "macos"))]
fn caption_button(id: &'static str, icon_name: &str, area: gpui::WindowControlArea, danger: bool, t: &Theme) -> impl IntoElement {
    let tt = *t;
    div()
        .id(id)
        .window_control_area(area)
        .w(px(46.))
        .h_full()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .hover(move |s| if danger { s.bg(gpui::hsla(0., 0.8, 0.5, 1.)) } else { s.bg(tt.wash) })
        .child(icon(icon_name, 15., t.ink_2))
}

impl Render for CleanGitty {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme(window);
        let vp = window.viewport_size();
        let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));

        // Overlays finish closing before their state is cleared.
        if !self.pop.visible() && self.focus != Focus::Changes {
            self.focus = Focus::Changes;
        }

        let main = self.main_area(&t, window, cx).into_any_element();
        let left = self.left.visible().then(|| self.left_panel(&t, vh, cx));
        let right = self.right.visible().then(|| self.right_panel(&t, vw, vh, cx));
        let pop = self.pop.visible().then(|| self.popover(&t, vw, vh, window, cx)).flatten();
        let sheet = self.sheet.clone().map(|s| self.sheet_view(s, &t, window, cx).into_any_element());
        let toast = self.toast_view(&t).map(|e| e.into_any_element());

        let animating = self.left.moving() || self.right.moving() || self.pop.moving();
        let flowing = self.snap().is_some_and(|s| s.is_repo) && window.is_window_active() && !cx.reduce_motion();
        if animating || flowing {
            window.request_animation_frame();
        }

        div()
            .id("root")
            .size_full()
            .relative()
            .bg(t.bg)
            .font_family(FONT)
            .text_color(t.ink)
            .on_action(cx.listener(|this, _: &crate::Dismiss, _, cx| this.dismiss(cx)))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.account_menu {
                    this.account_menu = false;
                    cx.notify();
                }
            }))
            .child(main)
            .children(left)
            .children(right)
            .children(pop)
            .children(sheet)
            .children(toast)
    }
}

impl CleanGitty {
    // ---------------------------------------------------------------- top bar

    fn top_bar(&self, t: &Theme, snap: Option<&Snapshot>, cx: &mut Context<Self>) -> impl IntoElement {
        let idx = self.selected.unwrap_or(0);
        let busy = self.busy.is_some();
        let title: Option<AnyElement> = snap.map(|s| {
            let name = crate::git::folder_name(&s.path);
            let branch = s.current.clone().unwrap_or_else(|| "no branch".into());
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .min_w_0()
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).truncate().child(name))
                .when(s.is_repo, |d| {
                    d.child(div().text_color(t.line_2).child("/"))
                        .child(div().font_family(MONO).text_size(px(12.5)).text_color(t.ink_2).truncate().child(branch))
                        .child(self.account_chip(t, idx, cx))
                })
                .into_any_element()
        });
        let actions: Option<AnyElement> = snap.filter(|s| s.is_repo).map(|s| {
            let behind = s.behind_count();
            let ahead = s.local_only_count();
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .when(s.has_remote, |d| {
                    d.child(
                        disabled(bar_button("get-latest", "down", "Pull", (behind > 0).then_some(behind), behind > 0, t), busy)
                            .tooltip(tooltip("Download new commits from GitHub", Some("git pull".into()), t))
                            .on_click(cx.listener(|this, _, _, cx| this.get_latest(false, cx))),
                    )
                    .child(
                        disabled(bar_button("send", "up", "Push", (ahead > 0).then_some(ahead), ahead > 0, t), busy)
                            .tooltip(tooltip("Upload your commits so others can see them", Some("git push".into()), t))
                            .on_click(cx.listener(|this, _, _, cx| this.send(cx))),
                    )
                })
                .child(
                    disabled(bar_button("new-branch", "plus", "New branch", None, false, t), busy)
                        .tooltip(tooltip("Try something without touching the main version", Some("git switch -c".into()), t))
                        .on_click(cx.listener(|this, _, window, cx| this.open_new_branch(window, cx))),
                )
                .child(
                    icon_button("refresh", "refresh", t)
                        .tooltip(tooltip("Fetch", Some("git fetch".into()), t))
                        .on_click(cx.listener(move |this, _, _, cx| this.fetch(idx, true, cx))),
                )
                .into_any_element()
        });
        let lt = left_toggle_rect();
        div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h(px(TOP))
            .child(top_blur(t))
            .when(cfg!(target_os = "macos"), |d| {
                d.child(div().absolute().top_0().left_0().size_full().window_control_area(gpui::WindowControlArea::Drag))
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(lt.x))
                    .right(px(12. + WIN_CTRL_W))
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        icon_button("toggle-left", "panel-left", t)
                            .when(self.left.is_open(), |d| d.bg(t.wash))
                            .tooltip(tooltip("Projects", None, t))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.left.toggle();
                                cx.notify()
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .items_center()
                            .window_control_area(gpui::WindowControlArea::Drag)
                            .children(title),
                    )
                    .children(actions)
                    .child(
                        icon_button("toggle-right", "panel-right", t)
                            .when(self.right.is_open(), |d| d.bg(t.wash))
                            .tooltip(tooltip("Activity", None, t))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.right.toggle();
                                cx.notify()
                            })),
                    ),
            )
            .when(!cfg!(target_os = "macos"), |d| d.children(Self::caption_buttons(t)))
    }

    #[cfg(not(target_os = "macos"))]
    fn caption_buttons(t: &Theme) -> Option<AnyElement> {
        use gpui::WindowControlArea as A;
        Some(
            div()
                .absolute()
                .top_0()
                .right_0()
                .h(px(TOP))
                .flex()
                .child(caption_button("win-min", "minus", A::Min, false, t))
                .child(caption_button("win-max", "square", A::Max, false, t))
                .child(caption_button("win-close", "x", A::Close, true, t))
                .into_any_element(),
        )
    }
    #[cfg(target_os = "macos")]
    fn caption_buttons(_t: &Theme) -> Option<AnyElement> {
        None
    }

    fn account_chip(&self, t: &Theme, idx: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let tt = *t;
        let acct = self.project_account(idx).cloned();
        let chosen = self.settings.projects.get(idx).and_then(|p| p.account.clone());
        let open = self.account_menu;
        let items: Vec<_> = self
            .settings
            .accounts
            .iter()
            .map(|a| {
                let login = a.login.clone();
                let is = chosen.as_deref() == Some(a.login.as_str());
                div()
                    .id(SharedString::from(format!("pick-{}", a.login)))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_2()
                    .h(px(40.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(tt.wash))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set_project_account(Some(login.clone()), cx)
                    }))
                    .child(avatar(self.avatar_for_login(&a.login), a.display_name(), 24., t))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(a.display_name().to_string()))
                            .child(div().text_size(px(11.5)).text_color(t.ink_3).child(format!("@{}", a.login))),
                    )
                    .when(is, |d| d.child(icon("check", 14., t.ink)))
            })
            .collect();
        div()
            .relative()
            .flex_none()
            .child(
                div()
                    .id("account-chip")
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .pl(px(2.))
                    .pr(px(9.))
                    .h(px(24.))
                    .rounded_full()
                    .cursor_pointer()
                    .hover(move |s| s.bg(tt.wash))
                    .tooltip(tooltip("The GitHub account used for this project", None, t))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        if this.settings.accounts.is_empty() {
                            this.sheet = Some(Sheet::Settings);
                        } else {
                            this.account_menu = !this.account_menu;
                        }
                        cx.notify()
                    }))
                    .child(match &acct {
                        Some(a) => avatar(self.avatar_for_login(&a.login), a.display_name(), 18., t),
                        None => div().size(px(18.)).rounded_full().bg(t.surface_2).flex().items_center().justify_center().child(icon("user", 11., t.ink_3)).into_any_element(),
                    })
                    .child(div().text_size(px(12.5)).text_color(t.ink).child(match &acct {
                        Some(a) => a.display_name().to_string(),
                        None => "Sign in".into(),
                    })),
            )
            .when(open, |d| {
                // Deferred so it paints above the map instead of behind it.
                d.child(deferred(
                    glass(t)
                        .bg(t.wash)
                        .id("account-menu")
                        .absolute()
                        .top(px(30.))
                        .left_0()
                        .w(px(250.))
                        .p(px(6.))
                        .rounded(px(R_CARD))
                        .occlude()
                        .child(div().px_2().pt_1().pb(px(6.)).child(label("Work on this project as", t)))
                        .children(items)
                        .child(div().my(px(4.)).h(px(1.)).bg(t.line))
                        .child(
                            div()
                                .id("pick-auto")
                                .flex()
                                .items_center()
                                .px_2()
                                .h(px(34.))
                                .rounded(px(6.))
                                .text_size(px(13.))
                                .text_color(t.ink_2)
                                .cursor_pointer()
                                .hover(move |s| s.bg(tt.wash))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.set_project_account(None, cx)
                                }))
                                .child("Pick automatically")
                                .when(chosen.is_none(), |d| d.child(div().ml_auto().child(icon("check", 14., t.ink)))),
                        )
                        .with_animation("menu-in", Animation::new(Duration::from_millis(180)).with_easing(gpui::ease_out_quint()), |d, v| d.opacity(v).top(px(24. + 6. * v))),
                ).with_priority(10))
            })
    }

    // ---------------------------------------------------------------- main

    fn main_area(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = self.current().and_then(|p| p.snap.clone());
        let content: AnyElement = if !self.git_ok {
            self.hero(t, "Git isn't installed", "Clean Gitty uses Git to track your work. Install it, then reopen the app.", false, cx).into_any_element()
        } else if self.projects.is_empty() {
            self.hero(t, "Your work, made clear.", "Add a folder you're working on. Clean Gitty watches it and shows, in plain words, what changed and what's on GitHub.", true, cx)
                .into_any_element()
        } else {
            match &snap {
                None => match self.current().and_then(|p| p.error.clone()) {
                    Some(e) => self.hero(t, "Can't open this folder", &e, false, cx).into_any_element(),
                    None => div().size_full().into_any_element(),
                },
                Some(s) if !s.is_repo => self.untracked(t, s, cx).into_any_element(),
                Some(s) => self.project_view(t, s, window, cx).into_any_element(),
            }
        };
        let busy = self.busy.clone();
        // The page fills the whole window and scrolls under the top bar, which
        // is just a progressive blur floating over it.
        div()
            .size_full()
            .relative()
            .child(div().absolute().top_0().left_0().size_full().child(content))
            .child(self.top_bar(t, snap.as_ref(), cx))
            .when_some(busy, |d, text| {
                d.child(
                    div().absolute().top(px(TOP - 1.)).left_0().right_0().h(px(2.)).overflow_hidden().child(
                        div().absolute().top_0().h_full().w(px(220.)).rounded_full().bg(t.accent).with_animation(
                            "busy-bar",
                            Animation::new(Duration::from_millis(1300)).repeat().with_easing(gpui::ease_in_out),
                            |d, v| d.left(gpui::relative(v * 1.3 - 0.3)),
                        ),
                    ),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(20.))
                        .left(px(20.))
                        .px(px(12.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(t.surface_2)
                        .text_color(t.ink_2)
                        .text_size(px(12.))
                        .child(text),
                )
            })
    }

    fn hero(&self, t: &Theme, title: &str, body: &str, add: bool, cx: &mut Context<Self>) -> impl IntoElement {
        fade_in(
            SharedString::from(format!("hero-{title}")),
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_4()
                .px(px(64.))
                .child(gpui::img(if t.dark { "logo-dark.png" } else { "logo-light.png" }).size(px(132.)).flex_none())
                .child(div().text_size(px(34.)).font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
                .child(div().max_w(px(460.)).text_center().text_size(px(15.)).line_height(px(23.)).text_color(t.ink_2).child(body.to_string()))
                .when(add, |d| {
                    d.child(div().mt_2().child(button("hero-action", "Add a folder", Btn::Primary, t).h(px(40.)).px(px(18.)).on_click(cx.listener(|this, _, _, cx| this.add_folders(cx)))))
                }),
        )
    }

    fn untracked(&self, t: &Theme, snap: &Snapshot, cx: &mut Context<Self>) -> impl IntoElement {
        let name = crate::git::folder_name(&snap.path);
        let idx = self.selected.unwrap_or(0);
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .px(px(64.))
            .child(div().font_family(MONO).text_size(px(12.)).text_color(t.ink_3).child(snap.path.display().to_string()))
            .child(div().text_size(px(32.)).font_weight(FontWeight::SEMIBOLD).child(name))
            .child(
                div()
                    .max_w(px(460.))
                    .text_center()
                    .text_size(px(15.))
                    .line_height(px(23.))
                    .text_color(t.ink_2)
                    .child("This folder isn't a Git repository yet. Initialize one and every commit you make is kept, so you can always go back."),
            )
            .child(
                div()
                    .mt_2()
                    .flex()
                    .gap_2()
                    .child(button("init", "Initialize repository", Btn::Primary, t).h(px(40.)).px(px(18.)).on_click(cx.listener(|this, _, _, cx| this.start_tracking(cx))))
                    .child(button("remove-proj", "Remove from list", Btn::Secondary, t).h(px(40.)).on_click(cx.listener(move |this, _, _, cx| this.remove_project(idx, cx)))),
            )
    }

    fn project_view(&mut self, t: &Theme, snap: &Snapshot, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let map = self.branch_map(t, snap, cx);
        div()
            .id("center")
            .track_scroll(&self.page_scroll)
            .size_full()
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .flex()
            .flex_col()
            .px(px(28.))
            .pt(px(TOP + 52.))
            .pb(px(40.))
            .gap(px(16.))
            .child(map)
            .children(self.banners(t, snap, cx))
            .child(self.changes_section(t, snap, window, cx))
    }

    // ---------------------------------------------------------------- banners

    fn banners(&self, t: &Theme, snap: &Snapshot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![];
        let strip = |id: &'static str, color: Hsla, text: String| {
            div()
                .id(id)
                .px_4()
                .py(px(10.))
                .flex()
                .items_center()
                .gap_3()
                .rounded(px(R_CARD))
                .bg(color.opacity(0.1))
                .child(div().flex_1().text_size(px(13.)).text_color(t.ink).child(text))
        };
        let conflicts = snap.changes.iter().filter(|c| c.kind == ChangeKind::Conflict).count();
        if snap.merging || conflicts > 0 {
            out.push(
                strip(
                    "conflict",
                    t.unsaved,
                    format!(
                        "{} file{} changed in two places. Open {}, keep what you want, then commit.",
                        conflicts.max(1),
                        if conflicts == 1 { " was" } else { "s were" },
                        if conflicts == 1 { "it" } else { "them" }
                    ),
                )
                .into_any_element(),
            );
        }
        if snap.detached {
            out.push(strip("detached", t.unsaved, "You're viewing an old commit (detached HEAD), not a branch. Pick a branch on the map to get back.".into()).into_any_element());
        }
        if let Some(offer) = self.offer.clone() {
            let (text, lbl) = match &offer {
                Offer::SetAsideAndSwitch(b) => (format!("You have uncommitted changes. Stash them and switch to {b}?"), "Stash & switch"),
                Offer::Combine => ("You and GitHub both have new commits. Merge them?".to_string(), "Merge"),
            };
            let o2 = offer.clone();
            out.push(
                strip("offer", t.local, text)
                    .child(button("offer-yes", lbl, Btn::Primary, t).h(px(28.)).on_click(cx.listener(move |this, _, _, cx| match o2.clone() {
                        Offer::SetAsideAndSwitch(b) => this.set_aside_and_switch(b, cx),
                        Offer::Combine => this.get_latest(true, cx),
                    })))
                    .child(button("offer-no", "Not now", Btn::Ghost, t).h(px(28.)).on_click(cx.listener(|this, _, _, cx| {
                        this.offer = None;
                        cx.notify()
                    })))
                    .into_any_element(),
            );
        }
        out
    }

    // ---------------------------------------------------------------- stats

    // ---------------------------------------------------------------- the map

    fn branch_map(&mut self, t: &Theme, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let tt = *t;
        const COL_W: f32 = 40.;
        const ROW_H: f32 = 60.;
        const LABEL_W: f32 = 212.;
        const PAD: f32 = 20.;
        const BEND: f32 = 54.;
        let map = graph::build(snap);

        let sig = map.signature() ^ {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            snap.path.hash(&mut h);
            h.finish()
        };
        if sig != self.map_sig {
            self.map_sig = sig;
            self.map_born = std::time::Instant::now();
        }
        let since = self.map_born.elapsed().as_secs_f32();
        // Keep the newest commits in view while the map draws itself in.
        if since < 1.0 {
            let max = self.map_scroll.max_offset();
            if max.x > px(0.) {
                self.map_scroll.set_offset(point(-max.x, px(0.)));
            }
        }
        let phase = self.born.elapsed().as_secs_f32();
        let rows = map.rows.max(1);
        let x = |col: f32| LABEL_W + 40. + col * COL_W;
        let y = |row: usize| PAD + row as f32 * ROW_H + ROW_H * 0.5;
        let width = x(map.cols as f32) + 230.;
        let height = PAD * 2. + rows as f32 * ROW_H;
        let reveal_x = LABEL_W + crate::motion::ease_out_cubic(since / 1.1) * (width - LABEL_W + 40.);
        let lane_color = |i: usize| {
            let l = &map.lanes[i];
            if l.is_current {
                t.accent
            } else if l.is_main {
                t.ink
            } else if l.merged || l.remote_only {
                t.ink_3.opacity(0.7)
            } else {
                t.ink_2
            }
        };
        let start_x = LABEL_W + 14.;

        // ---- every line as a smooth polyline: curve off main, run, curve back in.
        let mut paths: Vec<(Vec<(f32, f32)>, Hsla, f32, bool, Option<f32>)> = vec![];
        for (i, lane) in map.lanes.iter().enumerate() {
            let yi = y(lane.row);
            let y0 = y(0);
            let end_x = lane.last_col.map(|c| x(c as f32)).unwrap_or_else(|| x(lane.fork_col.unwrap_or(0.).max(0.)) + COL_W);
            let mut pts: Vec<(f32, f32)> = vec![];
            if lane.is_main {
                pts.push((start_x, yi));
                pts.push((end_x.max(start_x + 12.), yi));
            } else {
                let fx = lane.fork_col.map(|c| x(c)).unwrap_or(start_x).max(start_x);
                let first = lane.first_col.map(|c| x(c as f32)).unwrap_or(end_x);
                let bend = BEND.min((first - fx).max(24.));
                bezier(&mut pts, (fx, y0), (fx + bend * 0.6, y0), (fx + bend * 0.4, yi), (fx + bend, yi));
                match lane.merge_col.map(|c| x(c)) {
                    Some(mx) => {
                        let back = BEND.min((mx - end_x).max(24.));
                        let run_to = (mx - back).max(fx + bend);
                        pts.push((run_to, yi));
                        bezier(&mut pts, (run_to, yi), (run_to + back * 0.6, yi), (mx - back * 0.4, y0), (mx, y0));
                    }
                    None => pts.push((end_x.max(fx + bend + 4.), yi)),
                }
            }
            let dashed = !lane.is_main && lane.last_col.is_none();
            let w = if lane.is_current { 2.5 } else { 2. };
            // Only your own unsaved work is dashed: from your last save to its node.
            let dash_from = (lane.is_current && !snap.changes.is_empty()).then(|| {
                map.nodes.iter().filter(|n| n.lane == i && n.kind != NodeKind::NotSaved).map(|n| x(n.col as f32)).fold(pts[0].0, f32::max)
            });
            paths.push((pts, lane_color(i), w, dashed, dash_from));
        }
        let light = if t.dark { gpui::white() } else { gpui::white().opacity(0.95) };
        // The travelling light follows the branch with the newest save that is on GitHub.
        let hot: Option<usize> = map.lanes.iter().enumerate().filter(|(_, l)| !l.merged && l.tip.on_remote).max_by_key(|(_, l)| l.tip.time).map(|(i, _)| i);
        let lines = canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let o = bounds.origin;
                let at = |p: (f32, f32)| point(o.x + px(p.0), o.y + px(p.1));
                for (k, (pts, color, w, dashed, dash_from)) in paths.iter().enumerate() {
                    let pts = clip_x(pts, reveal_x);
                    if pts.len() < 2 {
                        continue;
                    }
                    let draw = |window: &mut Window, seg: &[(f32, f32)], dashed: bool| {
                        if seg.len() < 2 {
                            return;
                        }
                        let mut b = PathBuilder::stroke(px(*w));
                        if dashed {
                            b = b.dash_array(&[px(4.), px(5.)]);
                        }
                        b.move_to(at(seg[0]));
                        for p in seg.iter().skip(1) {
                            b.line_to(at(*p));
                        }
                        if let Ok(path) = b.build() {
                            window.paint_path(path, if dashed { color.opacity(0.6) } else { *color });
                        }
                    };
                    let pts = match dash_from {
                        Some(x0) => {
                            let solid = clip_x(&pts, *x0);
                            let mut tail: Vec<(f32, f32)> = solid.last().copied().into_iter().collect();
                            tail.extend(pts.iter().filter(|p| p.0 > *x0).copied());
                            draw(window, &solid, false);
                            draw(window, &tail, true);
                            solid
                        }
                        None => {
                            draw(window, &pts, *dashed);
                            pts
                        }
                    };
                    // A soft light travelling along the line, in the direction time flows.
                    if *dashed || Some(k) != hot {
                        continue;
                    }
                    let cum = lengths(&pts);
                    let total = *cum.last().unwrap_or(&0.);
                    if total < 40. {
                        continue;
                    }
                    let period = total + 320.;
                    let head = (phase * 260. + k as f32 * 211.) % period;
                    let len = 80f32;
                    const SLICES: usize = 12;
                    for j in 0..SLICES {
                        let a = head - len + len * j as f32 / SLICES as f32;
                        let b2 = head - len + len * (j + 1) as f32 / SLICES as f32;
                        if b2 <= 0. || a >= total {
                            continue;
                        }
                        let seg = sub_path(&pts, &cum, a.max(0.), b2.min(total));
                        if seg.len() < 2 {
                            continue;
                        }
                        let f = (j + 1) as f32 / SLICES as f32;
                        for (width, alpha) in [(*w + 6., 0.10 * f), (*w + 0.4, 0.85 * f * f)] {
                            let mut pb = PathBuilder::stroke(px(width));
                            pb.move_to(at(seg[0]));
                            for p in seg.iter().skip(1) {
                                pb.line_to(at(*p));
                            }
                            if let Ok(path) = pb.build() {
                                window.paint_path(path, if width > *w + 1. { color.opacity(alpha * 2.) } else { light.opacity(alpha) });
                            }
                        }
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .w(px(width))
        .h(px(height));

        // ---- "Show on map": scroll to the thing, then ring it for a few seconds
        let find = self.find.clone().map(|f| f.0);
        let target: Option<(f32, f32)> = find.as_ref().and_then(|f| match f {
            Focus::Commit(sha) => map.nodes.iter().find(|n| n.commit.as_ref().is_some_and(|c| &c.sha == sha)).map(|n| (x(n.col as f32), y(map.lanes[n.lane].row))),
            Focus::Branch(name) => map.lanes.iter().find(|l| &l.branch == name).map(|l| {
                let end = l.last_col.map(|c| x(c as f32)).unwrap_or_else(|| x(l.fork_col.unwrap_or(0.).max(0.)) + COL_W);
                (end, y(l.row))
            }),
            _ => None,
        });
        if self.find_pending {
            if let Some((tx, _)) = target {
                let vw = f32::from(self.map_scroll.bounds().size.width);
                if vw > 0. {
                    let max = f32::from(self.map_scroll.max_offset().x);
                    self.map_scroll.set_offset(point(px(-(tx - vw * 0.5).clamp(0., max)), px(0.)));
                    self.find_pending = false;
                }
            } else {
                self.find_pending = false;
            }
        }
        let mut marks: Vec<AnyElement> = vec![];
        if let (Some(f), Some((tx, ty))) = (&find, target) {
            let ring = |d: Div| d.with_animation("find-ring", Animation::new(Duration::from_millis(1100)).repeat().with_easing(gpui::pulsating_between(0.25, 1.0)), |d, v| d.opacity(v));
            marks.push(match f {
                Focus::Branch(_) => ring(div().absolute().left(px(6.)).top(px(ty - 26.)).w(px(width - 12.)).h(px(52.)).rounded(px(10.)).bg(t.accent.opacity(0.12))).into_any_element(),
                _ => ring(div().absolute().left(px(tx - 18.)).top(px(ty - 18.)).size(px(36.)).rounded_full().bg(t.accent.opacity(0.28))).into_any_element(),
            });
        }
        let pop_focus = if self.pop.is_open() { self.focus.clone() } else { Focus::Changes };

        // ---- branch names on the left (live branches only)
        let labels: Vec<_> = map
            .lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.merged)
            .map(|(i, lane)| {
                let name = lane.branch.clone();
                let n2 = name.clone();
                let focused = pop_focus == Focus::Branch(name.clone());
                let who = lane.tip.author.clone();
                let login = self.login_for(&lane.tip.email);
                div()
                    .id(("lane-label", i))
                    .absolute()
                    .left(px(6.))
                    .top(px(y(lane.row) - 24.))
                    .w(px(LABEL_W))
                    .h(px(48.))
                    .px(px(10.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(px(3.))
                    .rounded(px(8.))
                    .when(focused, |d| d.bg(t.surface_2))
                    .cursor_pointer()
                    .hover(move |s| s.bg(tt.hover))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| this.open_branch(n2.clone(), ev.position(), cx)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).font_family(MONO).text_color(if lane.is_current { t.accent } else if lane.remote_only { t.ink_3 } else { t.ink }).truncate().child(name))
                            .when(lane.is_current, |d| d.child(pill("You're here", t.accent, t.accent.opacity(0.12)))),
                    )
                    .when(!who.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_size(px(11.5))
                                .text_color(t.ink_3)
                                .child(avatar(login.as_ref().and_then(|l| self.avatar_for_login(l)), &who, 14., t))
                                .child(div().truncate().child(format!("{who} · {}", ago(lane.tip.time)))),
                        )
                    })
            })
            .collect();

        // ---- names of branches already combined, floating above their loop
        let merged_tags: Vec<_> = map
            .lanes
            .iter()
            .filter(|l| l.merged)
            .map(|lane| {
                let fx = lane.fork_col.map(|c| x(c)).unwrap_or(start_x).max(start_x);
                div()
                    .absolute()
                    .left(px(fx + BEND + 6.))
                    .top(px(y(lane.row) - 22.))
                    .text_size(px(11.))
                    .text_color(t.ink_3)
                    .font_family(MONO)
                    .whitespace_nowrap()
                    .opacity(((reveal_x - fx) / 80.).clamp(0., 1.))
                    .child(format!("{} · merged", lane.branch))
            })
            .collect();

        // ---- saves
        let nodes: Vec<_> = map
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let lane = &map.lanes[n.lane];
                let color = lane_color(n.lane);
                let cx_ = x(n.col as f32);
                let cy = y(lane.row);
                let shown = ((reveal_x - cx_) / 30.).clamp(0., 1.);
                match n.kind {
                    NodeKind::NotSaved => {
                        let count = snap.changes.len();
                        div()
                            .id(("node", i))
                            .absolute()
                            .left(px(cx_ - 8.))
                            .top(px(cy - 8.))
                            .size(px(16.))
                            .rounded_full()
                            .border_2()
                            .border_dashed()
                            .border_color(t.unsaved)
                            .bg(t.surface_2)
                            .cursor_pointer()
                            .tooltip(tooltip(format!("{count} file{} uncommitted", if count == 1 { "" } else { "s" }), None, t))
                            .with_animation(("pulse", i), Animation::new(Duration::from_millis(2000)).repeat().with_easing(gpui::pulsating_between(0.45, 1.0)), move |d, v| d.opacity(v * shown))
                            .into_any_element()
                    }
                    kind => {
                        let c = n.commit.clone().unwrap();
                        let sha = c.sha.clone();
                        let selected = pop_focus == Focus::Commit(sha.clone());
                        let size = if selected { 14. } else { 11. };
                        let sub = format!("{} · {}{}{}", c.author, ago(c.time), if kind == NodeKind::OnGitHub { "" } else { " · " }, if kind == NodeKind::OnGitHub { "" } else { "local only" });
                        glyph(kind, size, color, t.surface_2)
                            .id(("node", i))
                            .absolute()
                            .left(px(cx_ - size / 2.))
                            .top(px(cy - size / 2.))
                            .opacity(shown)
                            .cursor_pointer()
                            .tooltip(tooltip(c.subject.clone(), Some(sub), t))
                            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| this.open_commit(sha.clone(), ev.position(), cx)))
                            .into_any_element()
                    }
                }
            })
            .collect();

        // ---- who's working on it, at the end of each live lane
        let tips: Vec<_> = map
            .lanes
            .iter()
            .filter(|l| !l.merged && !l.tip.author.is_empty())
            .map(|lane| {
                let end = lane.last_col.map(|c| x(c as f32)).unwrap_or_else(|| x(lane.fork_col.unwrap_or(0.).max(0.)) + COL_W);
                let login = self.login_for(&lane.tip.email);
                let who = lane.tip.author.clone();
                let note = if lane.is_main {
                    "main line".to_string()
                } else if lane.own_count == 0 {
                    "nothing new yet".into()
                } else {
                    format!("{} commit{} ahead", lane.own_count, if lane.own_count == 1 { "" } else { "s" })
                };
                div()
                    .absolute()
                    .left(px(end + 20.))
                    .top(px(y(lane.row) - 15.))
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .opacity(((reveal_x - end) / 60.).clamp(0., 1.))
                    .child(avatar(login.as_ref().and_then(|l| self.avatar_for_login(l)), &who, 24., t))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(12.)).font_weight(FontWeight::MEDIUM).whitespace_nowrap().child(who.clone()))
                            .child(div().text_size(px(11.)).text_color(t.ink_3).whitespace_nowrap().child(match &login {
                                Some(l) => format!("@{l} · {note}"),
                                None => note,
                            })),
                    )
            })
            .collect();

        div()
            .flex_none()
            .h(px(height.max(110.)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(R_CARD))
            .bg(t.surface_2)
            .child(
                div()
                    .id("map-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_x_scroll()
                    // Up/down scrolls the page; only sideways swipes move the map.
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.map_scroll)
                    .child(div().relative().w(px(width)).h(px(height)).child(lines).children(marks).children(merged_tags).children(labels).children(nodes).children(tips))
                    .when(map.lanes.is_empty(), |d| d.child(div().p_6().text_size(px(13.)).text_color(t.ink_3).child("No commits yet. Change a file and make your first commit — it shows up here."))),
            )
    }

    // ---------------------------------------------------------------- below the map

    /// The bottom of the page: four boxes of one size. Each scrolls inside itself,
    /// so nothing stretches and no gaps open up.
    fn changes_section(&mut self, t: &Theme, snap: &Snapshot, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tt = *t;
        const BOX_H: f32 = 420.;
        let n = snap.changes.len();
        let local = snap.local_only_count();
        let busy = self.busy.is_some();
        let focused = self.message.read(cx).handle().is_focused(window);
        // Like GitHub Desktop: the box shows a suggested note until you type your own.
        let suggested = crate::suggest::title(&snap.changes);
        self.message.update(cx, |m, _| {
            m.set_colors(t.ink, t.ink_3, t.accent, t.accent.opacity(0.22));
            m.set_placeholder(suggested.clone());
        });
        let (add, del) = snap.changes.iter().fold((0, 0), |a, f| (a.0 + f.added, a.1 + f.removed));
        let week = day_counts(snap.activity.iter().map(|a| a.0), 14);
        let total: f32 = week.iter().sum();
        let recent: Vec<Commit> = snap.current_branch().map(|b| b.own.iter().take(30).cloned().collect::<Vec<_>>()).filter(|v| !v.is_empty()).unwrap_or_else(|| snap.mainline.iter().take(30).cloned().collect());

        // A box whose summary stays pinned: the list scrolls underneath it (and
        // keeps the wheel to itself) while a progressive blur fades it out.
        let pinned = |id: &'static str, title: &str, head: AnyElement, head_h: f32, body: AnyElement| {
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h(px(BOX_H))
                .rounded(px(R_CARD))
                .bg(t.surface_2)
                .overflow_hidden()
                .child(
                    div()
                        .id(id)
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .overflow_y_scroll()
                        .restrict_scroll_to_axis()
                        .on_scroll(|_, _, cx| cx.stop_propagation())
                        .px_4()
                        .pt(px(head_h + 52.))
                        .pb_4()
                        .child(body),
                )
                .child(blur_strips(head_h + 56., 14, 16., t.surface_2, head_h / (head_h + 56.), 0.94))
                .child(div().absolute().top_0().left_0().w_full().px_4().pt_4().flex().flex_col().gap(px(12.)).child(label(title.to_string(), t)).child(head))
        };

        // 1. Everything that changed, in one place.
        let one_head = div()
            .flex()
            .items_end()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(32.)).line_height(px(36.)).font_weight(FontWeight::SEMIBOLD).text_color(if n > 0 { t.ink } else { t.ink_3 }).child(n.to_string()))
                    .child(div().text_size(px(12.5)).text_color(t.ink_2).child(if n == 0 { "Nothing to commit".to_string() } else { format!("file{} · +{add} −{del} lines", if n == 1 { "" } else { "s" }) })),
            )
            .when(n > 0, |d| d.child(change_bars(&snap.changes, t)))
            .into_any_element();
        let one = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .mx(px(-8.))
                    .children(snap.changes.iter().take(80).enumerate().map(|(i, f)| file_row(i, f, t)))
                    .when(n > 80, |d| d.child(div().px_3().py_2().text_size(px(12.)).text_color(t.ink_3).child(format!("and {} more…", n - 80)))),
            )
            .when(snap.stashes > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().text_size(px(12.5)).text_color(t.ink_2).child(format!("{} stashed", snap.stashes)))
                        .child(disabled(button("bring-back", "Pop stash", Btn::Ghost, t).h(px(28.)), busy).on_click(cx.listener(|this, _, _, cx| this.bring_back(cx)))),
                )
            })
            .when(n > 0, |d| {
                d.child(
                    disabled(button("set-aside", "Stash changes", Btn::Ghost, t).h(px(28.)).px(px(0.)).self_start(), busy)
                        .tooltip(tooltip("Put your changes away so you can switch branches. Bring them back any time.", Some("git stash".into()), t))
                        .on_click(cx.listener(|this, _, _, cx| this.set_aside(cx))),
                )
            })
            .into_any_element();

        // 2. Note and Save: nothing scrolls here, so no blur. The note fills the box.
        let two = div()
            .flex_1()
            .min_w_0()
            .h(px(BOX_H))
            .rounded(px(R_CARD))
            .bg(t.surface_2)
            .p_4()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(label("Commit", t))
            .child(
                div()
                    .id("message-box")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .pl_3()
                    .pr(px(36.))
                    .py(px(8.))
                    .rounded(px(R_BTN + 2.))
                    .bg(if focused { t.hover } else { t.bg.opacity(0.5) })
                    .text_size(px(13.5))
                    .line_height(px(20.))
                    .cursor_text()
                    .on_click(cx.listener(|this, _, window, cx| {
                        let fh = this.message.read(cx).handle().clone();
                        window.focus(&fh, cx);
                    }))
                    .child(div().id("message-scroll").size_full().overflow_y_scroll().restrict_scroll_to_axis().on_scroll(|_, _, cx| cx.stop_propagation()).child(self.message.clone()))
                    .child(
                        icon_button("use-suggestion", "lines", t)
                            .absolute()
                            .top(px(4.))
                            .right(px(4.))
                            .size(px(26.))
                            .tooltip(tooltip("Use the suggested note", Some(suggested.clone()), t))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.use_suggestion(cx);
                                let fh = this.message.read(cx).handle().clone();
                                window.focus(&fh, cx);
                            })),
                    ),
            )
            .when(local > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .gap_2()
                        .when(snap.has_remote, |d| d.child(disabled(button("send-2", format!("Push {local}"), Btn::Secondary, t).flex_1(), busy).on_click(cx.listener(|this, _, _, cx| this.send(cx)))))
                        .child(
                            disabled(button("undo", "Undo last commit", Btn::Ghost, t), busy)
                                .tooltip(tooltip("Undo your last commit. Your changes stay, uncommitted.", Some("git reset --soft HEAD~1".into()), t))
                                .on_click(cx.listener(|this, _, _, cx| this.undo_last_save(cx))),
                        ),
                )
            })
            .child(
                disabled(button("save", "Commit", Btn::Primary, t).w_full(), busy || n == 0)
                    .tooltip(tooltip("Commit these changes to this repository", Some(if cfg!(target_os = "macos") { "git commit · ⌘↵".to_string() } else { "git commit · Ctrl+Enter".to_string() }), t))
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );

        // 3. Activity pinned on top, latest saves scrolling under it.
        let three_head = div()
            .flex()
            .items_end()
            .justify_between()
            .child(div().flex().flex_col().gap(px(2.)).child(div().text_size(px(32.)).line_height(px(36.)).font_weight(FontWeight::SEMIBOLD).child(format!("{total}"))).child(div().text_size(px(12.5)).text_color(t.ink_2).child("commits in 2 weeks")))
            .child(sparkline(week, 120., 44., t.accent))
            .into_any_element();
        let three = div()
            .flex()
            .flex_col()
            .mx(px(-8.))
            .children(recent.into_iter().enumerate().map(|(i, c)| {
                let sha = c.sha.clone();
                div()
                    .id(("recent", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_2()
                    .h(px(32.))
                    .flex_none()
                    .rounded(px(R_BTN))
                    .cursor_pointer()
                    .hover(move |s| s.bg(tt.hover))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| this.open_commit(sha.clone(), ev.position(), cx)))
                    .child(div().flex_1().min_w_0().text_size(px(13.)).truncate().child(c.subject.clone()))
                    .child(div().flex_none().text_size(px(11.5)).text_color(t.ink_2).child(ago(c.time)))
            }))
            .into_any_element();

        div()
            .flex()
            .gap_3()
            .child(pinned("box-changes", "Uncommitted", one_head, 104., one))
            .child(two)
            .child(pinned("box-saves", "Latest commits", three_head, 104., three))
    }

    // ---------------------------------------------------------------- left panel: projects

    fn left_panel(&self, t: &Theme, vh: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = &t.on_glass();
        let tt = *t;
        let to = Rect { x: 10., y: TOP + 8., w: LEFT_W, h: vh - TOP - 18. };
        let sel = self.selected.unwrap_or(0) as f32;
        let has_sel = self.selected.is_some();
        let rows: Vec<_> = self
            .projects
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let name = crate::git::folder_name(&p.path);
                let (status, scolor) = match (&p.snap, &p.error) {
                    (_, Some(_)) => ("Folder missing".to_string(), t.danger),
                    (None, _) => ("Loading…".to_string(), t.ink_3),
                    (Some(s), _) if !s.is_repo => ("Not a repository".to_string(), t.ink_3),
                    (Some(s), _) if !s.changes.is_empty() => (format!("{} uncommitted", s.changes.len()), t.unsaved),
                    (Some(s), _) if s.local_only_count() > 0 => (format!("{} to push", s.local_only_count()), t.local),
                    (Some(s), _) if s.behind_count() > 0 => (format!("{} to pull", s.behind_count()), t.local),
                    (Some(s), _) if s.has_remote => ("Up to date".to_string(), t.ink_3),
                    (Some(_), _) => ("Committed locally".to_string(), t.ink_3),
                };
                let spark = p.snap.as_ref().map(|s| day_counts(s.activity.iter().map(|a| a.0), 14)).filter(|v| v.iter().any(|x| *x > 0.));
                div()
                    .id(("project", i))
                    .h(px(ROW))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_3()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .when(Some(i) != self.selected, |d| d.hover(move |s| s.bg(tt.wash.opacity(0.6))))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_project(i, cx)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.5)).font_weight(FontWeight::MEDIUM).truncate().child(name))
                            .child(div().text_size(px(11.5)).text_color(scolor).truncate().child(status)),
                    )
                    .children(spark.map(|v| sparkline(v, 46., 18., if Some(i) == self.selected { t.ink_2 } else { t.ink_3 })))
            })
            .collect();
        let accounts: Vec<_> = self
            .settings
            .accounts
            .iter()
            .map(|a| {
                div()
                    .id(SharedString::from(format!("acct-{}", a.login)))
                    .tooltip(tooltip(a.display_name().to_string(), Some(format!("@{}", a.login)), t))
                    .child(avatar(self.avatar_for_login(&a.login), a.display_name(), 24., t))
            })
            .collect();
        let next = if t.dark { ThemeMode::Light } else { ThemeMode::Dark };
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl_4()
                    .pr_2()
                    .h(px(48.))
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Projects"))
                    .child(icon_button("add-folder", "plus", t).tooltip(tooltip("Add a folder", None, t)).on_click(cx.listener(|this, _, _, cx| this.add_folders(cx)))),
            )
            .child(
                div().id("project-list").flex_1().min_h_0().overflow_y_scroll().px_2().child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .when(has_sel, |d| {
                            d.child(
                                div().absolute().left_0().right_0().h(px(ROW)).rounded(px(8.)).bg(t.wash).with_spring(
                                    "sel-glide",
                                    SpringAnimation::new(SpringConfig::new(420.0, 36.0, 1.0)).to(px(sel * ROW)).with_epsilon(0.3),
                                    |d, top| d.top(top),
                                ),
                            )
                        })
                        .children(rows),
                ),
            )
            .child(
                div()
                    .flex_none()
                    .p_3()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .when(!accounts.is_empty(), |d| d.child(div().flex().flex_wrap().gap(px(6.)).children(accounts)))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(
                                button("open-settings", if self.settings.accounts.is_empty() { "Sign in & settings" } else { "Settings" }, Btn::Glass, t).flex_1().on_click(cx.listener(|this, _, _, cx| {
                                    this.sheet = Some(Sheet::Settings);
                                    cx.notify()
                                })),
                            )
                            .child(
                                div()
                                    .rounded(px(R_BTN))
                                    .bg(t.wash)
                                    .child(icon_button("theme-toggle", if t.dark { "sun" } else { "moon" }, t).on_click(cx.listener(move |this, _, _, cx| this.set_theme(next, cx)))),
                            ),
                    ),
            );
        morph(left_toggle_rect(), to, R_BTN, R_PANEL + 2., self.left.value(), t, content.into_any_element()).into_any_element()
    }

    // ---------------------------------------------------------------- right panel: activity

    fn right_panel(&self, t: &Theme, vw: f32, vh: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = &t.on_glass();
        let tt = *t;
        let to = Rect { x: vw - 10. - RIGHT_W, y: TOP + 8., w: RIGHT_W, h: vh - TOP - 18. };
        let snap = self.snap().cloned().unwrap_or_default();
        let month = day_counts(snap.activity.iter().map(|a| a.0), 30);
        let total: f32 = month.iter().sum();

        // Names for emails, from every save we know about.
        let mut names: HashMap<String, String> = HashMap::new();
        for c in snap.mainline.iter().chain(snap.branches.iter().flat_map(|b| b.own.iter().chain(std::iter::once(&b.tip)))).chain(snap.merged.iter().flat_map(|m| m.commits.iter())) {
            names.entry(c.email.to_lowercase()).or_insert_with(|| c.author.clone());
        }
        let mut people: Vec<(String, Vec<i64>)> = vec![];
        for (time, email) in snap.activity.iter() {
            let e = email.to_lowercase();
            match people.iter_mut().find(|p| p.0 == e) {
                Some(p) => p.1.push(*time),
                None => people.push((e, vec![*time])),
            }
        }
        people.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
        let people_total = people.len();
        let people_rows: Vec<_> = people
            .into_iter()
            .take(self.lim("people", 3))
            .enumerate()
            .map(|(i, (email, times))| {
                let name = names.get(&email).cloned().unwrap_or_else(|| email.split('@').next().unwrap_or(&email).to_string());
                let login = self.login_for(&email);
                let count = times.len();
                div()
                    .id(("person", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_2()
                    .h(px(46.))
                    .rounded(px(R_BTN))
                    .hover(move |s| s.bg(tt.wash))
                    .child(avatar(login.as_ref().and_then(|l| self.avatar_for_login(l)), &name, 26., t))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).truncate().child(name.clone()))
                            .child(div().text_size(px(11.5)).text_color(t.ink_3).truncate().child(format!("{count} commit{} · {}", if count == 1 { "" } else { "s" }, login.map(|l| format!("@{l}")).unwrap_or(email.clone())))),
                    )
                    .child(sparkline(day_counts(times.into_iter(), 30), 56., 18., t.ink_3))
            })
            .collect();
        let pulls_total = self.pulls.get(&snap.path).map(|v| v.len()).unwrap_or(0);
        let pull_rows: Vec<_> = self
            .pulls
            .get(&snap.path)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
            .iter()
            .take(self.lim("pulls", 3))
            .enumerate()
            .map(|(i, p)| {
                let n = p.number;
                let dot = match (p.state.as_str(), p.draft) {
                    ("open", false) => t.accent,
                    ("open", true) => t.ink_3,
                    ("merged", _) => t.ink_2,
                    _ => t.ink_3.opacity(0.5),
                };
                let st = match p.state.as_str() { "open" if p.draft => "Draft", "open" => "Open", "merged" => "Merged", _ => "Closed" };
                div()
                    .id(("pull-row", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_2()
                    .h(px(44.))
                    .rounded(px(R_BTN))
                    .cursor_pointer()
                    .hover(move |s| s.bg(tt.wash))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| this.open_pull(n, ev.position(), cx)))
                    .child(div().flex_none().size(px(8.)).rounded_full().bg(dot))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).truncate().child(p.title.clone()))
                            .child(div().text_size(px(11.5)).text_color(t.ink_3).truncate().child(format!("#{} · {st} · {} · {}", p.number, p.author, ago(p.updated)))),
                    )
            })
            .collect();
        let issues_total = self.issues.get(&snap.path).map(|v| v.len()).unwrap_or(0);
        let issue_rows: Vec<_> = self
            .issues
            .get(&snap.path)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
            .iter()
            .take(self.lim("issues", 3))
            .enumerate()
            .map(|(i, p)| {
                let n = p.number;
                let dot = if p.state == "open" { t.unsaved } else { t.ink_3.opacity(0.5) };
                div()
                    .id(("issue-row", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_2()
                    .h(px(44.))
                    .rounded(px(R_BTN))
                    .cursor_pointer()
                    .hover(move |s| s.bg(tt.wash))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| this.open_issue(n, ev.position(), cx)))
                    .child(div().flex_none().size(px(8.)).rounded_full().bg(dot))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).truncate().child(p.title.clone()))
                            .child(div().text_size(px(11.5)).text_color(t.ink_3).truncate().child(format!("#{} · {} · {}", p.number, p.author, ago(p.updated)))),
                    )
            })
            .collect();
        let branches_total = snap.branches.len();
        let branch_rows: Vec<_> = snap
            .branches
            .iter()
            .take(self.lim("branches", 4))
            .enumerate()
            .map(|(i, b)| {
                let name = b.name.clone();
                let name_map = b.name.clone();
                let vals = if b.is_default { day_counts(snap.mainline.iter().map(|c| c.time), 30) } else { day_counts(b.own.iter().map(|c| c.time), 30) };
                let note = if b.is_default {
                    "main line".to_string()
                } else if b.own.is_empty() {
                    "nothing new yet".into()
                } else {
                    format!("{} commit{} ahead · {}", b.own.len(), if b.own.len() == 1 { "" } else { "s" }, ago(b.tip.time))
                };
                div()
                    .id(("branch-row", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_2()
                    .h(px(44.))
                    .rounded(px(R_BTN))
                    .cursor_pointer()
                    .hover(move |s| s.bg(tt.wash))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| this.open_branch(name.clone(), ev.position(), cx)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_family(MONO).text_size(px(12.5)).text_color(if b.is_current { t.accent } else { t.ink }).truncate().child(b.name.clone()))
                            .child(div().text_size(px(11.5)).text_color(t.ink_3).truncate().child(note)),
                    )
                    .child(
                        icon_button(("locate", i), "locate", t)
                            .size(px(26.))
                            .tooltip(tooltip("Show on map", None, t))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.show_on_map(Focus::Branch(name_map.clone()), cx)
                            })),
                    )
                    .child(sparkline(vals, 56., 18., if b.is_current { t.accent } else { t.ink_3 }))
            })
            .collect();
        let content = div()
            .id("activity-scroll")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Activity"))
                    .child(div().flex().items_baseline().gap(px(6.)).child(div().text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).child(format!("{total}"))).child(div().text_size(px(12.5)).text_color(t.ink_3).child("commits in 30 days")))
                    .child(sparkline(month, RIGHT_W - 34., 56., t.accent))
                    .child(div().flex().justify_between().text_size(px(11.)).text_color(t.ink_3).child("30 days ago").child("today")),
            )
            .child(div().flex().flex_col().gap(px(4.)).child(div().px_2().child(label("People", t))).children(people_rows).children(self.more_row("people", people_total, 3, t, cx)))
            .when(!pull_rows.is_empty(), |d| d.child(div().flex().flex_col().gap(px(4.)).child(div().px_2().child(label("Pull requests", t))).children(pull_rows).children(self.more_row("pulls", pulls_total, 3, t, cx))))
            .when(snap.github.is_some() || !issue_rows.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .px_2()
                                .child(label("Issues", t))
                                .child(icon_button("new-issue", "plus", t).size(px(24.)).tooltip(tooltip("New issue", None, t)).on_click(cx.listener(|this, _, _, cx| this.open_new_issue(cx)))),
                        )
                        .when(issues_total == 0, |d| d.child(div().px_2().py(px(6.)).text_size(px(12.5)).text_color(t.ink_3).child("No issues yet")))
                        .children(issue_rows)
                        .children(self.more_row("issues", issues_total, 3, t, cx)),
                )
            })
            .child(div().flex().flex_col().gap(px(4.)).child(div().px_2().child(label("Branches", t))).children(branch_rows).children(self.more_row("branches", branches_total, 4, t, cx)));
        morph(right_toggle_rect(vw), to, R_BTN, R_PANEL + 2., self.right.value(), t, content.into_any_element()).into_any_element()
    }

    // ---------------------------------------------------------------- the card that grows out of a save

    fn popover(&mut self, t: &Theme, vw: f32, vh: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = &t.on_glass();
        let _ = window;
        let snap = self.snap().cloned()?;
        let focus = self.focus.clone();
        let (body, est) = match &focus {
            Focus::Changes => return None,
            Focus::Commit(sha) => {
                let files = self.details.get(sha).map(|d| d.1.len()).unwrap_or(3);
                (self.commit_card(t, &snap, sha, cx).into_any_element(), 270. + files.min(8) as f32 * 34.)
            }
            Focus::Issue(n) => (self.issue_card(t, &snap, *n, cx).into_any_element(), 680.),
            Focus::Pull(n) => (self.pull_card(t, &snap, *n, cx).into_any_element(), 680.),
            Focus::Branch(name) => {
                let b = snap.branches.iter().find(|b| &b.name == name);
                let people = b.map(|b| b.own.len().min(3) + 1).unwrap_or(1);
                let own = b.map(|b| b.own.len().min(6)).unwrap_or(0);
                (self.branch_card(t, &snap, name, cx).into_any_element(), 270. + people as f32 * 46. + own as f32 * 32.)
            }
        };
        let w = 392.;
        let h = est.clamp(280., (vh - TOP - 40.).max(280.));
        let (ax, ay) = (f32::from(self.pop_at.x), f32::from(self.pop_at.y));
        let x = if ax + 24. + w < vw - 12. { ax + 24. } else { (ax - 24. - w).max(12.) };
        let y = (ay - 60.).clamp(TOP + 10., (vh - h - 12.).max(TOP + 10.));
        let to = Rect { x, y, w, h };
        let p = self.pop.value();
        let shell = morph(Rect::at(self.pop_at, 12.), to, 6., R_PANEL + 2., p, t, div().size_full().child(body).into_any_element());
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .child(
                    div()
                        .id("pop-backdrop")
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .when(self.pop.is_open(), |d| d.on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.close_pop(cx)))),
                )
                .child(shell)
                .into_any_element(),
        )
    }

    fn card_head(&self, t: &Theme, kicker: &str, title: String, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_start()
            .gap_3()
            .pl_5()
            .pr_3()
            .pt_4()
            .pb_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(label(kicker.to_string(), t))
                    .when(!title.is_empty(), |d| d.child(div().text_size(px(17.)).line_height(px(23.)).font_weight(FontWeight::SEMIBOLD).child(title))),
            )
            .child(icon_button("close-pop", "x", t).on_click(cx.listener(|this, _, _, cx| this.close_pop(cx))))
    }

    fn commit_card(&self, t: &Theme, snap: &Snapshot, sha: &str, cx: &mut Context<Self>) -> Div {
        let tt = *t;
        let Some(c) = find_commit(snap, sha) else {
            return div().child(self.card_head(t, "Commit", "Not found".into(), cx));
        };
        let login = self.login_for(&c.email);
        let (message, files) = self.details.get(sha).cloned().unwrap_or_default();
        // The whole note sits in a read-only field, so it can be selected and copied.
        let note = if message.trim().is_empty() { c.subject.clone() } else { message };
        if self.note.read(cx).text() != note {
            self.note.update(cx, |n, cx| n.set_text(note, cx));
        }
        let spans = note_spans(&self.note.read(cx).text(), t, true);
        self.note.update(cx, |n, _| n.spans = spans);
        self.note.update(cx, |n, _| n.set_colors(t.ink, t.ink_3, gpui::transparent_black(), t.accent.opacity(0.22)));
        let s1 = c.sha.clone();
        let s2 = c.sha.clone();
        let full = c.sha.clone();
        div()
            .flex()
            .flex_col()
            .size_full()
            .pb_4()
            .child(self.card_head(t, if c.on_remote { "Commit" } else { "Local only" }, String::new(), cx))
            .child(div().px_5().pb_4().text_size(px(15.)).line_height(px(22.)).font_weight(FontWeight::MEDIUM).child(self.note.clone()))
            .child(
                div()
                    .px_5()
                    .pb_4()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(avatar(login.as_ref().and_then(|l| self.avatar_for_login(l)), &c.author, 30., t))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(c.author.clone()))
                            .child(div().text_size(px(11.5)).text_color(t.ink_3).truncate().child(match &login {
                                Some(l) => format!("@{l} · {}", ago(c.time)),
                                None => format!("{} · {}", c.email, ago(c.time)),
                            })),
                    )
                    // The ID, with its copy button inside.
                    .child(
                        div()
                            .id("copy-sha")
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .h(px(24.))
                            .pl(px(9.))
                            .pr(px(7.))
                            .rounded_full()
                            .bg(t.wash)
                            .font_family(MONO)
                            .text_size(px(11.5))
                            .text_color(t.ink_2)
                            .cursor_pointer()
                            .hover(move |s| s.bg(tt.ink.opacity(0.14)).text_color(tt.ink))
                            .tooltip(tooltip("Copy the commit hash", Some(c.sha.clone()), t))
                            .on_click(cx.listener(move |this, _, _, cx| this.copy(full.clone(), "the commit hash", cx)))
                            .child(c.short.clone())
                            .child(icon("copy", 13., t.ink_3)),
                    ),
            )
            .child(
                div()
                    .px_5()
                    .pb_4()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(button("show-save", "Show on map", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.show_on_map(Focus::Commit(s2.clone()), cx))))
                    .child(button("branch-here", "Create branch here", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, window, cx| this.open_new_branch_from(Some(s1.clone()), window, cx)))),
            )
            .when(!files.is_empty(), |d| {
                d.child(div().flex_none().px_5().pb_2().child(label(format!("{} file{}", files.len(), if files.len() == 1 { "" } else { "s" }), t)))
                    .child(div().id("files-scroll").flex_1().min_h_0().overflow_y_scroll().restrict_scroll_to_axis().on_scroll(|_, _, cx| cx.stop_propagation()).px_2().children(files.iter().take(80).enumerate().map(|(i, f)| file_row(i, f, t))))
            })
    }

    fn lim(&self, key: &str, default: usize) -> usize {
        if self.more.contains(key) { usize::MAX } else { default }
    }

    /// "View all 12" / "Show less" under a sidebar section.
    fn more_row(&self, key: &'static str, total: usize, default: usize, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if total <= default {
            return None;
        }
        let tt = *t;
        let open = self.more.contains(key);
        Some(
            div()
                .id(SharedString::from(format!("more-{key}")))
                .h(px(30.))
                .px_2()
                .flex()
                .items_center()
                .rounded(px(R_BTN))
                .cursor_pointer()
                .text_size(px(12.5))
                .text_color(t.ink_2)
                .hover(move |s| s.bg(tt.wash).text_color(tt.ink))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_more(key, cx)))
                .child(if open { "Show less".to_string() } else { format!("View all {total}") })
                .into_any_element(),
        )
    }

    /// The conversation under a description: comments, oldest first.
    fn comments_view(&self, t: &Theme, snap: &Snapshot, number: u64) -> Div {
        let list = self.comments.get(&(snap.path.clone(), number)).cloned().unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .pt_4()
            .pb_2()
            .when(!list.is_empty(), |d| d.child(label(format!("{} comment{}", list.len(), if list.len() == 1 { "" } else { "s" }), t)))
            .children(list.into_iter().map(|c| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(avatar(self.avatar_for_login(&c.author), &c.author, 20., t))
                            .child(div().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).child(c.author.clone()))
                            .child(div().text_size(px(11.5)).text_color(t.ink_3).child(ago(c.time))),
                    )
                    .child(div().text_size(px(13.)).line_height(px(20.)).text_color(t.ink_2).child(c.body.clone()))
            }))
    }

    /// The box under a thread for writing a comment.
    fn composer(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        self.comment_input.update(cx, |m, _| m.set_colors(t.ink, t.ink_3, t.accent, t.accent.opacity(0.22)));
        let empty = self.comment_input.read(cx).text().trim().is_empty();
        div()
            .flex_none()
            .px_5()
            .pt_3()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().rounded(px(10.)).bg(t.wash).px_3().py(px(8.)).max_h(px(96.)).overflow_hidden().text_size(px(13.)).line_height(px(19.)).child(self.comment_input.clone()))
            .child(div().flex().justify_end().child(disabled(button("post-comment", "Comment", Btn::Glass, t).h(px(30.)).on_click(cx.listener(|this, _, _, cx| this.post_comment(cx))), empty)))
    }

    fn edit_form(&self, t: &Theme, number: u64, cx: &mut Context<Self>) -> Div {
        for e in [&self.issue_title, &self.issue_body] {
            e.update(cx, |m, _| m.set_colors(t.ink, t.ink_3, t.accent, t.accent.opacity(0.22)));
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px_5()
            .child(div().rounded(px(10.)).bg(t.wash).px_3().py(px(8.)).text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(self.issue_title.clone()))
            .child(div().flex_1().min_h_0().rounded(px(10.)).bg(t.wash).px_3().py(px(8.)).overflow_hidden().text_size(px(13.)).line_height(px(19.)).child(self.issue_body.clone()))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("edit-cancel", "Cancel", Btn::Ghost, t).h(px(30.)).on_click(cx.listener(|this, _, _, cx| {
                        this.editing = false;
                        cx.notify()
                    })))
                    .child(button("edit-save", "Save changes", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.save_edit_issue(number, cx)))),
            )
    }

    fn issue_card(&self, t: &Theme, snap: &Snapshot, number: u64, cx: &mut Context<Self>) -> Div {
        let Some(i) = self.issues.get(&snap.path).and_then(|v| v.iter().find(|i| i.number == number)).cloned() else {
            return div().child(self.card_head(t, "Issue", "Not found".into(), cx));
        };
        let body = if i.body.trim().is_empty() { "No description.".to_string() } else { i.body.clone() };
        if self.note.read(cx).text() != body {
            self.note.update(cx, |n, cx| n.set_text(body, cx));
        }
        let spans = note_spans(&self.note.read(cx).text(), t, false);
        self.note.update(cx, |n, _| n.spans = spans);
        self.note.update(cx, |n, _| n.set_colors(t.ink_2, t.ink_3, gpui::transparent_black(), t.accent.opacity(0.22)));
        let state = if i.state == "open" { "Open" } else { "Closed" };
        let url = i.url.clone();
        let num = i.number;
        let tt = *t;
        let is_open = i.state == "open";
        let all_labels = self.repo_labels.get(&snap.path).cloned().unwrap_or_default();
        let people_all = self.repo_assignees.get(&snap.path).cloned().unwrap_or_default();
        let tag = |text: String, dot: Option<Hsla>| {
            div()
                .h(px(22.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded_full()
                .bg(t.wash)
                .text_size(px(11.5))
                .text_color(t.ink_2)
                .when_some(dot, |d, c| d.child(div().size(px(7.)).rounded_full().bg(c)))
                .child(text)
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .pb_4()
            .child(self.card_head(t, &format!("Issue #{} · {state}", i.number), i.title.clone(), cx))
            .child(
                div()
                    .flex_none()
                    .px_5()
                    .pb_3()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(avatar(self.avatar_for_login(&i.author), &i.author, 24., t))
                    .child(div().text_size(px(12.5)).text_color(t.ink_2).child(format!("{} · {}{}", i.author, ago(i.updated), if i.comments > 0 { format!(" · {} comment{}", i.comments, if i.comments == 1 { "" } else { "s" }) } else { String::new() }))),
            )
            .when(!i.labels.is_empty() || !i.assignees.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .px_5()
                        .pb_3()
                        .flex()
                        .flex_wrap()
                        .gap(px(6.))
                        .children(i.labels.iter().map(|(name, color)| {
                            let c = u32::from_str_radix(color, 16).map(gpui::rgb).map(Hsla::from).ok();
                            tag(name.clone(), c)
                        }))
                        .children(i.assignees.iter().map(|a| tag(format!("@{a}"), None))),
                )
            })
            .child(
                div()
                    .flex_none()
                    .px_5()
                    .pb_4()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(if is_open {
                        button("issue-close", "Close issue", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.set_issue_open(num, false, cx)))
                    } else {
                        button("issue-reopen", "Reopen", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.set_issue_open(num, true, cx)))
                    })
                    .child(button("issue-edit", "Edit", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.start_edit_issue(num, cx))))
                    .child(button("issue-labels", "Labels", Btn::Glass, t).h(px(30.)).when(self.label_edit, |b| b.bg(t.accent.opacity(0.3))).on_click(cx.listener(|this, _, _, cx| this.toggle_label_edit(cx))))
                    .child(button("issue-assign", "Assign", Btn::Glass, t).h(px(30.)).when(self.assign_edit, |b| b.bg(t.accent.opacity(0.3))).on_click(cx.listener(|this, _, _, cx| this.toggle_assign_edit(cx))))
                    .child(button("issue-open", "Open in browser", Btn::Ghost, t).h(px(30.)).on_click(move |_, _, cx| cx.open_url(&url))),
            )
            .when(self.label_edit, |d| {
                d.child(
                    div().flex_none().px_5().pb_3().flex().flex_wrap().gap(px(6.)).children(all_labels.iter().enumerate().map(|(k, (name, color))| {
                        let on = i.labels.iter().any(|l| &l.0 == name);
                        let c = u32::from_str_radix(color, 16).map(gpui::rgb).map(Hsla::from).ok();
                        let (n2, c2) = (name.clone(), color.clone());
                        div()
                            .id(("lbl", k))
                            .h(px(24.))
                            .px(px(9.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .rounded_full()
                            .cursor_pointer()
                            .bg(if on { t.ink.opacity(0.2) } else { t.wash })
                            .text_size(px(11.5))
                            .text_color(if on { t.ink } else { t.ink_3 })
                            .hover(move |s| s.bg(tt.ink.opacity(0.14)))
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle_label(num, n2.clone(), c2.clone(), cx)))
                            .when_some(c, |d, c| d.child(div().size(px(7.)).rounded_full().bg(c)))
                            .child(name.clone())
                    })),
                )
            })
            .when(self.assign_edit, |d| {
                d.child(
                    div().flex_none().px_5().pb_3().flex().flex_wrap().gap(px(6.)).children(people_all.iter().enumerate().map(|(k, login)| {
                        let on = i.assignees.iter().any(|a| a == login);
                        let l2 = login.clone();
                        div()
                            .id(("asg", k))
                            .h(px(24.))
                            .px(px(9.))
                            .flex()
                            .items_center()
                            .rounded_full()
                            .cursor_pointer()
                            .bg(if on { t.ink.opacity(0.2) } else { t.wash })
                            .text_size(px(11.5))
                            .text_color(if on { t.ink } else { t.ink_3 })
                            .hover(move |s| s.bg(tt.ink.opacity(0.14)))
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle_assignee(num, l2.clone(), cx)))
                            .child(format!("@{login}"))
                    })),
                )
            })
            .when(self.label_edit && all_labels.is_empty(), |d| d.child(div().flex_none().px_5().pb_3().text_size(px(12.5)).text_color(t.ink_3).child("Loading labels…")))
            .child(if self.editing {
                self.edit_form(t, num, cx).into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(div().flex_none().px_5().pb_1().child(label("Description", t)))
                    .child(
                        div()
                            .id("issue-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .restrict_scroll_to_axis()
                            .on_scroll(|_, _, cx| cx.stop_propagation())
                            .px_5()
                            .child(div().text_size(px(13.5)).line_height(px(21.)).child(self.note.clone()))
                            .child(self.comments_view(t, snap, num)),
                    )
                    .into_any_element()
            })
            .when(!self.editing, |d| d.child(self.composer(t, cx)))
    }

    fn pull_card(&self, t: &Theme, snap: &Snapshot, number: u64, cx: &mut Context<Self>) -> Div {
        let Some(p) = self.pulls.get(&snap.path).and_then(|v| v.iter().find(|p| p.number == number)).cloned() else {
            return div().child(self.card_head(t, "Pull request", "Not found".into(), cx));
        };
        let body = if p.body.trim().is_empty() { "No description.".to_string() } else { p.body.clone() };
        if self.note.read(cx).text() != body {
            self.note.update(cx, |n, cx| n.set_text(body, cx));
        }
        let spans = note_spans(&self.note.read(cx).text(), t, false);
        self.note.update(cx, |n, _| n.spans = spans);
        self.note.update(cx, |n, _| n.set_colors(t.ink_2, t.ink_3, gpui::transparent_black(), t.accent.opacity(0.22)));
        let state = if p.draft && p.state == "open" { "Draft" } else { match p.state.as_str() { "open" => "Open", "merged" => "Merged", _ => "Closed" } };
        let (url, head, head2) = (p.url.clone(), p.head.clone(), p.head.clone());
        let on_map = snap.branches.iter().any(|b| b.name == p.head);
        let pill_mono = |s: String| div().px(px(8.)).h(px(22.)).flex().items_center().rounded_full().bg(t.wash).font_family(MONO).text_size(px(11.5)).text_color(t.ink_2).child(s);
        div()
            .flex()
            .flex_col()
            .size_full()
            .pb_4()
            .child(self.card_head(t, &format!("Pull request #{} · {state}", p.number), p.title.clone(), cx))
            .child(
                div()
                    .flex_none()
                    .px_5()
                    .pb_3()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(avatar(self.avatar_for_login(&p.author), &p.author, 24., t))
                    .child(div().text_size(px(12.5)).text_color(t.ink_2).child(format!("{} · {}", p.author, ago(p.updated)))),
            )
            .child(div().flex_none().px_5().pb_4().flex().items_center().gap(px(8.)).child(pill_mono(p.head.clone())).child(icon("arrow-right", 14., t.ink_3)).child(pill_mono(p.base.clone())))
            .child(
                div()
                    .flex_none()
                    .px_5()
                    .pb_4()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .when(on_map, |d| d.child(button("show-pr", "Show on map", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.show_on_map(Focus::Branch(head.clone()), cx)))))
                    .when(on_map && p.state == "open", |d| d.child(button("pr-switch", "Check out", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| {
                        this.close_pop(cx);
                        this.switch_branch(head2.clone(), cx)
                    }))))
                    .child(button("pr-open", "Open in browser", Btn::Ghost, t).h(px(30.)).on_click(move |_, _, cx| cx.open_url(&url))),
            )
            .when(p.state == "open", |d| {
                let armed = self.confirm.clone().unwrap_or_default();
                let merge_btn = |id: &'static str, text: &'static str, method: &'static str| {
                    let key = format!("merge-{method}");
                    let on = armed == key;
                    button(id, if on { format!("Confirm {}", text.to_lowercase()) } else { text.to_string() }, Btn::Glass, t)
                        .h(px(30.))
                        .when(on, |b| b.bg(t.accent.opacity(0.28)))
                        .on_click(cx.listener(move |this, _, _, cx| this.merge_pull(number, method, cx)))
                };
                d.child(
                    div()
                        .flex_none()
                        .px_5()
                        .pb_3()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(merge_btn("pr-merge", "Merge", "merge"))
                        .child(merge_btn("pr-squash", "Squash", "squash"))
                        .child(merge_btn("pr-rebase", "Rebase", "rebase"))
                        .child(button("pr-approve", "Approve", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.review_pull(number, "APPROVE", cx))))
                        .child(button("pr-changes", "Request changes", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.review_pull(number, "REQUEST_CHANGES", cx))))
                        .child(button("pr-close", "Close", Btn::Ghost, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.set_pull_open(number, false, cx)))),
                )
            })
            .when(p.state == "closed", |d| d.child(div().flex_none().px_5().pb_3().flex().child(button("pr-reopen", "Reopen", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.set_pull_open(number, true, cx))))))
            .child(div().flex_none().px_5().pb_1().child(label("Description", t)))
            .child(
                div()
                    .id("pr-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .restrict_scroll_to_axis()
                    .on_scroll(|_, _, cx| cx.stop_propagation())
                    .px_5()
                    .child(div().text_size(px(13.5)).line_height(px(21.)).child(self.note.clone()))
                    .child(self.comments_view(t, snap, number)),
            )
            .child(self.composer(t, cx))
    }

    fn branch_card(&self, t: &Theme, snap: &Snapshot, name: &str, cx: &mut Context<Self>) -> Div {
        let tt = *t;
        let Some(b) = snap.branches.iter().find(|b| b.name == name).cloned() else {
            return div().child(self.card_head(t, "Branch", name.to_string(), cx));
        };
        let busy = self.busy.is_some();
        let mut people: Vec<(String, String, usize, i64)> = vec![];
        for c in b.own.iter().chain(std::iter::once(&b.tip)) {
            if let Some(p) = people.iter_mut().find(|p| p.1.eq_ignore_ascii_case(&c.email)) {
                p.2 += 1;
                p.3 = p.3.max(c.time);
            } else {
                people.push((c.author.clone(), c.email.clone(), 1, c.time));
            }
        }
        let kicker = if b.is_current {
            "Branch · you're here"
        } else {
            "Branch"
        };
        let summary = if b.is_default {
            "The main version of the project. Other branches split off from it and come back into it.".to_string()
        } else if b.own.is_empty() {
            format!("Nothing new here yet — it's the same as {}.", snap.default_branch)
        } else {
            format!("{} commit{} that {} doesn't have yet.", b.own.len(), if b.own.len() == 1 { "" } else { "s" }, snap.default_branch)
        };
        let (n2, n3, n4, tip) = (b.name.clone(), b.name.clone(), b.name.clone(), b.tip.sha.clone());
        let main = snap.default_branch.clone();
        let people_rows: Vec<_> = people
            .into_iter()
            .enumerate()
            .map(|(i, (name, email, count, time))| {
                let login = self.login_for(&email);
                div()
                    .id(("bperson", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_2()
                    .h(px(46.))
                    .rounded(px(R_BTN))
                    .hover(move |s| s.bg(tt.wash))
                    .child(avatar(login.as_ref().and_then(|l| self.avatar_for_login(l)), &name, 26., t))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(name.clone()))
                            .child(div().text_size(px(11.5)).text_color(t.ink_3).truncate().child(login.map(|l| format!("@{l}")).unwrap_or(email.clone()))),
                    )
                    .child(div().text_size(px(11.5)).text_color(t.ink_3).child(format!("{count} · {}", ago(time))))
            })
            .collect();
        let own_rows: Vec<_> = b
            .own
            .iter()
            .take(20)
            .enumerate()
            .map(|(i, c)| {
                let sha = c.sha.clone();
                div()
                    .id(("own", i))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_3()
                    .h(px(32.))
                    .rounded(px(R_BTN))
                    .cursor_pointer()
                    .hover(move |s| s.bg(tt.wash))
                    .on_click(cx.listener(move |this, _, _, cx| this.focus_commit(sha.clone(), cx)))
                    .child(div().flex_1().min_w_0().text_size(px(13.)).truncate().child(c.subject.clone()))
                    .child(div().flex_none().text_size(px(11.)).text_color(t.ink_3).child(ago(c.time)))
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .size_full()
            .pb_4()
            .child(self.card_head(t, kicker, b.name.clone(), cx))
            .child(div().px_5().pb_4().text_size(px(13.)).line_height(px(20.)).text_color(t.ink_2).child(summary))
            .child(
                div()
                    .px_5()
                    .pb_4()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .when(!b.is_current, |d| {
                        d.child(
                            disabled(button("switch", "Check out", Btn::Glass, t).h(px(30.)), busy)
                                .tooltip(tooltip("Switch your working files to this branch", Some("git switch".into()), t))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.close_pop(cx);
                                    this.switch_branch(n2.clone(), cx)
                                })),
                        )
                    })
                    .when(!b.is_default && !b.own.is_empty(), |d| {
                        d.child(
                            disabled(button("combine", format!("Merge into {main}"), Btn::Glass, t).h(px(30.)), busy)
                                .tooltip(tooltip(format!("Merge this branch's commits into {main}"), Some("git merge".into()), t))
                                .on_click(cx.listener(move |this, _, _, cx| this.combine_into_main(n3.clone(), cx))),
                        )
                    })
                    .child(button("show-branch", "Show on map", Btn::Glass, t).h(px(30.)).on_click(cx.listener(move |this, _, _, cx| this.show_on_map(Focus::Branch(n4.clone()), cx))))
                    .child(button("branch-from-tip", "Branch from here", Btn::Ghost, t).h(px(30.)).on_click(cx.listener(move |this, _, window, cx| this.open_new_branch_from(Some(tip.clone()), window, cx)))),
            )
            .when(b.has_upstream && (b.ahead > 0 || b.behind > 0), |d| d.child(div().px_5().pb_4().text_size(px(12.5)).text_color(t.ink_2).child(format!("{} to push · {} to pull", b.ahead, b.behind))))
            .child(div().px_5().pb_1().child(label("Contributors", t)))
            .child(div().px_3().pb_2().children(people_rows))
            .when(!own_rows.is_empty(), |d| {
                d.child(div().flex_none().px_5().pb_1().child(label("Commits", t))).child(
                    div().id("own-scroll").flex_1().min_h_0().overflow_y_scroll().restrict_scroll_to_axis().on_scroll(|_, _, cx| cx.stop_propagation()).px_2().children(own_rows),
                )
            })
    }

    // ---------------------------------------------------------------- sheets

    fn sheet_view(&mut self, sheet: Sheet, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inner: AnyElement = match sheet {
            Sheet::Settings => self.settings_sheet(t, window, cx).into_any_element(),
            Sheet::NewBranch => self.new_branch_sheet(t, window, cx).into_any_element(),
            Sheet::NewIssue => self.new_issue_sheet(t, window, cx).into_any_element(),
        };
        div()
            .id("sheet-backdrop")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::black().opacity(if t.dark { 0.55 } else { 0.2 }))
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| {
                this.sheet = None;
                cx.notify()
            }))
            .child(div().id("sheet").on_click(|_, _, cx| cx.stop_propagation()).child(inner).with_animation(
                "sheet-in",
                Animation::new(Duration::from_millis(260)).with_easing(gpui::ease_out_quint()),
                |d, v| d.opacity(v).mt(px((1. - v) * 14.)),
            ))
    }

    fn sheet_frame(&self, t: &Theme, w: f32, title: &str, cx: &Context<Self>) -> Div {
        glass(t)
            .w(px(w))
            .max_h(px(720.))
            .rounded(px(R_PANEL + 2.))
            .bg(t.surface)
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl_6()
                    .pr_3()
                    .h(px(56.))
                    .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title.to_string()))
                    .child(icon_button("close-sheet", "x", t).on_click(cx.listener(|this, _, _, cx| {
                        this.sheet = None;
                        cx.notify()
                    }))),
            )
    }

    fn field(&self, t: &Theme, focused: bool) -> Div {
        div()
            .rounded(px(8.))
            .bg(if focused { t.hover } else { t.surface_2 })
            .px_3()
            .py(px(7.))
            .text_size(px(13.5))
            .line_height(px(20.))
    }

    fn new_issue_sheet(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for e in [&self.issue_title, &self.issue_body] {
            e.update(cx, |m, _| m.set_colors(t.ink, t.ink_3, t.accent, t.accent.opacity(0.22)));
        }
        let f1 = self.issue_title.read(cx).handle().is_focused(window);
        let f2 = self.issue_body.read(cx).handle().is_focused(window);
        self.sheet_frame(t, 520., "New issue", cx).child(
            div()
                .p_6()
                .flex()
                .flex_col()
                .gap_4()
                .child(div().flex().flex_col().gap(px(6.)).child(label("Title", t)).child(self.field(t, f1).child(self.issue_title.clone())))
                .child(div().flex().flex_col().gap(px(6.)).child(label("Description", t)).child(self.field(t, f2).h(px(160.)).overflow_hidden().child(self.issue_body.clone())))
                .child(div().flex().justify_end().child(button("make-issue", "Create issue", Btn::Primary, t).on_click(cx.listener(|this, _, _, cx| this.create_issue(cx))))),
        )
    }

    fn new_branch_sheet(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.branch_name.update(cx, |m, _| m.set_colors(t.ink, t.ink_3, t.accent, t.accent.opacity(0.22)));
        let focused = self.branch_name.read(cx).handle().is_focused(window);
        let snap = self.snap().cloned();
        let from_text = match (&self.branch_from, &snap) {
            (Some(sha), Some(s)) => match find_commit(s, sha) {
                Some(c) => format!("It starts from the commit “{}” ({}).", c.subject, c.short),
                None => format!("It starts from commit {}.", &sha[..sha.len().min(7)]),
            },
            _ => format!("It starts from where you are now, on {}.", snap.and_then(|s| s.current).unwrap_or_default()),
        };
        self.sheet_frame(t, 460., "New branch", cx).child(
            div()
                .p_6()
                .flex()
                .flex_col()
                .gap_4()
                .child(div().text_size(px(13.5)).line_height(px(21.)).text_color(t.ink_2).child(format!("A branch is a safe copy where you can try ideas without touching anything else. {from_text}")))
                .child(div().flex().flex_col().gap(px(6.)).child(label("Name", t)).child(self.field(t, focused).font_family(MONO).child(self.branch_name.clone())))
                .child(div().flex().justify_end().child(button("make-branch", "Create branch", Btn::Primary, t).on_click(cx.listener(|this, _, _, cx| this.create_branch(cx))))),
        )
    }

    fn settings_sheet(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tt = *t;
        self.token_input.update(cx, |m, _| m.set_colors(t.ink, t.ink_3, t.accent, t.accent.opacity(0.22)));
        let token_focused = self.token_input.read(cx).handle().is_focused(window);
        let mode = self.settings.theme;
        let seg = |id: &'static str, text: &str, m: ThemeMode, cx: &Context<Self>| {
            let on = mode == m;
            div()
                .id(id)
                .flex_1()
                .h(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(R_BTN))
                .text_size(px(13.))
                .cursor_pointer()
                .when(on, |d| d.bg(tt.surface))
                .text_color(if on { t.ink } else { t.ink_2 })
                .when(!on, |d| d.hover(move |s| s.text_color(tt.ink)))
                .on_click(cx.listener(move |this, _, _, cx| this.set_theme(m, cx)))
                .child(text.to_string())
        };
        let accounts: Vec<_> = self
            .settings
            .accounts
            .clone()
            .into_iter()
            .map(|a| {
                let login = a.login.clone();
                let has_token = self.tokens.contains_key(&a.login);
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px_3()
                    .py(px(10.))
                    .child(avatar(self.avatar_for_login(&a.login), a.display_name(), 32., t))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.5)).font_weight(FontWeight::MEDIUM).child(a.display_name().to_string()))
                            .child(div().text_size(px(12.)).text_color(t.ink_3).truncate().child(format!("@{} · {}", a.login, a.email)))
                            .when(!has_token, |d| d.child(div().text_size(px(11.5)).text_color(t.danger).child("Token missing — paste it again below"))),
                    )
                    .child(
                        icon_button(SharedString::from(format!("rm-{login}")), "trash", t)
                            .tooltip(tooltip("Sign out of this account", None, t))
                            .on_click(cx.listener(move |this, _, _, cx| this.remove_account(&login, cx))),
                    )
            })
            .collect();
        let section = |title: &str| div().flex().flex_col().gap_3().child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(title.to_string()));
        self.sheet_frame(t, 600., "Settings", cx).child(
            div()
                .id("settings-scroll")
                .overflow_y_scroll()
                .p_6()
                .flex()
                .flex_col()
                .gap_6()
                .child(
                    section("Appearance").child(
                        div()
                            .flex()
                            .p(px(3.))
                            .gap(px(2.))
                            .rounded(px(8.))
                            .bg(t.surface_2)
                            .child(seg("theme-system", "System", ThemeMode::System, cx))
                            .child(seg("theme-light", "Light", ThemeMode::Light, cx))
                            .child(seg("theme-dark", "Dark", ThemeMode::Dark, cx)),
                    ),
                )
                .child(
                    section("GitHub accounts")
                        .child(div().text_size(px(13.)).line_height(px(19.)).text_color(t.ink_2).child("Add as many as you like — work, personal, school. Each project uses the right one, so the right name goes on every commit."))
                        .when(!accounts.is_empty(), |d| d.child(card(t).overflow_hidden().children(accounts)))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(self.field(t, token_focused).flex_1().font_family(MONO).child(self.token_input.clone()))
                                .child(disabled(button("add-token", if self.adding_account { "Checking…" } else { "Add" }, Btn::Primary, t), self.adding_account).on_click(cx.listener(|this, _, _, cx| this.add_token_account(cx)))),
                        )
                        .when_some(self.account_error.clone(), |d, e| d.child(div().text_size(px(12.5)).text_color(t.danger).child(e)))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(button("make-token", "Create a token", Btn::Secondary, t).on_click(|_, _, cx| {
                                    cx.open_url("https://github.com/settings/tokens/new?scopes=repo,read:user,user:email,workflow&description=Clean%20Gitty");
                                }))
                                .child(
                                    disabled(button("gh-import", "Import from GitHub CLI", Btn::Secondary, t), self.adding_account)
                                        .tooltip(tooltip("Bring in every account you've signed into with gh auth login", None, t))
                                        .on_click(cx.listener(|this, _, _, cx| this.import_gh_accounts(cx))),
                                ),
                        ),
                )
                .child(div().text_size(px(11.5)).text_color(t.ink_3).child(format!("Clean Gitty {} · Rust · GPUI", env!("CARGO_PKG_VERSION")))),
        )
    }

    // ---------------------------------------------------------------- toast

    fn toast_view(&self, t: &Theme) -> Option<impl IntoElement> {
        let toast = self.toast.clone()?;
        let color = match toast.kind {
            ToastKind::Bad => t.danger,
            _ => t.ink,
        };
        Some(
            div().absolute().bottom(px(24.)).left_0().right_0().flex().justify_center().child(
                glass(t)
                    .bg(t.wash)
                    .max_w(px(520.))
                    .px_4()
                    .py(px(10.))
                    .rounded(px(R_CARD))
                    .text_size(px(13.))
                    .text_color(color)
                    .child(toast.text.clone())
                    .with_animation(("toast", toast.id as usize), Animation::new(Duration::from_millis(320)).with_easing(gpui::ease_out_quint()), |d, v| d.opacity(v).mt(px((1. - v) * 16.))),
            ),
        )
    }
}

// ---------------------------------------------------------------------------
// Path helpers for the map

fn bezier(out: &mut Vec<(f32, f32)>, p0: (f32, f32), c1: (f32, f32), c2: (f32, f32), p3: (f32, f32)) {
    const N: usize = 20;
    for i in 0..=N {
        let s = i as f32 / N as f32;
        let u = 1. - s;
        let x = u * u * u * p0.0 + 3. * u * u * s * c1.0 + 3. * u * s * s * c2.0 + s * s * s * p3.0;
        let y = u * u * u * p0.1 + 3. * u * u * s * c1.1 + 3. * u * s * s * c2.1 + s * s * s * p3.1;
        if out.last().is_none_or(|l| (l.0 - x).abs() + (l.1 - y).abs() > 0.01) {
            out.push((x, y));
        }
    }
}

/// Keep the part of a left-to-right path that's left of `limit`.
fn clip_x(pts: &[(f32, f32)], limit: f32) -> Vec<(f32, f32)> {
    let mut out = vec![];
    for (i, p) in pts.iter().enumerate() {
        if p.0 <= limit {
            out.push(*p);
        } else {
            if i > 0 {
                let a = pts[i - 1];
                if a.0 <= limit && p.0 > a.0 {
                    let k = (limit - a.0) / (p.0 - a.0);
                    out.push((limit, a.1 + (p.1 - a.1) * k));
                }
            }
            break;
        }
    }
    out
}

fn lengths(pts: &[(f32, f32)]) -> Vec<f32> {
    let mut v = Vec::with_capacity(pts.len());
    let mut acc = 0.;
    v.push(0.);
    for w in pts.windows(2) {
        acc += ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt();
        v.push(acc);
    }
    v
}

fn point_at(pts: &[(f32, f32)], cum: &[f32], d: f32) -> (f32, f32) {
    let i = cum.partition_point(|c| *c < d).clamp(1, pts.len() - 1);
    let (a, b) = (pts[i - 1], pts[i]);
    let span = (cum[i] - cum[i - 1]).max(1e-4);
    let k = ((d - cum[i - 1]) / span).clamp(0., 1.);
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

/// The stretch of a path between two distances along it.
fn sub_path(pts: &[(f32, f32)], cum: &[f32], a: f32, b: f32) -> Vec<(f32, f32)> {
    let mut out = vec![point_at(pts, cum, a)];
    for (i, c) in cum.iter().enumerate() {
        if *c > a && *c < b {
            out.push(pts[i]);
        }
    }
    out.push(point_at(pts, cum, b));
    out
}

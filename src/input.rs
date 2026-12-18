//! A text field drawn by GPUI. Single- or multi-line with soft wrapping,
//! selection, IME (accents, Chinese/Japanese input), copy/paste and undo-free
//! simplicity. Based on GPUI's own input example, extended for wrapping.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, Hsla, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window, WrappedLine, actions, div,
    fill, point, prelude::*, px, relative, size,
};
use unicode_segmentation::*;

actions!(
    clean_input,
    [
        Backspace, Delete, Left, Right, Up, Down, SelectLeft, SelectRight, SelectUp, SelectDown, SelectAll,
        Home, End, Paste, Cut, Copy, Enter, Submit, WordLeft, WordRight, DeleteWord,
    ]
);

pub fn bind_keys(cx: &mut App) {
    let ctx = Some("CleanInput");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, ctx),
        KeyBinding::new("delete", Delete, ctx),
        KeyBinding::new("left", Left, ctx),
        KeyBinding::new("right", Right, ctx),
        KeyBinding::new("up", Up, ctx),
        KeyBinding::new("down", Down, ctx),
        KeyBinding::new("shift-left", SelectLeft, ctx),
        KeyBinding::new("shift-right", SelectRight, ctx),
        KeyBinding::new("shift-up", SelectUp, ctx),
        KeyBinding::new("shift-down", SelectDown, ctx),
        KeyBinding::new("home", Home, ctx),
        KeyBinding::new("end", End, ctx),
        KeyBinding::new("enter", Enter, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-a", SelectAll, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-v", Paste, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-c", Copy, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-x", Cut, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-enter", Submit, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("alt-left", WordLeft, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("alt-right", WordRight, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("alt-backspace", DeleteWord, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-left", Home, ctx),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-right", End, ctx),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-a", SelectAll, ctx),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-v", Paste, ctx),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-c", Copy, ctx),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-x", Cut, ctx),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-enter", Submit, ctx),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-left", WordLeft, ctx),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-right", WordRight, ctx),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-backspace", DeleteWord, ctx),
    ]);
}

pub enum InputEvent {
    Changed,
    Submitted,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    pub content: SharedString,
    pub placeholder: SharedString,
    pub multiline: bool,
    pub masked: bool,
    /// Selectable and copyable, but not editable.
    pub read_only: bool,
    pub text_color: Hsla,
    pub placeholder_color: Hsla,
    pub caret_color: Hsla,
    pub selection_color: Hsla,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    /// (paragraph start byte, laid out paragraph, its top y)
    last_layout: Vec<(usize, WrappedLine, Pixels)>,
    last_bounds: Option<Bounds<Pixels>>,
    last_line_height: Pixels,
    is_selecting: bool,
    pub min_lines: usize,
    /// Optional styling for read-only text: byte range, colour, bold, monospace.
    pub spans: Vec<Span>,
}

#[derive(Clone)]
pub struct Span {
    pub range: Range<usize>,
    pub color: Option<Hsla>,
    pub bold: bool,
    pub mono: bool,
}

impl EventEmitter<InputEvent> for TextInput {}

impl TextInput {
    pub fn new(cx: &mut Context<Self>, placeholder: impl Into<SharedString>, multiline: bool) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: "".into(),
            placeholder: placeholder.into(),
            multiline,
            masked: false,
            read_only: false,
            text_color: gpui::black(),
            placeholder_color: gpui::black().opacity(0.4),
            caret_color: gpui::black(),
            selection_color: gpui::black().opacity(0.15),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: vec![],
            last_bounds: None,
            last_line_height: px(20.),
            is_selecting: false,
            min_lines: 1,
            spans: vec![],
        }
    }

    pub fn handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    pub fn text(&self) -> String {
        self.content.to_string()
    }

    pub fn set_text(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.content = text.into();
        let end = self.content.len();
        self.selected_range = end..end;
        self.marked_range = None;
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    pub fn set_placeholder(&mut self, text: impl Into<SharedString>) {
        self.placeholder = text.into();
    }

    pub fn set_colors(&mut self, text: Hsla, placeholder: Hsla, caret: Hsla, selection: Hsla) {
        self.text_color = text;
        self.placeholder_color = placeholder;
        self.caret_color = caret;
        self.selection_color = selection;
    }

    fn display_text(&self) -> String {
        if self.masked {
            "•".repeat(self.content.chars().count())
        } else {
            self.content.to_string()
        }
    }

    fn left(&mut self, _: &Left, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), w, cx);
        } else {
            self.move_to(self.selected_range.start, w, cx)
        }
    }
    fn right(&mut self, _: &Right, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), w, cx);
        } else {
            self.move_to(self.selected_range.end, w, cx)
        }
    }
    fn up(&mut self, _: &Up, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.vertical(self.cursor_offset(), -1.0);
        self.move_to(t, w, cx);
    }
    fn down(&mut self, _: &Down, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.vertical(self.cursor_offset(), 1.0);
        self.move_to(t, w, cx);
    }
    fn select_up(&mut self, _: &SelectUp, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.vertical(self.cursor_offset(), -1.0);
        self.select_to(t, w, cx);
    }
    fn select_down(&mut self, _: &SelectDown, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.vertical(self.cursor_offset(), 1.0);
        self.select_to(t, w, cx);
    }
    fn word_left(&mut self, _: &WordLeft, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.previous_word(self.cursor_offset());
        self.move_to(t, w, cx);
    }
    fn word_right(&mut self, _: &WordRight, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.next_word(self.cursor_offset());
        self.move_to(t, w, cx);
    }
    fn delete_word(&mut self, _: &DeleteWord, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let t = self.previous_word(self.cursor_offset());
            self.select_to(t, w, cx);
        }
        self.replace_text_in_range(None, "", w, cx);
    }
    fn select_left(&mut self, _: &SelectLeft, w: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), w, cx);
    }
    fn select_right(&mut self, _: &SelectRight, w: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), w, cx);
    }
    fn select_all(&mut self, _: &SelectAll, w: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, w, cx);
        self.select_to(self.content.len(), w, cx)
    }
    fn home(&mut self, _: &Home, w: &mut Window, cx: &mut Context<Self>) {
        let c = self.cursor_offset();
        let start = self.content[..c].rfind('\n').map(|i| i + 1).unwrap_or(0);
        self.move_to(start, w, cx);
    }
    fn end(&mut self, _: &End, w: &mut Window, cx: &mut Context<Self>) {
        let c = self.cursor_offset();
        let end = self.content[c..].find('\n').map(|i| c + i).unwrap_or(self.content.len());
        self.move_to(end, w, cx);
    }
    fn backspace(&mut self, _: &Backspace, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.previous_boundary(self.cursor_offset()), w, cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }
    fn delete(&mut self, _: &Delete, w: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.select_to(self.next_boundary(self.cursor_offset()), w, cx)
        }
        self.replace_text_in_range(None, "", w, cx)
    }
    fn enter(&mut self, _: &Enter, w: &mut Window, cx: &mut Context<Self>) {
        if self.multiline {
            self.replace_text_in_range(None, "\n", w, cx);
        } else {
            cx.emit(InputEvent::Submitted);
        }
    }
    fn submit(&mut self, _: &Submit, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(InputEvent::Submitted);
    }
    fn paste(&mut self, _: &Paste, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = if self.multiline { text } else { text.replace('\n', " ").trim().to_string() };
            self.replace_text_in_range(None, &text, w, cx);
        }
    }
    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected_range.clone()].to_string()));
        }
    }
    fn cut(&mut self, _: &Cut, w: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() && !self.masked {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected_range.clone()].to_string()));
            self.replace_text_in_range(None, "", w, cx)
        }
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.is_selecting = true;
        if event.click_count >= 2 {
            let i = self.index_for_mouse_position(event.position);
            let s = self.previous_word(i.min(self.content.len()));
            let e = self.next_word(i);
            self.move_to(s, w, cx);
            self.select_to(e, w, cx);
            return;
        }
        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), w, cx);
        } else {
            self.move_to(self.index_for_mouse_position(event.position), w, cx)
        }
    }
    fn on_mouse_up(&mut self, _: &MouseUpEvent, _w: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }
    fn on_mouse_move(&mut self, event: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), w, cx);
        }
    }

    fn move_to(&mut self, offset: usize, _w: &Window, cx: &mut Context<Self>) {
        let offset = offset.min(self.content.len());
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed { self.selected_range.start } else { self.selected_range.end }
    }

    fn position_for_offset(&self, offset: usize) -> Option<Point<Pixels>> {
        let lh = self.last_line_height;
        for (start, line, top) in self.last_layout.iter().rev() {
            if offset >= *start {
                let local = (offset - start).min(line.len());
                let p = line.position_for_index(local, lh)?;
                return Some(point(p.x, p.y + *top));
            }
        }
        None
    }

    fn offset_for_local_point(&self, p: Point<Pixels>) -> usize {
        let lh = self.last_line_height;
        let mut chosen = None;
        for (i, (start, line, top)) in self.last_layout.iter().enumerate() {
            let h = line.size(lh).height;
            let last = i + 1 == self.last_layout.len();
            if p.y < *top + h || last {
                chosen = Some((*start, line, *top));
                break;
            }
        }
        let Some((start, line, top)) = chosen else { return 0 };
        let local = point(p.x.max(px(0.)), (p.y - top).max(px(0.)));
        let idx = match line.closest_index_for_position(local, lh) {
            Ok(i) | Err(i) => i,
        };
        (start + idx).min(self.content.len())
    }

    fn vertical(&self, offset: usize, dir: f32) -> usize {
        if !self.multiline {
            return if dir < 0.0 { 0 } else { self.content.len() };
        }
        let Some(p) = self.position_for_offset(offset) else { return offset };
        let target = point(p.x, p.y + self.last_line_height * dir + self.last_line_height * 0.5);
        if target.y < px(0.) {
            return 0;
        }
        self.offset_for_local_point(target)
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let Some(bounds) = self.last_bounds else { return 0 };
        self.offset_for_local_point(position - bounds.origin)
    }

    fn select_to(&mut self, offset: usize, _w: &Window, cx: &mut Context<Self>) {
        let offset = offset.min(self.content.len());
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8 = 0;
        let mut utf16 = 0;
        for ch in self.content.chars() {
            if utf16 >= offset {
                break;
            }
            utf16 += ch.len_utf16();
            utf8 += ch.len_utf8();
        }
        utf8
    }
    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16 = 0;
        let mut utf8 = 0;
        for ch in self.content.chars() {
            if utf8 >= offset {
                break;
            }
            utf8 += ch.len_utf8();
            utf16 += ch.len_utf16();
        }
        utf16
    }
    fn range_to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(r.start)..self.offset_to_utf16(r.end)
    }
    fn range_from_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(r.start)..self.offset_from_utf16(r.end)
    }
    fn previous_boundary(&self, offset: usize) -> usize {
        self.content.grapheme_indices(true).rev().find_map(|(i, _)| (i < offset).then_some(i)).unwrap_or(0)
    }
    fn next_boundary(&self, offset: usize) -> usize {
        self.content.grapheme_indices(true).find_map(|(i, _)| (i > offset).then_some(i)).unwrap_or(self.content.len())
    }
    fn previous_word(&self, offset: usize) -> usize {
        self.content
            .unicode_word_indices()
            .rev()
            .find_map(|(i, _)| (i < offset).then_some(i))
            .unwrap_or(0)
    }
    fn next_word(&self, offset: usize) -> usize {
        self.content
            .unicode_word_indices()
            .find_map(|(i, w)| (i + w.len() > offset).then_some(i + w.len()))
            .unwrap_or(self.content.len())
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _w: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _w: &mut Window, _cx: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.range_to_utf16(&self.selected_range), reversed: self.selection_reversed })
    }

    fn set_selected_text_range(&mut self, range_utf16: Range<usize>, _w: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        cx.notify();
    }

    fn text_length_utf16(&mut self, _w: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(&self, _w: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _w: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let new_text = if self.multiline { new_text.to_string() } else { new_text.replace('\n', " ") };
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.content = (self.content[0..range.start].to_owned() + &new_text + &self.content[range.end..]).into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.content = (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..]).into();
        self.marked_range = (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        let start16 = self.offset_to_utf16(range.start);
        let len16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|s| self.range_from_utf16(&(start16 + s.start.min(len16)..start16 + s.end.min(len16))))
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        cx.emit(InputEvent::Changed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _w: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let a = self.position_for_offset(range.start)?;
        let b = self.position_for_offset(range.end)?;
        Some(Bounds::from_corners(
            bounds.origin + a,
            bounds.origin + point(b.x.max(a.x + px(1.)), b.y + self.last_line_height),
        ))
    }

    fn character_index_for_point(&mut self, p: Point<Pixels>, _w: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        let bounds = self.last_bounds?;
        Some(self.offset_to_utf16(self.offset_for_local_point(p - bounds.origin)))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct Prepaint {
    lines: Vec<(usize, WrappedLine, Pixels)>,
    cursor: Option<PaintQuad>,
    selections: Vec<PaintQuad>,
    placeholder: bool,
}

struct Layout {
    lines: Vec<(usize, WrappedLine, Pixels)>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let input = self.input.read(cx);
        let lh = window.line_height();
        let rows = if input.multiline {
            // Height follows the wrapped content from the last frame.
            let wrapped: usize = input
                .last_layout
                .iter()
                .map(|(_, l, _)| l.wrap_boundaries().len() + 1)
                .sum::<usize>()
                .max(input.content.split('\n').count());
            wrapped.max(input.min_lines)
        } else {
            1
        };
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = (lh * rows as f32).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepaint {
        let input = self.input.read(cx);
        let style = window.text_style();
        let lh = window.line_height();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let placeholder = input.content.is_empty();
        let text: SharedString = if placeholder { input.placeholder.clone() } else { input.display_text().into() };
        let color = if placeholder { input.placeholder_color } else { input.text_color };
        let wrap = if input.multiline { Some(bounds.size.width) } else { None };

        let mut lines = vec![];
        let mut start = 0usize;
        let mut top = px(0.);
        for para in text.split('\n') {
            let run = TextRun {
                len: para.len(),
                font: style.font(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let mut runs = vec![run.clone()];
            if !placeholder && !input.spans.is_empty() {
                // Cut the paragraph at every span edge and style each piece.
                let (p0, p1) = (start, start + para.len());
                let mut cuts = vec![p0, p1];
                for sp in &input.spans {
                    for e in [sp.range.start, sp.range.end] {
                        if e > p0 && e < p1 {
                            cuts.push(e);
                        }
                    }
                }
                cuts.sort_unstable();
                cuts.dedup();
                runs = cuts
                    .windows(2)
                    .map(|w| {
                        let mut r = TextRun { len: w[1] - w[0], ..run.clone() };
                        for sp in input.spans.iter().filter(|sp| sp.range.start <= w[0] && sp.range.end >= w[1]) {
                            if let Some(c) = sp.color {
                                r.color = c;
                            }
                            if sp.bold {
                                r.font.weight = gpui::FontWeight::SEMIBOLD;
                            }
                            if sp.mono {
                                r.font.family = crate::theme::MONO.into();
                            }
                        }
                        r
                    })
                    .filter(|r| r.len > 0)
                    .collect();
                if runs.is_empty() {
                    runs = vec![run.clone()];
                }
            }
            if !placeholder {
                if let Some(m) = input.marked_range.as_ref() {
                    let (a, b) = (m.start.max(start), m.end.min(start + para.len()));
                    if a < b {
                        runs = vec![
                            TextRun { len: a - start, ..run.clone() },
                            TextRun {
                                len: b - a,
                                underline: Some(UnderlineStyle { color: Some(color), thickness: px(1.), wavy: false }),
                                ..run.clone()
                            },
                            TextRun { len: start + para.len() - b, ..run.clone() },
                        ]
                        .into_iter()
                        .filter(|r| r.len > 0)
                        .collect();
                    }
                }
            }
            let shaped = window
                .text_system()
                .shape_text(SharedString::from(para.to_string()), font_size, &runs, wrap, None)
                .ok()
                .and_then(|mut v| if v.is_empty() { None } else { Some(v.remove(0)) })
                .unwrap_or_default();
            let h = shaped.size(lh).height.max(lh);
            lines.push((start, shaped, top));
            top += h;
            start += para.len() + 1;
        }

        // Temporarily store layout so the geometry helpers work this frame.
        let (sel, cursor_off) = (input.selected_range.clone(), input.cursor_offset());
        let caret_color = input.caret_color;
        let sel_color = input.selection_color;
        let masked_or_placeholder = placeholder;
        let layout = Layout { lines };
        let pos = |off: usize| -> Point<Pixels> {
            for (s, line, t) in layout.lines.iter().rev() {
                if off >= *s {
                    let local = (off - s).min(line.len());
                    let p = line.position_for_index(local, lh).unwrap_or_default();
                    return point(p.x, p.y + *t);
                }
            }
            point(px(0.), px(0.))
        };

        let mut selections = vec![];
        let mut cursor = None;
        if masked_or_placeholder || sel.is_empty() {
            let p = if masked_or_placeholder { point(px(0.), px(0.)) } else { pos(cursor_off) };
            cursor = Some(fill(Bounds::new(bounds.origin + p, size(px(2.), lh)), caret_color));
        } else {
            let a = pos(sel.start);
            let b = pos(sel.end);
            if a.y == b.y {
                selections.push(fill(Bounds::from_corners(bounds.origin + a, bounds.origin + point(b.x, b.y + lh)), sel_color));
            } else {
                selections.push(fill(
                    Bounds::from_corners(bounds.origin + a, bounds.origin + point(bounds.size.width, a.y + lh)),
                    sel_color,
                ));
                if b.y > a.y + lh {
                    selections.push(fill(
                        Bounds::from_corners(bounds.origin + point(px(0.), a.y + lh), bounds.origin + point(bounds.size.width, b.y)),
                        sel_color,
                    ));
                }
                selections.push(fill(
                    Bounds::from_corners(bounds.origin + point(px(0.), b.y), bounds.origin + point(b.x, b.y + lh)),
                    sel_color,
                ));
            }
        }
        Prepaint { lines: layout.lines, cursor, selections, placeholder }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut Prepaint,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.input.read(cx).focus_handle.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.input.clone()), cx);
        for s in prepaint.selections.drain(..) {
            window.paint_quad(s);
        }
        let lh = window.line_height();
        for (_, line, top) in prepaint.lines.iter() {
            let _ = line.paint(bounds.origin + point(px(0.), *top), lh, gpui::TextAlign::Left, None, window, cx);
        }
        if focus.is_focused(window) {
            if let Some(c) = prepaint.cursor.take() {
                window.paint_quad(c);
            }
        }
        let lines = std::mem::take(&mut prepaint.lines);
        let placeholder = prepaint.placeholder;
        self.input.update(cx, |input, _| {
            input.last_layout = if placeholder { vec![] } else { lines };
            input.last_bounds = Some(bounds);
            input.last_line_height = lh;
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .w_full()
            .key_context("CleanInput")
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::delete_word))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(TextElement { input: cx.entity() })
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

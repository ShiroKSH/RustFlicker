use super::{Filter, Gallery, Screen};
use gpui::{
    Bounds, Context, EntityInputHandler, KeyDownEvent, Pixels, Point, UTF16Selection, Window,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

fn byte_index(text: &str, utf16: usize) -> usize {
    let mut count = 0;
    for (offset, ch) in text.char_indices() {
        count += ch.len_utf16();
        if count > utf16 {
            return offset;
        }
    }
    text.len()
}

impl Gallery {
    pub(super) fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.clear();
        self.marked = None;
        self.select_all = false;
        self.editing = true;
        self.refine(true, window);
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let key = k.key.as_str();
        if k.modifiers.alt || k.modifiers.platform {
            return;
        }
        if k.modifiers.control {
            match key {
                "q" | "й" => cx.quit(),
                "o" | "щ" => self.choose(window, cx),
                "d" | "в" if self.screen != Screen::Sources => {
                    self.favorite(self.catalog.cursor, window, cx)
                }
                "a" | "ф" | "f" | "а" | "k" | "л" => {
                    self.set_screen(Screen::Gallery, window, cx);
                    self.editing = true;
                    self.select_all = !self.query.is_empty();
                    cx.notify();
                }
                "v" | "м" if self.screen == Screen::Gallery => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        self.replace_text_in_range(None, &text, window, cx);
                    }
                }
                "space" if self.screen != Screen::Sources => self.toggle_preview(window, cx),
                _ => return,
            }
        } else {
            match key {
                "escape" if self.screen != Screen::Gallery => {
                    self.set_screen(Screen::Gallery, window, cx)
                }
                "escape" => self.hide(window, cx),
                "f5" => {
                    self.notice = None;
                    self.refresh();
                    cx.notify();
                }
                _ if self.screen == Screen::Sources => return,
                "enter" | "numpadenter" if !ev.is_held => {
                    self.copy(self.catalog.cursor, window, cx)
                }
                "left" => self.navigate(-1, window, cx),
                "right" => self.navigate(1, window, cx),
                "up" => self.navigate(-(self.cols as isize), window, cx),
                "down" => self.navigate(self.cols as isize, window, cx),
                "home" => self.navigate(-(self.catalog.len() as isize), window, cx),
                "end" => self.navigate(self.catalog.len() as isize, window, cx),
                "pageup" => self.navigate(-((self.cols * 2) as isize), window, cx),
                "pagedown" => self.navigate((self.cols * 2) as isize, window, cx),
                "tab" => {
                    let i = Filter::TABS
                        .iter()
                        .position(|(t, _)| *t == self.catalog.filter)
                        .unwrap_or_default();
                    let n = Filter::TABS.len();
                    let step = if k.modifiers.shift { n - 1 } else { 1 };
                    self.filter(Filter::TABS[(i + step) % n].0, window, cx);
                }
                "space"
                    if self.screen == Screen::Preview || !self.editing || self.query.is_empty() =>
                {
                    if !ev.is_held {
                        self.toggle_preview(window, cx);
                    }
                }
                "backspace" if self.screen == Screen::Gallery => {
                    if self.select_all {
                        self.clear(window, cx);
                    } else if let Some((pos, _)) = self.query.grapheme_indices(true).next_back() {
                        self.query.truncate(pos);
                        self.marked = None;
                        self.editing = true;
                        self.refine(true, window);
                        cx.notify();
                    }
                }
                "delete" if self.select_all => self.clear(window, cx),
                _ => return,
            }
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = if self.screen == Screen::Preview {
            Screen::Gallery
        } else {
            Screen::Preview
        };
        self.set_screen(next, window, cx);
    }

    fn selection(&self) -> Range<usize> {
        let end = self.query.encode_utf16().count();
        if self.select_all { 0..end } else { end..end }
    }

    fn insert(
        &mut self,
        range: Option<Range<usize>>,
        s: &str,
        mark: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.screen != Screen::Gallery {
            return;
        }
        let range = range
            .or_else(|| self.marked.take())
            .unwrap_or_else(|| self.selection());
        let start = byte_index(&self.query, range.start);
        let end = byte_index(&self.query, range.end).max(start);
        let room = 128usize.saturating_sub(
            self.query[..start].chars().count() + self.query[end..].chars().count(),
        );
        let s: String = s.chars().filter(|ch| !ch.is_control()).take(room).collect();
        if s.is_empty() && start == end {
            return;
        }
        let start_utf16 = self.query[..start].encode_utf16().count();
        self.query.replace_range(start..end, &s);
        self.marked = mark.then_some(start_utf16..start_utf16 + s.encode_utf16().count());
        self.select_all = false;
        self.editing = true;
        self.notice = None;
        self.refine(true, window);
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
}

impl EntityInputHandler for Gallery {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let start = byte_index(&self.query, range.start);
        let end = byte_index(&self.query, range.end).max(start);
        *actual = Some(
            self.query[..start].encode_utf16().count()..self.query[..end].encode_utf16().count(),
        );
        Some(self.query[start..end].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.selection(),
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone()
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert(range, text, false, window, cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert(range, text, true, window, cx);
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.selection().end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf16_boundaries() {
        assert_eq!(byte_index("я😁ж", 1), 2);
        assert_eq!(byte_index("я😁ж", 2), 2);
        assert_eq!(byte_index("я😁ж", 3), 6);
        assert_eq!(byte_index("я😁ж", 99), 8);
    }
}

mod input;
mod view;

use crate::{
    features::{Catalog, Filter, Index, PreviewSize, Previews, Scan, Settings},
    shared::desktop::{Command, Desktop},
};
use gpui::{
    Context, FocusHandle, PathPromptOptions, ScrollStrategy, UniformListScrollHandle, Window,
};
use std::{ops::Range, path::PathBuf};

#[derive(PartialEq, Eq, Clone, Copy)]
enum Screen {
    Gallery,
    Preview,
    Sources,
}

pub struct Gallery {
    focus: FocusHandle,
    desktop: Desktop,
    index: Index,
    catalog: Catalog,
    previews: Previews,
    settings: Settings,
    config: PathBuf,
    scroll: UniformListScrollHandle,
    roots_scroll: UniformListScrollHandle,
    cols: usize,
    viewport: (u32, u32),
    screen: Screen,
    query: String,
    marked: Option<Range<usize>>,
    select_all: bool,
    editing: bool,
    loading: bool,
    unavailable: usize,
    notice: Option<String>,
    pointer: Option<gpui::Point<gpui::Pixels>>,
    settings_ok: bool,
    visible: bool,
}

impl Gallery {
    pub fn new(
        config: PathBuf,
        folders: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (tx, events) = async_channel::bounded(12);
        let desktop = Desktop::attach(window, tx).expect("Не удалось подключить окно");
        let (index, scans) = Index::start();
        let (previews, pictures) = Previews::start();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let settings = Settings::load(&config);
        let settings_ok = settings.is_ok();
        let mut gallery = Self {
            focus,
            desktop,
            index,
            previews,
            config,
            settings_ok,
            settings: settings.unwrap_or_default(),
            scroll: UniformListScrollHandle::new(),
            roots_scroll: UniformListScrollHandle::new(),
            catalog: Catalog::default(),
            cols: 4,
            viewport: (0, 0),
            screen: Screen::Gallery,
            query: String::new(),
            marked: None,
            select_all: false,
            editing: false,
            loading: false,
            unavailable: 0,
            notice: None,
            pointer: None,
            visible: true,
        };
        if !folders.is_empty() {
            gallery.add(folders);
        }
        if gallery.index.version == 0 {
            gallery.refresh();
        }
        window.on_window_should_close(cx, {
            let weak = cx.weak_entity();
            move |window, cx| {
                let _ = weak.update(cx, |this, cx| this.hide(window, cx));
                false
            }
        });
        cx.spawn_in(window, async move |weak, cx| {
            while let Ok(event) = events.recv().await {
                if weak
                    .update_in(cx, |this, window, cx| match event {
                        Command::Quit => cx.quit(),
                        Command::Toggle if this.desktop.foreground() => this.hide(window, cx),
                        _ => this.show(window, cx),
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |weak, cx| {
            while let Ok(scan) = scans.recv().await {
                if weak
                    .update_in(cx, |this, window, cx| this.listed(scan, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |weak, cx| {
            while let Ok(image) = pictures.recv().await {
                if weak
                    .update_in(cx, |this, window, cx| {
                        this.previews.accept(image, window);
                        if this.visible {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        gallery
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.desktop.show();
        self.visible = true;
        self.focus.focus(window, cx);
        self.pointer = Some(window.mouse_position());
        self.reveal();
        self.present(window);
        cx.notify();
    }

    fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visible = false;
        self.desktop.hide();
        self.query.clear();
        self.select_all = false;
        self.marked = None;
        self.editing = false;
        self.screen = Screen::Gallery;
        self.catalog.filter = Filter::All;
        self.refine(true, window);
        self.notice = None;
        cx.notify();
    }

    fn save(&mut self) {
        if self.settings_ok && self.settings.save(&self.config).is_err() {
            self.notice = Some("Не удалось сохранить настройки".into());
        }
    }

    fn refresh(&mut self) {
        self.loading = !self.settings.roots.is_empty();
        self.index.refresh(&self.settings);
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        let mut added = false;
        let mut invalid = false;
        for path in paths {
            match self.settings.add(path) {
                Ok(changed) => added |= changed,
                Err(_) => invalid = true,
            }
        }
        self.notice = if invalid {
            Some("Выберите папку, картинку, GIF или видео".into())
        } else if !added {
            Some("Уже в галерее".into())
        } else {
            None
        };
        if added {
            self.screen = Screen::Gallery;
            self.query.clear();
            self.marked = None;
            self.select_all = false;
            self.editing = false;
            self.catalog.filter = Filter::All;
            self.catalog.cursor = 0;
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
            self.save();
            self.refresh();
        }
    }

    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Добавить в галерею".into()),
        });
        cx.spawn_in(window, async move |weak, cx| {
            let selected = choice.await;
            let _ = weak.update_in(cx, |this, window, cx| {
                match selected {
                    Ok(Ok(Some(paths))) => this.add(paths),
                    Ok(Ok(None)) => {}
                    _ => this.notice = Some("Не удалось открыть выбор папки".into()),
                }
                this.focus.focus(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn listed(&mut self, scan: Scan, window: &mut Window, cx: &mut Context<Self>) {
        if scan.version != self.index.version {
            return;
        }
        self.loading = false;
        self.unavailable = scan.missed;
        let before = self.catalog.cursor;
        self.catalog
            .replace(scan.items, &self.query, &self.settings);
        if !self.visible {
            self.catalog.cursor = 0;
        }
        if before != self.catalog.cursor && self.screen == Screen::Gallery {
            self.reveal();
        }
        if self.catalog.len() == 0 && self.screen == Screen::Preview {
            self.screen = Screen::Gallery;
        }
        self.present(window);
        cx.notify();
    }

    fn present(&mut self, window: &mut Window) {
        let item = if self.visible && self.screen != Screen::Sources {
            self.catalog.selected()
        } else {
            None
        };
        let size = if self.screen == Screen::Preview {
            PreviewSize::Large
        } else {
            PreviewSize::Hover
        };
        self.previews.present(item, size, window);
    }

    fn reveal(&self) {
        self.scroll
            .scroll_to_item(self.catalog.cursor / self.cols, ScrollStrategy::Nearest);
    }

    fn refine(&mut self, reset: bool, window: &mut Window) {
        self.catalog.refine(&self.query, &self.settings, reset);
        if reset {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.pointer = Some(window.mouse_position());
        self.present(window);
    }

    fn filter(&mut self, tab: Filter, window: &mut Window, cx: &mut Context<Self>) {
        self.catalog.filter = tab;
        self.screen = Screen::Gallery;
        self.editing = false;
        self.notice = None;
        self.refine(true, window);
        cx.notify();
    }

    fn navigate(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        self.catalog.step(delta);
        self.editing = false;
        self.select_all = false;
        self.pointer = Some(window.mouse_position());
        self.reveal();
        self.present(window);
        cx.notify();
    }

    fn favorite(&mut self, pos: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.catalog.get(pos) else {
            return;
        };
        let path = m.key.path.to_path_buf();
        if !self.settings.favorites.remove(&path) {
            self.settings.favorites.insert(path);
        }
        self.save();
        if self.catalog.filter == Filter::Stars {
            self.refine(false, window);
            self.reveal();
            if self.catalog.len() == 0 {
                self.screen = Screen::Gallery;
            }
        }
        cx.notify();
    }

    fn set_screen(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) {
        if screen == Screen::Preview && self.catalog.selected().is_none() {
            return;
        }
        self.screen = screen;
        self.editing = false;
        self.select_all = false;
        self.pointer = Some(window.mouse_position());
        if screen == Screen::Gallery {
            self.reveal();
        }
        self.present(window);
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn copy(&mut self, pos: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.catalog.get(pos) else {
            return;
        };
        match self.desktop.copy(&file.key.path) {
            Ok(()) => self.hide(window, cx),
            Err(err) => {
                self.notice = Some(err.to_string());
                self.refresh();
                cx.notify();
            }
        }
    }
}

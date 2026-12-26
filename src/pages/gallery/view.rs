use super::{Filter, Gallery, PreviewSize, Screen};
use crate::{entities::Kind, widgets::*};
use gpui::{
    Context, Div, ElementInputHandler, ExternalPaths, FontWeight, MouseMoveEvent, ObjectFit, Role,
    StyledImage, Window, WindowControlArea, canvas, div, img, prelude::*, px, rgb, rgba,
    uniform_list,
};

// Keep keyboard copy on a visible row when the wheel scrolls past the selection.
fn visible_cursor(
    cursor: usize,
    len: usize,
    cols: usize,
    offset: f32,
    height: f32,
    pitch: f32,
) -> usize {
    let first = ((offset + pitch * 0.5) / pitch).floor() as usize;
    let last = ((offset + height - pitch * 0.5) / pitch).floor() as usize;
    let row = (cursor / cols).clamp(first, last.max(first));
    (row * cols + cursor % cols).min(len.saturating_sub(1))
}

impl Gallery {
    fn search(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let focus = self.focus.clone();
        let empty = self.query.is_empty();
        let active = self.editing || !empty;
        row()
            .id("search")
            .min_w_0()
            .flex_1()
            .h(px(42.))
            .px(px(13.))
            .gap(px(10.))
            .relative()
            .rounded(px(11.))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(if self.editing { 0x829e50 } else { LINE }))
            .role(Role::TextInput)
            .aria_label("Поиск по имени файла или папке")
            .aria_value(self.query.clone())
            .aria_keyshortcuts("Control+K")
            .cursor_text()
            .on_click(cx.listener(|this, _, window, cx| {
                this.focus.focus(window, cx);
                this.editing = true;
                this.select_all = false;
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx);
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(icon("search", 19., if active { LIME } else { SUB }))
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .when(self.editing && empty, |s| {
                        s.child(div().w(px(2.)).h(px(18.)).mr(px(2.)).bg(rgb(LIME)))
                    })
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(14.))
                            .whitespace_nowrap()
                            .text_ellipsis_start()
                            .text_color(rgb(if empty { MUTE } else { INK }))
                            .when(self.select_all, |s| s.bg(rgb(0x485d30)))
                            .child(if empty {
                                "Поиск по имени или папке".to_owned()
                            } else {
                                self.query.clone()
                            }),
                    )
                    .when(self.editing && !empty && !self.select_all, |s| {
                        s.child(
                            div()
                                .w(px(2.))
                                .flex_shrink_0()
                                .h(px(18.))
                                .ml(px(1.))
                                .bg(rgb(LIME)),
                        )
                    }),
            )
            .when(empty, |s| s.child(keycap("Ctrl K")))
            .when(!empty, |s| {
                s.child(
                    row()
                        .id("clear")
                        .role(Role::Button)
                        .aria_label("Очистить поиск")
                        .size(px(23.))
                        .rounded_full()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(OVER)))
                        .child(icon("close", 14., SUB))
                        .on_click(cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.clear(window, cx);
                        })),
                )
            })
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        row()
            .h(px(76.))
            .flex_shrink_0()
            .px(px(22.))
            .gap(px(16.))
            .child(
                row()
                    .h_full()
                    .gap(px(10.))
                    .pr(px(6.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(brand())
                    .child(
                        div()
                            .text_size(px(19.))
                            .font_weight(FontWeight::BOLD)
                            .child("RustFlicker"),
                    ),
            )
            .when(self.screen == Screen::Gallery, |s| s.child(self.search(cx)))
            .when(self.screen != Screen::Gallery, |s| {
                s.child(
                    row()
                        .flex_1()
                        .h_full()
                        .window_control_area(WindowControlArea::Drag),
                )
            })
            .child(
                row()
                    .gap(px(5.))
                    .child(
                        row()
                            .id("sources")
                            .role(Role::Button)
                            .aria_label("Папки и файлы")
                            .gap(px(7.))
                            .h(px(36.))
                            .px(px(11.))
                            .rounded(px(9.))
                            .cursor_pointer()
                            .text_color(rgb(if self.screen == Screen::Sources {
                                LIME
                            } else {
                                INK
                            }))
                            .when(self.screen == Screen::Sources, |s| s.bg(rgb(OVER)))
                            .hover(|s| s.bg(rgb(OVER)))
                            .child(icon(
                                "folder",
                                18.,
                                if self.screen == Screen::Sources {
                                    LIME
                                } else {
                                    SUB
                                },
                            ))
                            .child("Папки")
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.set_screen(
                                    if this.screen == Screen::Sources {
                                        Screen::Gallery
                                    } else {
                                        Screen::Sources
                                    },
                                    w,
                                    cx,
                                )
                            })),
                    )
                    .child(div().w(px(1.)).h(px(19.)).mx(px(5.)).bg(rgb(LINE)))
                    .child(
                        icon_button("hide", "Скрыть окно", "close")
                            .on_click(cx.listener(|this, _, w, cx| this.hide(w, cx))),
                    ),
            )
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let by_name = self.settings.by_name;
        row()
            .px(px(22.))
            .h(px(49.))
            .pb(px(13.))
            .flex_shrink_0()
            .gap(px(3.))
            .children(Filter::TABS.into_iter().map(|(tab, label)| {
                let selected = self.catalog.filter == tab;
                let ink = if selected { LIME } else { SUB };
                row()
                    .id(label)
                    .role(Role::Tab)
                    .aria_label(label)
                    .aria_selected(selected)
                    .cursor_pointer()
                    .gap(px(6.))
                    .h(px(32.))
                    .px(px(12.))
                    .rounded(px(9.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(13.))
                    .text_color(rgb(ink))
                    .when(selected, |s| s.bg(rgb(0x293421)))
                    .when(!selected, |s| {
                        s.hover(|h| h.bg(rgb(PANEL)).text_color(rgb(INK)))
                    })
                    .when(tab == Filter::Stars, |s| {
                        s.child(icon(if selected { "liked" } else { "heart" }, 15., ink))
                    })
                    .when(tab == Filter::All, |s| s.child(icon("grid", 15., ink)))
                    .child(label)
                    .on_click(cx.listener(move |this, _, w, cx| this.filter(tab, w, cx)))
            }))
            .child(div().flex_1())
            .child(
                row()
                    .id("sort")
                    .role(Role::Button)
                    .aria_label("Изменить сортировку")
                    .h(px(32.))
                    .px(px(9.))
                    .gap(px(8.))
                    .text_size(px(13.))
                    .text_color(rgb(SUB))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(PANEL)).text_color(rgb(INK)))
                    .child(icon("sort", 16., SUB))
                    .child(if by_name {
                        "По имени"
                    } else {
                        "Сначала новые"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.by_name = !this.settings.by_name;
                        this.save();
                        this.refresh();
                        cx.notify();
                    })),
            )
    }

    fn empty(&self, cx: &mut Context<Self>) -> Div {
        let fresh = self.settings.roots.is_empty();
        let (title, details) = if self.loading {
            ("Ищем файлы", "Можно продолжать пользоваться поиском")
        } else if fresh {
            (
                "Мемы и клипы под рукой",
                "Перетащите сюда папку или выберите её на компьютере",
            )
        } else if !self.query.is_empty() {
            (
                "Ничего не нашлось",
                "Попробуйте другое название или очистите поиск",
            )
        } else if self.catalog.filter == Filter::Stars {
            (
                "Здесь будет избранное",
                "Нажмите сердечко на карточке или Ctrl+D",
            )
        } else if self.catalog.filter != Filter::All {
            (
                "В этой категории пока пусто",
                "Посмотрите другие файлы или добавьте папку",
            )
        } else {
            (
                "В папках пока нет медиа",
                "Добавьте изображения, GIF или видеоклипы",
            )
        };
        column()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .pb(px(14.))
            .child(illustration())
            .child(
                div()
                    .mt(px(12.))
                    .text_size(px(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_color(rgb(SUB))
                    .text_size(px(14.))
                    .child(details),
            )
            .when(!self.loading, |s| {
                s.child(
                    row()
                        .mt(px(20.))
                        .when(
                            !fresh
                                && (!self.query.is_empty() || self.catalog.filter != Filter::All),
                            |s| {
                                s.child(
                                    primary("reset", "Показать все")
                                        .child("Показать все")
                                        .on_click(cx.listener(|this, _, w, cx| {
                                            this.clear(w, cx);
                                            this.filter(Filter::All, w, cx)
                                        })),
                                )
                            },
                        )
                        .when(
                            fresh || (self.query.is_empty() && self.catalog.filter == Filter::All),
                            |s| {
                                s.child(
                                    primary("choose", "Выбрать папку")
                                        .child(icon("add", 18., DARK))
                                        .child("Выбрать папку")
                                        .on_click(cx.listener(|this, _, w, cx| this.choose(w, cx))),
                                )
                            },
                        ),
                )
            })
    }

    fn tile(&mut self, pos: usize, thumb: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let file = self.catalog.get(pos).expect("видимый файл");
        let selected = self.catalog.cursor == pos;
        let liked = self.settings.favorites.contains(file.key.path.as_ref());
        let kind = file.kind;
        let title = file.title.clone();
        let (image, failed) = self.previews.picture(file, PreviewSize::Hover);
        let edge = if selected { LIME } else { BG };
        let media = row()
            .relative()
            .justify_center()
            .size_full()
            .overflow_hidden()
            .rounded(px(9.))
            .bg(rgb(PANEL))
            .when_some(image, |s, pic| {
                let id = pic.id.0;
                s.child(
                    img(pic)
                        .id(("thumb", id))
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
            })
            .when(failed, |s| {
                s.child(icon(
                    if kind == Kind::Video { "film" } else { "image" },
                    28.,
                    MUTE,
                ))
            })
            .when(kind != Kind::Image, |s| {
                s.child(
                    row()
                        .absolute()
                        .left(px(8.))
                        .bottom(px(8.))
                        .h(px(21.))
                        .px(px(7.))
                        .gap(px(3.))
                        .rounded(px(6.))
                        .bg(rgba(0x0b0c0fcf))
                        .text_color(rgb(INK))
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .when(kind == Kind::Video, |s| s.child(icon("play", 10., INK)))
                        .child(file.extension()),
                )
            })
            .when(selected || liked, |s| {
                s.child(
                    row()
                        .absolute()
                        .top(px(7.))
                        .right(px(7.))
                        .justify_center()
                        .size(px(27.))
                        .bg(rgba(0x101215be))
                        .rounded_full()
                        .id("heart")
                        .role(Role::Button)
                        .aria_label(if liked {
                            "Убрать из избранного"
                        } else {
                            "В избранное"
                        })
                        .hover(|s| s.bg(rgb(OVER)))
                        .child(icon(
                            if liked { "liked" } else { "heart" },
                            15.,
                            if liked { LIME } else { INK },
                        ))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.favorite(pos, w, cx)
                        })),
                )
            })
            .when(selected, |s| {
                s.child(
                    row()
                        .absolute()
                        .bottom(px(7.))
                        .right(px(7.))
                        .justify_center()
                        .size(px(27.))
                        .bg(rgba(0x101215be))
                        .rounded(px(7.))
                        .id("expand")
                        .role(Role::Button)
                        .aria_label("Открыть превью")
                        .hover(|s| s.bg(rgb(OVER)))
                        .child(icon("expand", 15., INK))
                        .on_click(cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.catalog.cursor = pos;
                            this.set_screen(Screen::Preview, w, cx)
                        })),
                )
            });
        column()
            .id(file.key.path.clone())
            .role(Role::Button)
            .aria_selected(selected)
            .aria_label(format!("Скопировать файл {title}"))
            .cursor_pointer()
            .flex_1()
            .min_w_0()
            .gap(px(5.))
            .child(
                div()
                    .w_full()
                    .h(px(thumb))
                    .p(px(2.))
                    .border_2()
                    .rounded(px(13.))
                    .border_color(rgb(edge))
                    .child(media),
            )
            .child(
                div()
                    .px(px(5.))
                    .w_full()
                    .truncate()
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .font_weight(if selected {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(rgb(if selected { LIME } else { 0xd4d8dd }))
                    .child(title),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, w, cx| {
                if this.pointer != Some(e.position) {
                    this.pointer = Some(e.position);
                    if this.catalog.cursor != pos {
                        this.catalog.cursor = pos;
                        this.present(w);
                        cx.notify();
                    }
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.copy(pos, window, cx)))
    }

    fn grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let width = f32::from(window.viewport_size().width);
        let height = f32::from(window.viewport_size().height);
        let columns = (((width - 30.) / 208.).floor() as usize).clamp(3, 10);
        let viewport = (width as u32, height as u32);
        if self.viewport != viewport {
            self.viewport = viewport;
            self.cols = columns;
            self.reveal();
        }
        let ideal = (((width - 30.) / columns as f32 - 8.) * 0.59)
            .round()
            .clamp(101., 165.);
        let available = (height - 174.).max(1.);
        let rows_in_view = (available / (ideal + 39.)).round().max(1.);
        let thumb = (available / rows_in_view - 39.)
            .floor()
            .clamp(ideal * 0.85, ideal * 1.12);
        let rows = self.catalog.len().div_ceil(columns);
        let pitch = thumb + 39.;
        let scroll = self.scroll.0.borrow();
        let offset = (-f32::from(scroll.base_handle.offset().y)).max(0.);
        let pending = scroll.deferred_scroll_to_item.is_some();
        drop(scroll);
        if !pending {
            let target = visible_cursor(
                self.catalog.cursor,
                self.catalog.len(),
                columns,
                offset,
                available,
                pitch,
            );
            if target != self.catalog.cursor {
                self.catalog.cursor = target;
                self.present(window);
            }
        }
        self.previews
            .set_capacity(columns * ((available / pitch).ceil() as usize + 3));
        let list = uniform_list(
            "media",
            rows,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|index| {
                        let mut line = row().w_full().items_start().h(px(pitch)).gap(px(9.));
                        for col in 0..columns {
                            let pos = index * columns + col;
                            line = if pos < this.catalog.len() {
                                line.child(this.tile(pos, thumb, cx))
                            } else {
                                line.child(div().flex_1().min_w_0())
                            };
                        }
                        line
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        column().flex_1().min_h_0().px(px(18.)).child(list)
    }

    fn preview(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(file) = self.catalog.selected() else {
            return self.empty(cx);
        };
        let liked = self.settings.favorites.contains(file.key.path.as_ref());
        let (pic, failed) = self.previews.picture(file, PreviewSize::Large);
        let empty = pic.is_none();
        let info = format!("{}   {}", file.extension(), file.size_label());
        column()
            .flex_1()
            .min_h_0()
            .px(px(21.))
            .pb(px(13.))
            .gap(px(10.))
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap(px(10.))
                    .child(
                        icon_button("prev", "Предыдущий", "back")
                            .on_click(cx.listener(|this, _, w, cx| this.navigate(-1, w, cx))),
                    )
                    .child(
                        row()
                            .flex_1()
                            .h_full()
                            .min_w_0()
                            .justify_center()
                            .bg(rgb(0x0c0d0f))
                            .rounded(px(12.))
                            .overflow_hidden()
                            .when_some(pic, |s, pic| {
                                let id = pic.id.0;
                                s.child(
                                    img(pic)
                                        .id(("detail", id))
                                        .size_full()
                                        .object_fit(ObjectFit::Contain),
                                )
                            })
                            .when(empty, |s| {
                                s.child(if failed {
                                    "Превью недоступно для этого файла"
                                } else {
                                    "Открываем превью…"
                                })
                            }),
                    )
                    .child(
                        icon_button("next", "Следующий", "next")
                            .on_click(cx.listener(|this, _, w, cx| this.navigate(1, w, cx))),
                    ),
            )
            .child(
                row()
                    .gap(px(12.))
                    .child(icon_button("back", "К галерее", "back").on_click(
                        cx.listener(|this, _, w, cx| this.set_screen(Screen::Gallery, w, cx)),
                    ))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(file.title.clone()),
                            )
                            .child(div().text_size(px(12.)).text_color(rgb(SUB)).child(info)),
                    )
                    .child(
                        icon_button(
                            "favorite",
                            "Избранное",
                            if liked { "liked" } else { "heart" },
                        )
                        .on_click(
                            cx.listener(|this, _, w, cx| this.favorite(this.catalog.cursor, w, cx)),
                        ),
                    )
                    .child(
                        primary("copy", "Скопировать файл")
                            .child(icon("copy", 16., DARK))
                            .child("Скопировать файл")
                            .on_click(
                                cx.listener(|this, _, w, cx| this.copy(this.catalog.cursor, w, cx)),
                            ),
                    ),
            )
    }

    fn sources(&self, cx: &mut Context<Self>) -> Div {
        let list = uniform_list(
            "folders",
            self.settings.roots.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|pos| {
                        let root = this.settings.roots.get(pos)?;
                        Some(
                            row()
                                .id(std::sync::Arc::<std::path::Path>::from(root.as_path()))
                                .w_full()
                                .h(px(55.))
                                .gap(px(12.))
                                .border_b_1()
                                .border_color(rgb(LINE))
                                .child(icon("folder", 19., SUB))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .child(root.to_string_lossy().to_string()),
                                )
                                .child(
                                    icon_button("remove", "Убрать из галереи", "close").on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            this.settings.roots.remove(pos);
                                            this.save();
                                            this.refresh();
                                            cx.notify();
                                        }),
                                    ),
                                ),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.roots_scroll)
        .size_full();
        let toolbar =
            row()
                .gap(px(10.))
                .child(icon_button("return", "К галерее", "back").on_click(
                    cx.listener(|this, _, w, cx| this.set_screen(Screen::Gallery, w, cx)),
                ))
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(21.))
                        .child("Папки и файлы"),
                )
                .child(
                    icon_button("refresh", "Обновить список", "refresh").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.notice = None;
                            this.refresh();
                            cx.notify();
                        },
                    )),
                )
                .child(
                    primary("add-source", "Добавить папку")
                        .child(icon("add", 17., DARK))
                        .child("Добавить папку")
                        .on_click(cx.listener(|this, _, w, cx| this.choose(w, cx))),
                );
        let exit = row()
            .id("exit")
            .role(Role::Button)
            .aria_label("Выйти из приложения")
            .cursor_pointer()
            .rounded(px(7.))
            .px(px(8.))
            .h(px(32.))
            .gap(px(8.))
            .hover(|s| s.bg(rgb(OVER)))
            .child(icon("quit", 16., SUB))
            .child("Выйти из приложения")
            .on_click(cx.listener(|_, _, _, cx| cx.quit()));
        column()
            .flex_1()
            .min_h_0()
            .px(px(26.))
            .gap(px(15.))
            .pb(px(17.))
            .child(toolbar)
            .child(
                div().text_color(rgb(SUB)).child(
                    "Перетащите сюда папки или файлы. Крестик убирает их только из галереи.",
                ),
            )
            .child(column().flex_1().min_h_0().child(list))
            .child(
                row()
                    .gap(px(8.))
                    .text_color(rgb(SUB))
                    .text_size(px(13.))
                    .child(keycap("Alt V"))
                    .child("Показать или скрыть окно")
                    .child(div().flex_1())
                    .child(exit),
            )
    }

    fn footer(&self) -> Div {
        let total = self.catalog.len();
        let warning = if !self.settings_ok {
            Some("Настройки повреждены, изменения не сохраняются")
        } else if !self.desktop.shortcut {
            Some("Alt+V занят другим приложением")
        } else if !self.desktop.tray {
            Some("Значок в трее недоступен")
        } else if self.unavailable > 0 && self.notice.is_none() {
            Some("Часть файлов недоступна. Проверьте подключение диска и нажмите F5")
        } else {
            self.notice.as_deref()
        };
        let line = row()
            .flex_shrink_0()
            .h(px(49.))
            .px(px(22.))
            .gap(px(7.))
            .border_t_1()
            .border_color(rgb(LINE))
            .text_color(rgb(SUB))
            .text_size(px(12.));
        if let Some(message) = warning {
            return line
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_color(rgb(WARN))
                        .child(message.to_owned()),
                )
                .child(keycap("Esc"))
                .child(if self.screen == Screen::Gallery {
                    "Скрыть"
                } else {
                    "Назад"
                });
        }
        if self.screen == Screen::Sources {
            return line
                .child(keycap("Esc"))
                .child("К галерее")
                .child(div().flex_1())
                .child(keycap("F5"))
                .child("Обновить");
        }
        if total == 0 {
            return line
                .child(keycap("Alt V"))
                .child("Галерея")
                .child(div().flex_1())
                .child(keycap("Ctrl O"))
                .child("Добавить папку")
                .child(div().w(px(10.)))
                .child(keycap("Esc"))
                .child("Скрыть");
        }
        line.child(
            div()
                .text_color(rgb(INK))
                .font_weight(FontWeight::MEDIUM)
                .child(format!("{} / {}", self.catalog.cursor + 1, total)),
        )
        .child(div().flex_1())
        .child(keycap("← →"))
        .child("Выбор")
        .child(div().w(px(8.)))
        .child(keycap(if self.screen == Screen::Preview {
            "Esc"
        } else if self.editing && !self.query.is_empty() {
            "Ctrl Space"
        } else {
            "Space"
        }))
        .child(if self.screen == Screen::Preview {
            "Назад"
        } else {
            "Превью"
        })
        .child(div().w(px(8.)))
        .child(keycap("Enter"))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(LIME))
                .child("Скопировать файл"),
        )
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut layout = column()
            .id("gallery")
            .track_focus(&self.focus)
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .font_family("Segoe UI")
            .text_size(px(14.))
            .overflow_hidden()
            .on_key_down(cx.listener(Self::key))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, w, cx| {
                this.add(paths.paths().to_vec());
                this.focus.focus(w, cx);
                cx.notify();
            }))
            .child(self.header(cx));
        match self.screen {
            Screen::Sources => layout = layout.child(self.sources(cx)),
            Screen::Preview => layout = layout.child(self.preview(cx)),
            Screen::Gallery => {
                if !self.settings.roots.is_empty() {
                    layout = layout.child(self.tabs(cx));
                }
                let body = if self.catalog.len() == 0 {
                    self.empty(cx)
                } else {
                    self.grid(window, cx)
                };
                layout = layout.child(body);
            }
        }
        layout.child(self.footer())
    }
}

#[cfg(test)]
mod tests {
    use super::visible_cursor;
    #[test]
    fn wheel_stays_in_column_and_allows_incomplete_rows() {
        assert_eq!(visible_cursor(2, 1000, 4, 600., 300., 100.), 26);
        assert_eq!(visible_cursor(38, 1000, 4, 600., 300., 100.), 34);
        assert_eq!(visible_cursor(3, 10, 4, 200., 100., 100.), 9);
        assert_eq!(visible_cursor(15, 16, 4, 131., 357., 132.), 15);
    }

    #[test]
    fn selection_survives_column_and_viewport_changes() {
        for cols in 3..=10 {
            let target = 1843;
            let row = target / cols;
            for pitch in [140., 166., 204.] {
                let offset = (row - 1) as f32 * pitch;
                let height = 3. * pitch;
                assert_eq!(
                    visible_cursor(target, 2412, cols, offset, height, pitch),
                    target
                );
                let moved = visible_cursor(target, 2412, cols, offset + 5. * pitch, height, pitch);
                assert_eq!(moved % cols, target % cols);
                assert_eq!(moved / cols, row + 4);
            }
        }
    }
}

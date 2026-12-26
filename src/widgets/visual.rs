use gpui::{
    Div, FontWeight, Image, ImageFormat, Img, Role, Stateful, Svg, div, img, prelude::*, px, rgb,
    svg,
};
use std::sync::{Arc, LazyLock};

pub const BG: u32 = 0x121417;
pub const PANEL: u32 = 0x1c1f23;
pub const OVER: u32 = 0x292d32;
pub const LINE: u32 = 0x2d3035;
pub const INK: u32 = 0xf2f4f6;
pub const SUB: u32 = 0xa2a8b2;
pub const MUTE: u32 = 0x898f9a;
pub const LIME: u32 = 0xc3f56a;
pub const DARK: u32 = 0x17220c;
pub const WARN: u32 = 0xffb587;

pub fn brand() -> Img {
    static MARK: LazyLock<Arc<Image>> = LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!(concat!(env!("OUT_DIR"), "/mark.png")).to_vec(),
        ))
    });
    img(MARK.clone()).size(px(32.)).flex_shrink_0()
}

pub fn illustration() -> Img {
    static ART: LazyLock<Arc<Image>> = LazyLock::new(|| {
        Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!(concat!(env!("OUT_DIR"), "/empty.png")).to_vec(),
        ))
    });
    img(ART.clone()).w(px(228.)).h(px(134.)).flex_shrink_0()
}

pub fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub fn column() -> Div {
    div().flex().flex_col()
}

pub fn keycap(text: &'static str) -> Div {
    row()
        .justify_center()
        .min_w(px(22.))
        .h(px(21.))
        .px(px(6.))
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(0x383c43))
        .rounded(px(5.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(0xd8dbe0))
        .text_size(px(11.))
        .child(text)
}

pub fn primary(id: &'static str, text: &'static str) -> Stateful<Div> {
    row()
        .id(id)
        .role(Role::Button)
        .aria_label(text)
        .cursor_pointer()
        .gap(px(8.))
        .h(px(38.))
        .px(px(16.))
        .rounded(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .bg(rgb(LIME))
        .hover(|s| s.bg(rgb(0xd3ff89)))
        .text_color(rgb(DARK))
        .text_size(px(14.))
}

pub fn icon_button(id: &'static str, label: &'static str, shape: &'static str) -> Stateful<Div> {
    row()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .cursor_pointer()
        .justify_center()
        .size(px(34.))
        .flex_shrink_0()
        .rounded(px(9.))
        .hover(|s| s.bg(rgb(OVER)))
        .child(icon(shape, 18., SUB))
}

pub fn icon(shape: &str, size: f32, color: u32) -> Svg {
    let path = match shape {
        "search" => r#"<circle cx="10.5" cy="10.5" r="7"/><path d="m16 16 5 5"/>"#,
        "close" => r#"<path d="M5 5l14 14M19 5 5 19"/>"#,
        "folder" => {
            r#"<path d="M3 7V5a2 2 0 0 1 2-2h5l3 3h6a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Zm0 2h18"/>"#
        }
        "add" => {
            r#"<path d="M3 8V6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8Zm9 2v7m-3.5-3.5h7"/>"#
        }
        "sort" => r#"<path d="M4 5h11M4 11h8M4 17h5M18 9v11m-3-3 3 3 3-3"/>"#,
        "back" => r#"<path d="m14 6-6 6 6 6"/>"#,
        "next" => r#"<path d="m10 6 6 6-6 6"/>"#,
        "expand" => r#"<path d="M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5"/>"#,
        "heart" => {
            r#"<path d="M20.5 5.7a5.3 5.3 0 0 0-7.5 0l-1 1-1-1a5.3 5.3 0 0 0-7.5 7.5l8.5 8 8.5-8a5.3 5.3 0 0 0 0-7.5Z"/>"#
        }
        "liked" => {
            r#"<path fill="black" d="M20.5 5.7a5.3 5.3 0 0 0-7.5 0l-1 1-1-1a5.3 5.3 0 0 0-7.5 7.5l8.5 8 8.5-8a5.3 5.3 0 0 0 0-7.5Z"/>"#
        }
        "copy" => {
            r#"<rect x="8" y="8" width="12" height="13" rx="2"/><path d="M16 5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2"/>"#
        }
        "play" => r#"<path d="M6 4v16l13-8Z" fill="black"/>"#,
        "film" => r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="m10 9 5 3-5 3Z"/>"#,
        "image" => {
            r#"<rect x="3" y="3" width="18" height="18" rx="3"/><path d="m3 17 6-6 8 9m-3-4 3-3 4 4"/><circle cx="15" cy="8" r="1"/>"#
        }
        "grid" => {
            r#"<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>"#
        }
        "refresh" => r#"<path d="M20 5v6h-6m6 0a8 8 0 1 0-2 7"/>"#,
        "quit" => r#"<path d="M12 2v9m-6-5a9 9 0 1 0 12 0"/>"#,
        "enter" => r#"<path d="M20 5v7a2 2 0 0 1-2 2H4m5-5-5 5 5 5"/>"#,
        _ => "",
    };
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"#
    );
    svg()
        .data(data.as_bytes())
        .size(px(size))
        .text_color(rgb(color))
        .flex_shrink_0()
}

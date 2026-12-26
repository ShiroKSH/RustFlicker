use crate::pages::Gallery;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use std::path::PathBuf;

pub fn run() {
    let mut portable = false;
    let mut folders = Vec::new();
    for arg in std::env::args_os().skip(1) {
        if arg == "--portable" {
            portable = true;
        } else {
            folders.push(PathBuf::from(arg));
        }
    }
    let dir = if portable {
        std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("RustFlicker-data")
    } else {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("RustFlicker")
    };
    gpui_platform::application().run(move |cx: &mut App| {
        let mut size = size(px(964.), px(670.));
        if let Some(display) = cx.primary_display() {
            let screen = display.bounds().size;
            size.width = size.width.min(screen.width - px(36.));
            size.height = size.height.min(screen.height - px(76.));
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
            titlebar: Some(TitlebarOptions {
                title: Some("RustFlicker".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_min_size: Some(gpui::size(px(660.), px(466.))),
            app_id: Some("ShiroKSH.RustFlicker".into()),
            icon: Some(std::sync::Arc::new(
                image::load_from_memory(include_bytes!(concat!(env!("OUT_DIR"), "/mark.png")))
                    .unwrap()
                    .to_rgba8(),
            )),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| Gallery::new(dir.join("library.json"), folders, window, cx))
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

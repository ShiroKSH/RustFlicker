use resvg::{tiny_skia, usvg};
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/mark.svg");
    println!("cargo:rerun-if-changed=assets/empty.svg");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let art = usvg::Tree::from_data(
        include_bytes!("assets/empty.svg"),
        &usvg::Options::default(),
    )
    .unwrap();
    let mut scene = tiny_skia::Pixmap::new(456, 268).unwrap();
    resvg::render(&art, tiny_skia::Transform::identity(), &mut scene.as_mut());
    scene.save_png(out.join("empty.png")).unwrap();
    let logo = usvg::Tree::from_data(include_bytes!("assets/mark.svg"), &usvg::Options::default())
        .unwrap();
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut icon = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut pixels = vec![];
    for size in sizes {
        let mut canvas = tiny_skia::Pixmap::new(size, size).unwrap();
        let k = size as f32 / logo.size().width();
        resvg::render(
            &logo,
            tiny_skia::Transform::from_scale(k, k),
            &mut canvas.as_mut(),
        );
        let png = canvas.encode_png().unwrap();
        if size == 128 {
            fs::write(out.join("mark.png"), &png).unwrap();
        }
        icon.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        icon.extend((png.len() as u32).to_le_bytes());
        icon.extend(((6 + sizes.len() * 16 + pixels.len()) as u32).to_le_bytes());
        pixels.extend(png);
    }
    icon.extend(pixels);
    let path = out.join("app.ico");
    fs::write(&path, icon).unwrap();
    winresource::WindowsResource::new()
        .set_icon(path.to_str().unwrap())
        .set("ProductName", "RustFlicker")
        .set("FileDescription", "RustFlicker")
        .set("CompanyName", "ShiroKSH")
        .set("LegalCopyright", "Copyright (c) 2026 ShiroKSH")
        .set("OriginalFilename", "RustFlicker.exe")
        .compile()
        .unwrap();
}

//! Qelvo — Minecraft Java Edition launcher entry point.

// Release GUI builds on Windows must not allocate a console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod color_picker;
mod components;
mod forms;
mod i18n;
mod log_window;
mod nav;
mod pages;
mod runtime;
mod shell;
mod state;
mod theme;
mod ui;

rust_i18n::i18n!("../../locales", fallback = "en");

use app::{AppView, TITLE_BAR_HEIGHT};
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::icons::Assets;
use gpui_kit_material::prelude::*;

fn embedded_gzip_font(gz: &'static [u8]) -> std::borrow::Cow<'static, [u8]> {
    use std::io::Read;

    let mut font = Vec::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_end(&mut font)
        .expect("embedded Google Sans font must be valid gzip data");
    std::borrow::Cow::Owned(font)
}

fn main() {
    // The local gpui-material-symbols patch embeds only the subsetted Rounded
    // variable font used by the UI, keeping vector icon quality without
    // shipping the full ~15 MB upstream font.
    gpui_kit::application()
        .with_assets(Assets::new())
        .run(|cx| {
            // Google Sans (UI requirement): 400/500/700 static weights.
            // Embedded bytes are gzip-compressed losslessly to reduce artifact
            // size; they are decompressed before registration.
            // CJK falls back to system Noto Sans CJK.
            cx.text_system()
                .add_fonts(vec![
                    embedded_gzip_font(include_bytes!(
                        "../assets/fonts/google-sans/GoogleSans-Regular.ttf.gz"
                    )),
                    embedded_gzip_font(include_bytes!(
                        "../assets/fonts/google-sans/GoogleSans-Medium.ttf.gz"
                    )),
                    embedded_gzip_font(include_bytes!(
                        "../assets/fonts/google-sans/GoogleSans-Bold.ttf.gz"
                    )),
                ])
                .expect("register embedded Google Sans static weights");
            gpui_kit::init(cx);
            gpui_kit_material::init(cx);
            let options = title_bar_window_options(
                t!("app.name"),
                TITLE_BAR_HEIGHT,
                size(px(1120.), px(760.)),
                cx,
            );
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| AppView::new(window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}

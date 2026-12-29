//! Qelvo — Minecraft Java Edition launcher entry point.

mod app;
mod forms;
mod i18n;
mod nav;
mod pages;
mod runtime;
mod shell;
mod state;
mod theme;
mod ui;

use app::{AppView, TITLE_BAR_HEIGHT};
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::icons::{Asset, Assets, Style};
use gpui_kit_material::prelude::*;

fn main() {
    // Only the Rounded Material Symbols font is embedded (the UI uses the
    // Rounded style everywhere). Shipping all four font variants would push the
    // release binary past the 50MB budget; disallow falling back silently if
    // the embedded font cannot be registered.
    Asset::Font(Style::Rounded)
        .provide(gpui_material_symbols_rounded::BYTES.to_vec())
        .expect("register embedded rounded Material Symbols font");
    gpui_kit::application()
        .with_assets(Assets::new())
        .run(|cx| {
            gpui_kit::init(cx);
            gpui_kit_material::init(cx);
            let options = title_bar_window_options(
                i18n::APP_NAME,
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

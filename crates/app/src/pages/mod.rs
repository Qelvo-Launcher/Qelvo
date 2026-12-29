//! Page modules: one module per top-level page, plus shared layout helpers.

mod accounts;
mod download;
mod home;
mod instances;
pub(crate) mod manage;
mod manage_content;
mod multiplayer;
mod overlays;
mod settings;
mod settings_game;
mod tasks;
mod worlds;

use crate::app::AppView;
use crate::ui;
use gpui_base::input::InputState;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;

/// A vertically scrolling page body with a stable scroll handle so navigation
/// back to the page restores the previous position.
pub fn scroll_page(id: &'static str, handle: ScrollHandle, child: impl IntoElement) -> AnyElement {
    div()
        .id(id)
        .size_full()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&handle)
        .child(child)
        .into_any_element()
}

/// Standard padded page column, capped at a comfortable reading width.
pub fn page_column(
    cx: &mut Context<AppView>,
    full_width: bool,
    child: impl IntoElement,
) -> AnyElement {
    let inner = div()
        .flex()
        .flex_col()
        .gap(rem(16.))
        .w_full()
        .when(!full_width, |d| d.max_w(px(840.)))
        .child(child);
    let outer = div()
        .size_full()
        .min_h_0()
        .flex()
        .justify_center()
        .p(rem(24.))
        .child(inner);
    let _ = cx;
    outer.into_any_element()
}

pub fn card_column(id: impl Into<ElementId>, child: impl IntoElement) -> MaterialCard {
    ui::card(id).p(rem(16.)).child(child)
}

pub fn setting_row(
    title: impl Into<SharedString>,
    description: Option<&str>,
    control: impl IntoElement,
) -> Div {
    let mut text = div()
        .flex()
        .flex_col()
        .gap(rem(2.))
        .flex_1()
        .min_w_0()
        .child(
            div()
                .text_size(rem(14.))
                .line_height(rem(20.))
                .text_color(color(ColorRole::ON_SURFACE))
                .child(title.into()),
        );
    if let Some(desc) = description {
        text = text.child(
            div()
                .text_size(rem(12.))
                .line_height(rem(16.))
                .text_color(color(ColorRole::ON_SURFACE_VARIANT))
                .child(desc.to_string()),
        );
    }
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(rem(16.))
        .py(rem(8.))
        .child(text)
        .child(div().flex_shrink_0().child(control))
}

pub fn text_field(
    id: &'static str,
    state: &Entity<InputState>,
    label: impl Into<SharedString>,
) -> TextField {
    // Material TextField defaults to a fixed 210dp width and flex-shrink 0;
    // fill the wrapper instead so flex_1 / explicit widths in pages control layout.
    TextField::new(id, state)
        .label(label)
        .outlined()
        .density(TextFieldDensity::Compact)
        .w_full()
}

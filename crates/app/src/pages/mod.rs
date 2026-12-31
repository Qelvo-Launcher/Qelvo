//! Page modules: one module per top-level page, plus shared layout helpers.

mod accounts;
mod download;
mod gallery;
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
use crate::theme::*;
use crate::ui;
use gpui_base::input::InputState;
use gpui_kit::component::input::Input;
use gpui_kit::component::{Sizable as _, Size};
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
        .gap(rem(CARD_GAP))
        .w_full()
        .when(!full_width, |d| d.max_w(px(CONTENT_MAX_WIDTH)))
        .child(child);
    let outer = div()
        .size_full()
        .min_h_0()
        .flex()
        .justify_center()
        .p(rem(PAGE_PADDING))
        .child(inner);
    let _ = cx;
    outer.into_any_element()
}

/// Compact Material 3 Expressive text field: a tonal, rounded field whose
/// height (36dp) is sized to the body type scale instead of the 48dp/56dp
/// Material defaults. The label acts as an inline placeholder when empty.
#[derive(gpui_kit::gpui::IntoElement)]
pub struct CompactTextField {
    id: ElementId,
    state: Entity<InputState>,
    label: SharedString,
}

impl RenderOnce for CompactTextField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let empty = self.state.read(cx).value().is_empty();
        let focus = self.state.read(cx).focus_handle(cx);
        let focused = focus.is_focused(window);
        let border = if focused {
            color(ColorRole::PRIMARY)
        } else {
            color(ColorRole::OUTLINE_VARIANT)
        };
        let bg = if focused {
            ColorRole::SURFACE_CONTAINER_HIGH
        } else {
            ColorRole::SURFACE_CONTAINER_LOW
        };
        let label = self.label.clone();
        div()
            .id(self.id)
            .relative()
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .h(px(36.))
            .px(px(12.))
            .rounded(px(12.))
            .bg(color(bg))
            .border_2()
            .border_color(border)
            .cursor_text()
            .hover(|d| d.bg(color(ColorRole::SURFACE_CONTAINER_HIGH)))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                focus.focus(window, cx);
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .w_full()
                    .min_w_0()
                    .h(px(20.))
                    .when(empty, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .right_0()
                                .h(px(20.))
                                .flex()
                                .items_center()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(ui::styled(
                                    BODY_LARGE,
                                    ColorRole::ON_SURFACE_VARIANT,
                                    label,
                                )),
                        )
                    })
                    .child(
                        div().relative().w_full().min_w_0().child(
                            Input::new(&self.state)
                                .appearance(false)
                                .with_size(Size::XSmall)
                                .p_0()
                                .w_full()
                                .h(px(20.))
                                .text_size(rem(BODY_LARGE.size))
                                .line_height(rem(BODY_LARGE.line_height))
                                .text_color(color(ColorRole::ON_SURFACE)),
                        ),
                    ),
            )
    }
}

pub fn text_field(
    id: &'static str,
    state: &Entity<InputState>,
    label: impl Into<SharedString>,
) -> CompactTextField {
    CompactTextField {
        id: ElementId::Name(id.into()),
        state: state.clone(),
        label: label.into(),
    }
}

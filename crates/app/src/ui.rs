//! Shared layout helpers built on gpui-kit-material tokens and components.

use gpui_kit::gpui::{prelude::*, *};
use gpui_kit_material::prelude::*;

pub fn page_header(title: impl Into<SharedString>, subtitle: Option<&str>) -> Div {
    let mut header = div().flex().flex_col().gap(rem(4.)).child(
        div()
            .text_size(rem(24.))
            .line_height(rem(32.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(color(ColorRole::ON_SURFACE))
            .child(title.into()),
    );
    if let Some(sub) = subtitle {
        header = header.child(
            div()
                .text_size(rem(14.))
                .line_height(rem(20.))
                .text_color(color(ColorRole::ON_SURFACE_VARIANT))
                .child(sub.to_string()),
        );
    }
    header
}

pub fn card(id: impl Into<ElementId>) -> MaterialCard {
    MaterialCard::new(id, CardVariant::Filled)
}

pub fn label(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(rem(14.))
        .line_height(rem(20.))
        .text_color(color(ColorRole::ON_SURFACE))
        .child(text.into())
}

pub fn secondary(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(rem(13.))
        .line_height(rem(18.))
        .text_color(color(ColorRole::ON_SURFACE_VARIANT))
        .child(text.into())
}

pub fn section_title(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(rem(13.))
        .line_height(rem(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(ColorRole::ON_SURFACE_VARIANT))
        .px(rem(8.))
        .py(rem(6.))
        .child(text.into())
}

pub fn error_box(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Div {
    notice_banner(id, NoticeKind::Danger, message)
}

pub fn success_box(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Div {
    notice_banner(id, NoticeKind::Info, message)
}

pub fn info_box(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Div {
    notice_banner(id, NoticeKind::Info, message)
}

pub fn warning_box(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Div {
    notice_banner(id, NoticeKind::Warning, message)
}

pub fn empty_state(_id: impl Into<ElementId>, text: impl Into<SharedString>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(rem(8.))
        .p(rem(32.))
        .w_full()
        .rounded(RADIUS_CARD)
        .bg(color(ColorRole::SURFACE_CONTAINER_LOW))
        .text_color(color(ColorRole::ON_SURFACE_VARIANT))
        .text_size(rem(14.))
        .child(text.into())
        .into_any_element()
}

pub fn stat_row(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .justify_between()
        .items_center()
        .gap(rem(16.))
        .py(rem(4.))
        .child(
            div()
                .text_size(rem(13.))
                .text_color(color(ColorRole::ON_SURFACE_VARIANT))
                .child(label.into()),
        )
        .child(
            div()
                .text_size(rem(13.))
                .text_color(color(ColorRole::ON_SURFACE))
                .child(value.into()),
        )
}

pub fn divider() -> Div {
    div()
        .w_full()
        .h(px(1.))
        .bg(color(ColorRole::OUTLINE_VARIANT))
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

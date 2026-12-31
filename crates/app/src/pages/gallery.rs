//! Component gallery (UI_SPEC §4): every shared component and token in one
//! place, reachable with `QELVO_UI_GALLERY=1`. Static specimens only — the
//! controls demonstrate appearance and states, they change no settings.

use crate::app::{AppView, symbol};
use crate::components::{ItemRow, SegmentTile, section_group, section_rows};
use crate::pages::text_field;
use crate::t;
use crate::theme::*;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;

fn specimen(title: impl Into<SharedString>, child: impl IntoElement) -> Div {
    let title: SharedString = title.into();
    section_group(
        title.clone(),
        vec![SegmentTile::new(
            ElementId::Name(format!("gallery-{title}").into()),
            child,
        )],
    )
}

impl AppView {
    pub fn render_gallery(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div().flex().flex_col().gap(rem(GROUP_GAP)).w_full();

        // Typography scale (§1).
        let type_rows = [
            (
                DISPLAY_SMALL,
                t!("gallery.display_small_36_44_current_instance"),
            ),
            (
                HEADLINE_SMALL,
                t!("gallery.headline_small_24_32_page_title"),
            ),
            (TITLE_LARGE, t!("gallery.title_large_22_28_title_bar")),
            (TITLE_MEDIUM, t!("gallery.title_medium_16_24_card_title")),
            (TITLE_SMALL, t!("gallery.title_small_14_20_section_title")),
            (BODY_LARGE, t!("gallery.body_large_16_24_list_primary")),
            (BODY_MEDIUM, t!("gallery.body_medium_14_20_body_text")),
            (BODY_SMALL, t!("gallery.body_small_12_16_supporting_text")),
            (LABEL_LARGE, t!("gallery.label_large_14_20_buttons_and")),
            (LABEL_MEDIUM, t!("gallery.label_medium_12_16_icon_rail")),
        ];
        let mut type_col = div().flex().flex_col().gap(rem(SP4));
        for (role, caption) in type_rows {
            type_col = type_col.child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(rem(SP16))
                    .flex_wrap()
                    .child(ui::styled(
                        role,
                        ColorRole::ON_SURFACE,
                        t!("gallery.qelvo_sample_text_500"),
                    ))
                    .child(ui::styled(
                        BODY_SMALL,
                        ColorRole::ON_SURFACE_VARIANT,
                        caption,
                    )),
            );
        }
        column = column.child(specimen(t!("gallery.type_scale"), type_col));

        // Buttons (§4): filled / tonal / outlined / text, disabled, launch.
        let buttons = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(rem(SP12))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(SP8))
                    .flex_wrap()
                    .child(
                        MaterialButton::new("gallery-btn-filled")
                            .variant(ButtonVariant::Filled)
                            .button_size(ButtonSize::Small)
                            .icon(symbol("add"))
                            .child(t!("gallery.button_filled"))
                            .on_click(cx.listener(|_this, _: &ClickEvent, _, _| {})),
                    )
                    .child(
                        MaterialButton::new("gallery-btn-tonal")
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .icon(symbol("add"))
                            .child(t!("gallery.button_tonal"))
                            .on_click(cx.listener(|_this, _: &ClickEvent, _, _| {})),
                    )
                    .child(
                        MaterialButton::new("gallery-btn-outlined")
                            .variant(ButtonVariant::Outlined)
                            .button_size(ButtonSize::Small)
                            .child(t!("gallery.button_outlined"))
                            .on_click(cx.listener(|_this, _: &ClickEvent, _, _| {})),
                    )
                    .child(
                        MaterialButton::new("gallery-btn-text")
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .child(t!("gallery.button_text"))
                            .on_click(cx.listener(|_this, _: &ClickEvent, _, _| {})),
                    )
                    .child(
                        MaterialButton::new("gallery-btn-disabled")
                            .variant(ButtonVariant::Filled)
                            .button_size(ButtonSize::Small)
                            .disabled(true)
                            .child(t!("gallery.button_disabled")),
                    ),
            )
            .child(
                div().min_w(px(200.)).child(
                    MaterialButton::new("gallery-btn-launch")
                        .variant(ButtonVariant::Filled)
                        .button_size(ButtonSize::Medium)
                        .icon(symbol("play_arrow"))
                        .child(t!("gallery.launch_button_height_56"))
                        .on_click(cx.listener(|_this, _: &ClickEvent, _, _| {})),
                ),
            );
        column = column.child(specimen(t!("gallery.button"), buttons));

        // Icon buttons with tooltips (§4).
        let icon_buttons = div()
            .flex()
            .items_center()
            .gap(rem(SP8))
            .flex_wrap()
            .child(
                IconButton::new("gallery-icon-1", symbol("refresh"), t!("common.refresh"))
                    .on_click(cx.listener(|_this, _: &ClickEvent, _, _| {})),
            )
            .child(
                IconButton::new(
                    "gallery-icon-2",
                    symbol("more_vert"),
                    t!("gallery.more_actions"),
                )
                .on_click(cx.listener(|_this, _: &ClickEvent, _, _| {})),
            )
            .child(
                IconButton::new("gallery-icon-3", symbol("delete"), t!("common.delete"))
                    .variant(IconButtonVariant::Standard)
                    .toggle(true)
                    .selected(true)
                    .selected_icon(
                        symbol("delete")
                            .icon()
                            .filled(true)
                            .style(gpui_kit_material::icons::Style::Rounded),
                    )
                    .on_click(cx.listener(|_this, _: &ClickEvent, _, _| {})),
            );
        column = column.child(specimen(t!("gallery.icon_button"), icon_buttons));

        // Text field: label stands in at rest; never placeholder + label (§0).
        let fields = div()
            .flex()
            .flex_col()
            .gap(rem(SP12))
            .child(text_field(
                "gallery-field-empty",
                self.inputs.entity("settings_client_id"),
                t!("gallery.empty_field_label_is_the_placeholder"),
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(SP4))
                    .child(text_field(
                        "gallery-field-note",
                        self.inputs.entity("settings_export_logs"),
                        t!("settings.export_logs_ph"),
                    ))
                    .child(ui::secondary(t!("gallery.help_text_below_4_from_the"))),
            );
        column = column.child(specimen(t!("gallery.text_field"), fields));

        // Segmented button + chip + switch (§4).
        let selection = div()
            .flex()
            .flex_col()
            .gap(rem(SP12))
            .child(
                ConnectedButtonGroup::new("gallery-segmented", t!("gallery.segmented_selection"))
                    .segmented()
                    .options([
                        ("all", t!("common.all")),
                        ("release", t!("download.filter_release")),
                        ("snapshot", t!("download.filter_snapshot")),
                    ])
                    .selected("all")
                    .on_change(cx.listener(|_, _: &SharedString, _, _| {})),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(SP8))
                    .flex_wrap()
                    .child(FilterChip::new("gallery-chip-1", t!("gallery.filter")).selected(true))
                    .child(FilterChip::new("gallery-chip-2", t!("gallery.filter")).selected(false)),
            );
        column = column.child(section_group(
            t!("gallery.segments_chips_and_switches"),
            vec![
                SegmentTile::new("gallery-selection-tile", selection),
                ItemRow::new("gallery-switch-example", t!("gallery.switch_example"))
                    .supporting(t!("gallery.a_switch_takes_effect_immediately_when"))
                    .trailing(
                        MaterialSwitch::new("gallery-switch", t!("gallery.switch_example"))
                            .show_label(false)
                            .checked(true),
                    )
                    .into_tile(),
            ],
        ));

        // Setting row, banner, empty state, progress (§4).
        column = column.child(section_rows(
            t!("gallery.setting_row"),
            vec![
                ItemRow::new("gallery-setting-row", t!("gallery.setting_row_title"))
                    .supporting(t!("gallery.one_line_of_supporting_text_control"))
                    .trailing(ui::styled(
                        BODY_LARGE,
                        ColorRole::ON_SURFACE,
                        t!("gallery.control"),
                    )),
                ItemRow::new(
                    "gallery-setting-row-2",
                    t!("gallery.setting_row_without_description"),
                )
                .trailing(
                    MaterialSwitch::new(
                        "gallery-switch-2",
                        t!("gallery.setting_row_without_description"),
                    )
                    .show_label(false)
                    .checked(false),
                ),
            ],
        ));
        column = column.child(specimen(
            t!("gallery.banner"),
            ui::banner(
                "gallery-banner",
                NoticeKind::Info,
                t!("gallery.at_most_one_banner_per_page"),
            ),
        ));
        column = column.child(specimen(
            t!("gallery.empty_state"),
            ui::empty_state("gallery-empty", t!("gallery.no_content")),
        ));
        column = column.child(specimen(
            t!("gallery.progress"),
            div()
                .flex()
                .flex_col()
                .gap(rem(SP8))
                .child(linear_progress(
                    "gallery-progress",
                    t!("gallery.download_progress"),
                    Some(0.4),
                    px(4.),
                    false,
                    window,
                    cx,
                ))
                .child(ui::secondary(t!("gallery.linear_progress_height_4"))),
        ));

        // Color roles (§2): selected = secondary_container, primary sparingly.
        let swatches = [
            (ColorRole::PRIMARY, "primary".to_string()),
            (
                ColorRole::SECONDARY_CONTAINER,
                t!("gallery.secondary_container_selected"),
            ),
            (ColorRole::SURFACE, "surface".to_string()),
            (
                ColorRole::SURFACE_CONTAINER_LOW,
                t!("gallery.surface_container_low_rail_card"),
            ),
            (
                ColorRole::SURFACE_CONTAINER,
                "surface_container".to_string(),
            ),
            (ColorRole::ERROR, "error".to_string()),
        ];
        let mut swatch_row = div().flex().gap(rem(SP8)).flex_wrap();
        for (role, caption) in swatches {
            swatch_row = swatch_row.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(SP4))
                    .child(
                        div()
                            .w(px(72.))
                            .h(px(40.))
                            .rounded(px(RADIUS_CARD_PX))
                            .bg(color(role))
                            .border_1()
                            .border_color(color(ColorRole::OUTLINE_VARIANT)),
                    )
                    .child(ui::secondary(caption)),
            );
        }
        column = column.child(specimen(t!("gallery.color_roles"), swatch_row));

        let handle = self.scroll_handle("gallery");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(crate::pages::scroll_page("gallery", handle, content))
            .into_any_element()
    }
}

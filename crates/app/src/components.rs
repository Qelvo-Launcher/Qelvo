//! Unified Material 3 Expressive list components shared by settings, Java
//! management, instance lists, accounts and other list pages. Behaviour and
//! row anatomy follow HMCL's `ComponentList` / `Line*` rows (leading icon,
//! two-line headline + supporting text, trailing actions, whole-row click,
//! selected and disabled states) in the Material You visual language.

use crate::theme::*;
use crate::ui;
use gpui_kit::component::popover::Popover;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::icons::Icon;
use gpui_kit_material::motion::{self, MotionToken};
use gpui_kit_material::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type OpenToggle = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

const ITEM_OUTER_RADIUS: f32 = 16.;
const ITEM_INNER_RADIUS: f32 = 4.;
const ITEM_SELECTED_RADIUS: f32 = 12.;

/// One segment of a Material You segmented card group. Children can be an
/// `ItemRow` or any custom settings/list content.
pub struct SegmentTile {
    id: ElementId,
    child: AnyElement,
    selected: bool,
    disabled: bool,
    clickable: bool,
    on_click: Option<Click>,
    padding_x: f32,
    padding_y: f32,
}

impl SegmentTile {
    pub fn new(id: impl Into<ElementId>, child: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            child: child.into_any_element(),
            selected: false,
            disabled: false,
            clickable: false,
            on_click: None,
            padding_x: SP16,
            padding_y: SP12,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Remove the default segment padding (the child supplies its own).
    pub fn flush(mut self) -> Self {
        self.padding_x = 0.;
        self.padding_y = 0.;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.clickable = true;
        self.on_click = Some(Rc::new(f));
        self
    }
}

/// Render a segmented whole-card group: each tile sits on its own
/// `surface_container_low` segment with no gap, 16dp outer and 4dp inner
/// corners. Selected segments use `secondary_container` and a 12dp radius.
pub fn segmented_group(tiles: Vec<SegmentTile>) -> Div {
    let count = tiles.len();
    let mut group = div().flex().flex_col().gap(px(0.)).w_full();
    for (index, tile) in tiles.into_iter().enumerate() {
        let first = index == 0;
        let last = index + 1 >= count;
        let outer = px(ITEM_OUTER_RADIUS);
        let inner = px(ITEM_INNER_RADIUS);
        let bg = if tile.selected {
            ColorRole::SECONDARY_CONTAINER
        } else {
            ColorRole::SURFACE_CONTAINER_LOW
        };
        let hover_bg = if tile.selected {
            ColorRole::SECONDARY_CONTAINER
        } else {
            ColorRole::SURFACE_CONTAINER_HIGH
        };
        let disabled = tile.disabled;
        let clickable = tile.clickable && !tile.disabled && tile.on_click.is_some();
        let mut row = div()
            .id(tile.id)
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .min_h(px(56.))
            .px(px(tile.padding_x))
            .py(px(tile.padding_y))
            .bg(color(bg))
            .border_1()
            .border_color(
                color(if tile.selected {
                    ColorRole::SECONDARY_CONTAINER
                } else {
                    ColorRole::OUTLINE_VARIANT
                })
                .opacity(if tile.selected { 1.0 } else { 0.55 }),
            )
            .rounded_tl(if tile.selected {
                px(ITEM_SELECTED_RADIUS)
            } else if first {
                outer
            } else {
                inner
            })
            .rounded_tr(if tile.selected {
                px(ITEM_SELECTED_RADIUS)
            } else if first {
                outer
            } else {
                inner
            })
            .rounded_bl(if tile.selected {
                px(ITEM_SELECTED_RADIUS)
            } else if last {
                outer
            } else {
                inner
            })
            .rounded_br(if tile.selected {
                px(ITEM_SELECTED_RADIUS)
            } else if last {
                outer
            } else {
                inner
            })
            .when(disabled, |d| d.opacity(0.55))
            .when(clickable, |d| {
                d.cursor_pointer()
                    .hover(move |style| style.bg(color(hover_bg)))
            })
            .child(tile.child);
        if clickable {
            let on_click = tile.on_click.expect("checked above");
            row = row.on_click(move |event, window, cx| on_click(event, window, cx));
        }
        group = group.child(row);
    }
    group
}

/// A section: label above, one segmented card group below. This is the one
/// pattern every settings section uses.
pub fn section_group(title: impl Into<SharedString>, tiles: Vec<SegmentTile>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(rem(SP8))
        .w_full()
        .child(div().px(rem(SP4)).child(ui::styled(
            TITLE_SMALL,
            ColorRole::ON_SURFACE_VARIANT,
            title.into(),
        )))
        .child(segmented_group(tiles))
}

/// A standard list row (HMCL `Line*` / two-line list item): optional leading
/// icon/avatar, headline, supporting text, optional overline/meta and
/// trailing action slot. Build with the methods and call [`ItemRow::into_tile`],
/// then place the rows in a [`segmented_group`].
pub struct ItemRow {
    id: ElementId,
    overline: Option<SharedString>,
    headline: SharedString,
    supporting: Option<SharedString>,
    meta: Option<SharedString>,
    leading: Option<AnyElement>,
    trailing: Option<AnyElement>,
    selected: bool,
    disabled: bool,
    on_click: Option<Click>,
    padding_x: f32,
    padding_y: f32,
}

impl ItemRow {
    pub fn new(id: impl Into<ElementId>, headline: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            overline: None,
            headline: headline.into(),
            supporting: None,
            meta: None,
            leading: None,
            trailing: None,
            selected: false,
            disabled: false,
            on_click: None,
            padding_x: SP16,
            padding_y: 10.,
        }
    }

    pub fn overline(mut self, text: impl Into<SharedString>) -> Self {
        self.overline = Some(text.into());
        self
    }

    pub fn supporting(mut self, text: impl Into<SharedString>) -> Self {
        self.supporting = Some(text.into());
        self
    }

    pub fn meta(mut self, text: impl Into<SharedString>) -> Self {
        self.meta = Some(text.into());
        self
    }

    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }

    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    pub fn into_tile(self) -> SegmentTile {
        let headline = self.headline.clone();
        let mut text = div().flex().flex_col().gap(rem(2.)).flex_1().min_w_0();
        if let Some(overline) = self.overline {
            text = text.child(ui::styled(
                LABEL_MEDIUM,
                ColorRole::ON_SURFACE_VARIANT,
                overline,
            ));
        }
        text = text.child(ui::styled(
            BODY_LARGE,
            if self.selected {
                ColorRole::ON_SECONDARY_CONTAINER
            } else {
                ColorRole::ON_SURFACE
            },
            headline,
        ));
        if let Some(supporting) = self.supporting {
            text = text.child(ui::styled(
                BODY_SMALL,
                if self.selected {
                    ColorRole::ON_SECONDARY_CONTAINER
                } else {
                    ColorRole::ON_SURFACE_VARIANT
                },
                supporting,
            ));
        }
        if let Some(meta) = self.meta {
            text = text.child(ui::styled(BODY_SMALL, ColorRole::ON_SURFACE_VARIANT, meta));
        }
        let mut row = div()
            .flex()
            .items_center()
            .gap(rem(12.))
            .w_full()
            .min_w_0()
            .px(px(self.padding_x))
            .py(px(self.padding_y))
            .min_h(px(56.));
        if let Some(leading) = self.leading {
            row = row.child(div().flex_shrink_0().child(leading));
        }
        row = row.child(text);
        if let Some(trailing) = self.trailing {
            row = row.child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(rem(6.))
                    .child(trailing),
            );
        }
        let mut tile = SegmentTile::new(self.id, row)
            .selected(self.selected)
            .disabled(self.disabled)
            .flush();
        if let Some(on_click) = self.on_click {
            tile = tile.on_click(move |event, window, cx| on_click(event, window, cx));
        }
        tile
    }
}

/// 36dp circular tonal icon used as a row leading element.
pub fn leading_icon(name: &'static str, selected: bool) -> AnyElement {
    let icon: Icon = if selected {
        crate::app::symbol(name)
            .icon()
            .filled(true)
            .style(gpui_kit_material::icons::Style::Rounded)
            .into()
    } else {
        crate::app::symbol(name).into()
    };
    div()
        .size(px(36.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(color(if selected {
            ColorRole::SURFACE
        } else {
            ColorRole::SECONDARY_CONTAINER
        }))
        .child(
            icon.size(px(20.))
                .color(color(ColorRole::ON_SECONDARY_CONTAINER)),
        )
        .into_any_element()
}

/// 36dp circular monogram used for accounts/instances without artwork.
pub fn leading_monogram(text: impl Into<SharedString>, selected: bool) -> AnyElement {
    div()
        .size(px(36.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(color(if selected {
            ColorRole::SURFACE
        } else {
            ColorRole::SECONDARY_CONTAINER
        }))
        .text_color(color(if selected {
            ColorRole::ON_SURFACE
        } else {
            ColorRole::ON_SECONDARY_CONTAINER
        }))
        .text_size(rem(TITLE_SMALL.size))
        .line_height(rem(TITLE_SMALL.line_height))
        .font_weight(TITLE_SMALL.weight)
        .child(text.into())
        .into_any_element()
}

/// A section container with a title and one segmented group built from
/// `ItemRow`s (convenience over [`section_group`]).
pub fn section_rows(title: impl Into<SharedString>, rows: Vec<ItemRow>) -> Div {
    section_group(title, rows.into_iter().map(ItemRow::into_tile).collect())
}

/// A titled group of custom segment tiles.
pub fn section_tiles(title: impl Into<SharedString>, tiles: Vec<SegmentTile>) -> Div {
    section_group(title, tiles)
}

/// A segment containing only a wrapping row of choice/filter chips.
pub fn chip_tile(id: &'static str, chips: Vec<AnyElement>) -> SegmentTile {
    let row = div()
        .flex()
        .items_center()
        .gap(rem(SP8))
        .flex_wrap()
        .w_full()
        .children(chips);
    SegmentTile::new(id, row)
}

/// A segment with a headline, optional supporting text and a chip row.
pub fn chips_tile(
    id: &'static str,
    title: impl Into<SharedString>,
    supporting: Option<String>,
    chips: Vec<AnyElement>,
) -> SegmentTile {
    let mut column = div()
        .flex()
        .flex_col()
        .gap(rem(SP8))
        .w_full()
        .min_w_0()
        .child(ui::styled(BODY_LARGE, ColorRole::ON_SURFACE, title.into()));
    if let Some(supporting) = supporting {
        column = column.child(ui::styled(
            BODY_SMALL,
            ColorRole::ON_SURFACE_VARIANT,
            supporting,
        ));
    }
    column = column.child(
        div()
            .flex()
            .items_center()
            .gap(rem(SP8))
            .flex_wrap()
            .children(chips),
    );
    SegmentTile::new(id, column)
}

/// A segment with a headline, optional supporting text and a custom control
/// such as text fields or action buttons.
pub fn form_tile(
    id: &'static str,
    title: impl Into<SharedString>,
    supporting: Option<String>,
    control: impl IntoElement,
) -> SegmentTile {
    let mut column = div()
        .flex()
        .flex_col()
        .gap(rem(SP8))
        .w_full()
        .min_w_0()
        .child(ui::styled(BODY_LARGE, ColorRole::ON_SURFACE, title.into()));
    if let Some(supporting) = supporting {
        column = column.child(ui::styled(
            BODY_SMALL,
            ColorRole::ON_SURFACE_VARIANT,
            supporting,
        ));
    }
    column = column.child(div().w_full().min_w_0().child(control));
    SegmentTile::new(id, column)
}

/// A two-line settings row with a trailing switch.
pub fn switch_row(
    id: &'static str,
    title: impl Into<SharedString>,
    supporting: Option<String>,
    checked: bool,
    on_change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> SegmentTile {
    let title: SharedString = title.into();
    let mut row = ItemRow::new(id, title.clone());
    if let Some(supporting) = supporting {
        row = row.supporting(supporting);
    }
    row.trailing(
        MaterialSwitch::new(ElementId::Name(format!("{id}-switch").into()), title)
            .show_label(false)
            .checked(checked)
            .on_change(on_change),
    )
    .into_tile()
}

/// A simple informational tile with a headline and body text.
pub fn text_tile(
    id: &'static str,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
) -> SegmentTile {
    ItemRow::new(id, title).supporting(body).into_tile()
}

/// A segment containing arbitrary custom content with the standard 16dp
/// horizontal / 12dp vertical padding.
pub fn raw_tile(id: &'static str, child: impl IntoElement) -> SegmentTile {
    SegmentTile::new(
        id,
        div()
            .flex()
            .flex_col()
            .gap(rem(SP8))
            .w_full()
            .min_w_0()
            .child(child),
    )
}

/// Click callback used by settings dropdown options.
pub type SettingClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One selectable option inside a settings dropdown list.
pub struct SettingOption {
    label: SharedString,
    selected: bool,
    on_click: SettingClick,
}

impl SettingOption {
    pub fn new(
        label: impl Into<SharedString>,
        selected: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            selected,
            on_click: Rc::new(on_click),
        }
    }
}

/// Toggle which settings row is currently open. Only one row is expanded at
/// a time so the page never turns into a wall of open menus.
pub fn toggle_settings_open(open: &mut Option<String>, key: &str) {
    if open.as_deref() == Some(key) {
        *open = None;
    } else {
        *open = Some(key.to_string());
    }
}

/// Apply the open state reported by a dropdown popup. Closing an older popup
/// must not clear a newer row that was just opened, so only the matching key
/// is closed.
pub fn set_settings_open(open: &mut Option<String>, key: &str, is_open: bool) {
    if is_open {
        *open = Some(key.to_string());
    } else if open.as_deref() == Some(key) {
        *open = None;
    }
}

fn setting_icon(name: &'static str, role: ColorRole) -> AnyElement {
    let icon: Icon = crate::app::symbol(name).into();
    div()
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .child(icon.size(px(20.)).color(color(role)))
        .into_any_element()
}

fn setting_header_inner(
    id: &'static str,
    icon: Option<&'static str>,
    title: SharedString,
    supporting: Option<String>,
    summary: Option<SharedString>,
    trailing_icon: &'static str,
) -> Stateful<Div> {
    let mut text = div()
        .flex()
        .flex_col()
        .gap(rem(2.))
        .flex_1()
        .min_w_0()
        .child(ui::styled(BODY_LARGE, ColorRole::ON_SURFACE, title));
    if let Some(supporting) = supporting {
        text = text.child(ui::styled(
            BODY_SMALL,
            ColorRole::ON_SURFACE_VARIANT,
            supporting,
        ));
    }
    let mut trailing = div().flex().items_center().gap(rem(4.)).flex_shrink_0();
    if let Some(summary) = summary.filter(|s| !s.is_empty()) {
        trailing = trailing.child(
            div()
                .max_w(px(240.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(ui::styled(
                    TITLE_MEDIUM,
                    ColorRole::ON_SURFACE_VARIANT,
                    summary,
                )),
        );
    }
    trailing = trailing.child(setting_icon(trailing_icon, ColorRole::ON_SURFACE_VARIANT));
    let mut header = div()
        .id(ElementId::Name(format!("{id}-trigger").into()))
        .flex()
        .items_center()
        .gap(rem(12.))
        .flex_1()
        .min_w_0();
    if let Some(icon) = icon {
        header = header.child(div().flex_shrink_0().child(leading_icon(icon, false)));
    }
    header.child(text).child(trailing)
}

fn setting_header_row(header: impl IntoElement, extra: Option<AnyElement>) -> AnyElement {
    match extra {
        Some(extra) => div()
            .flex()
            .items_center()
            .gap(rem(8.))
            .w_full()
            .min_w_0()
            .child(header)
            .child(div().flex_shrink_0().child(extra))
            .into_any_element(),
        None => header.into_any_element(),
    }
}

/// A Material 3 settings item whose value is chosen from a dropdown list.
/// The row shows icon, title, supporting text, the current value and a
/// dropdown indicator; opening it shows a floating Material menu right-aligned
/// to the row.
#[allow(clippy::too_many_arguments)]
pub fn dropdown_row(
    id: &'static str,
    icon: Option<&'static str>,
    title: impl Into<SharedString>,
    supporting: Option<String>,
    value: impl Into<SharedString>,
    open: bool,
    on_toggle: impl Fn(&bool, &mut Window, &mut App) + 'static,
    options: Vec<SettingOption>,
) -> SegmentTile {
    dropdown_row_with_extra(
        id, icon, title, supporting, value, open, on_toggle, options, None,
    )
}

/// Dropdown settings row with an extra trailing control (used by
/// per-instance override switches). The extra control sits beside the popup
/// trigger so its clicks never open the dropdown.
#[allow(clippy::too_many_arguments)]
pub fn dropdown_row_with_extra(
    id: &'static str,
    icon: Option<&'static str>,
    title: impl Into<SharedString>,
    supporting: Option<String>,
    value: impl Into<SharedString>,
    open: bool,
    on_toggle: impl Fn(&bool, &mut Window, &mut App) + 'static,
    options: Vec<SettingOption>,
    extra: Option<AnyElement>,
) -> SegmentTile {
    let trigger = setting_header_inner(
        id,
        icon,
        title.into(),
        supporting,
        Some(value.into()),
        if open {
            "arrow_drop_up"
        } else {
            "arrow_drop_down"
        },
    )
    .w_full()
    .cursor_pointer();

    let popup = DropdownPopup {
        id,
        trigger: trigger.into_any_element(),
        options,
        open,
        on_toggle: Rc::new(on_toggle),
    };

    let trigger_wrap = div().flex_1().min_w_0().child(popup);
    let body = div()
        .w_full()
        .min_w_0()
        .child(setting_header_row(trigger_wrap, extra));
    SegmentTile::new(id, body)
}

const DROPDOWN_WIDTH: f32 = 260.;
const DROPDOWN_ITEM_HEIGHT: f32 = 44.;
const DROPDOWN_PAD: f32 = 8.;
const DROPDOWN_GAP: f32 = 6.;
const DROPDOWN_RADIUS: f32 = 24.;
const DROPDOWN_ITEM_RADIUS: f32 = 16.;
const DROPDOWN_ITEM_SELECTED_RADIUS: f32 = 12.;

#[derive(gpui_kit::gpui::IntoElement)]
struct DropdownPopup {
    id: &'static str,
    trigger: AnyElement,
    options: Vec<SettingOption>,
    open: bool,
    on_toggle: OpenToggle,
}

impl RenderOnce for DropdownPopup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id;
        let target = if self.open { 1. } else { 0. };
        let reveal = motion::token_value(
            ElementId::Name(format!("{id}-menu-reveal").into()),
            target,
            MotionToken::DefaultSpatial,
            window,
            cx,
        )
        .clamp(0., 1.);
        let fade = motion::token_value(
            ElementId::Name(format!("{id}-menu-fade").into()),
            target,
            MotionToken::FastEffects,
            window,
            cx,
        )
        .clamp(0., 1.);
        let visible = self.open || reveal > 0.001 || fade > 0.001;
        let open = self.open;
        let toggle = self.on_toggle.clone();
        let item_count = self.options.len();
        let natural_height = 2. * DROPDOWN_PAD
            + item_count as f32 * DROPDOWN_ITEM_HEIGHT
            + item_count.saturating_sub(1) as f32 * DROPDOWN_GAP;
        let shown_height = natural_height * reveal;
        let ring = fade * fade * fade;
        let shadow: Vec<BoxShadow> = gpui_kit_material::tokens::elevation::level(3)
            .into_iter()
            .map(|mut shadow| {
                shadow.color.a *= ring;
                shadow
            })
            .collect();

        let items = self.options.into_iter().enumerate().map(|(index, option)| {
            let selected = option.selected;
            let on_click = option.on_click;
            let ink = if selected {
                ColorRole::ON_SECONDARY_CONTAINER
            } else {
                ColorRole::ON_SURFACE
            };
            let leading = if selected {
                let icon: Icon = crate::app::symbol("check").into();
                icon.size(rem(20.)).color(color(ink)).into_any_element()
            } else {
                div().size(rem(20.)).into_any_element()
            };
            let close = toggle.clone();
            let mut row = div()
                .id(ElementId::Name(format!("{id}-option-{index}").into()))
                .flex()
                .items_center()
                .gap(rem(12.))
                .w_full()
                .h(rem(DROPDOWN_ITEM_HEIGHT))
                .px(rem(12.))
                .border_1()
                .rounded(rem(if selected {
                    DROPDOWN_ITEM_SELECTED_RADIUS
                } else {
                    DROPDOWN_ITEM_RADIUS
                }))
                .when(selected, |row| {
                    row.bg(color(ColorRole::SECONDARY_CONTAINER))
                        .border_color(color(ColorRole::SECONDARY_CONTAINER))
                })
                .when(!selected, |row| {
                    row.bg(color(ColorRole::SURFACE_CONTAINER_LOW))
                        .border_color(color(ColorRole::OUTLINE_VARIANT).opacity(0.55))
                        .hover(|style| style.bg(color(ColorRole::SURFACE_CONTAINER_HIGH)))
                })
                .when(open, |row| row.cursor_pointer())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(rem(20.))
                        .flex_shrink_0()
                        .text_color(color(ink))
                        .child(leading),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family("Google Sans")
                        .text_size(rem(14.))
                        .line_height(rem(20.))
                        .font_weight(if selected {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(color(ink))
                        .truncate()
                        .child(option.label),
                );
            if open {
                row = row.on_click(move |event, window, cx| {
                    on_click(event, window, cx);
                    close(&false, window, cx);
                });
            }
            row
        });

        let menu = div()
            .flex()
            .flex_col()
            .w_full()
            .h(rem(natural_height))
            .p(rem(DROPDOWN_PAD))
            .gap(rem(DROPDOWN_GAP))
            .font_family("Google Sans")
            .children(items);

        let surface = div()
            .w(rem(DROPDOWN_WIDTH))
            .h(rem(shown_height))
            .overflow_hidden()
            .rounded(rem(DROPDOWN_RADIUS))
            .bg(color(ColorRole::SURFACE).opacity(0.82))
            .border_1()
            .border_color(color(ColorRole::OUTLINE_VARIANT).opacity(0.28))
            .shadow(shadow)
            .opacity(fade)
            .child(menu)
            .into_any_element();
        let surface = std::cell::RefCell::new(Some(surface));

        let trigger = DropdownTrigger {
            child: self.trigger,
        };
        Popover::new(ElementId::Name(format!("{id}-popup").into()))
            .anchor(Anchor::TopRight)
            .offset(rem(4.).to_pixels(window.rem_size()))
            .open(visible)
            .on_open_change(move |next, window, cx| {
                if *next != open {
                    toggle(next, window, cx);
                }
            })
            .trigger(trigger)
            .content(move |_, _, _| {
                surface
                    .borrow_mut()
                    .take()
                    .unwrap_or_else(|| div().into_any_element())
            })
    }
}

#[derive(gpui_kit::gpui::IntoElement)]
struct DropdownTrigger {
    child: AnyElement,
}

impl gpui_kit::component::Selectable for DropdownTrigger {
    fn selected(self, _: bool) -> Self {
        self
    }

    fn is_selected(&self) -> bool {
        false
    }
}

impl RenderOnce for DropdownTrigger {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.child
    }
}

/// A Material 3 settings item that expands in place to reveal its controls.
/// Its chevron icon is deliberately different from the dropdown triangle.
#[allow(clippy::too_many_arguments)]
pub fn expandable_row(
    id: &'static str,
    icon: Option<&'static str>,
    title: impl Into<SharedString>,
    supporting: Option<String>,
    summary: Option<String>,
    expanded: bool,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    content: impl IntoElement,
) -> SegmentTile {
    expandable_row_with_extra(
        id, icon, title, supporting, summary, expanded, on_toggle, content, None,
    )
}

/// Expandable settings row with an extra trailing control (used by
/// per-instance override switches).
#[allow(clippy::too_many_arguments)]
pub fn expandable_row_with_extra(
    id: &'static str,
    icon: Option<&'static str>,
    title: impl Into<SharedString>,
    supporting: Option<String>,
    summary: Option<String>,
    expanded: bool,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    content: impl IntoElement,
    extra: Option<AnyElement>,
) -> SegmentTile {
    let header = setting_header_inner(
        id,
        icon,
        title.into(),
        supporting,
        summary.map(Into::into),
        if expanded {
            "expand_less"
        } else {
            "expand_more"
        },
    )
    .cursor_pointer()
    .on_click(move |event, window, cx| on_toggle(event, window, cx));
    let body = div()
        .flex()
        .flex_col()
        .w_full()
        .child(setting_header_row(header, extra))
        .child(ExpandableBody {
            id: ElementId::Name(format!("{id}-expand").into()),
            open: expanded,
            content: content.into_any_element(),
        });
    SegmentTile::new(id, body)
}

#[derive(gpui_kit::gpui::IntoElement)]
struct ExpandableBody {
    id: ElementId,
    open: bool,
    content: AnyElement,
}

impl RenderOnce for ExpandableBody {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let progress = motion::value(
            (self.id.clone(), "progress"),
            if self.open { 1. } else { 0. },
            window,
            cx,
        )
        .clamp(0., 1.);
        let height_state = window.use_keyed_state((self.id.clone(), "height"), cx, |_, _| {
            Rc::new(Cell::new(0.0f32))
        });
        let measured = height_state.read(cx).clone();
        let show_content = self.open || progress > 0.001;
        let mut outer = div()
            .relative()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h(px(measured.get() * progress));
        if !show_content {
            return outer.h(px(0.));
        }
        let inner = div()
            .flex()
            .flex_col()
            .gap(rem(SP8))
            .w_full()
            .min_w_0()
            .pt(rem(SP8))
            .child(
                div()
                    .h(px(1.))
                    .w_full()
                    .bg(color(ColorRole::OUTLINE_VARIANT).opacity(0.35)),
            )
            .child(div().w_full().min_w_0().child(self.content))
            .opacity(progress)
            .relative()
            .top(px(4. * (1. - progress)));
        let measure = measured.clone();
        outer = outer.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .on_children_prepainted(move |bounds, window, _| {
                    if let Some(bounds) = bounds.first() {
                        let height = f32::from(bounds.size.height);
                        if (height - measure.get()).abs() > 0.5 {
                            measure.set(height);
                            window.request_animation_frame();
                        }
                    }
                })
                .child(inner),
        );
        outer
    }
}

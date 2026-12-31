//! Home page (UI_SPEC §5): vertically centred hero card over recent play.
//! The only filled button on the page is the launch action.

use crate::app::AppView;
use crate::components::{ItemRow, leading_icon, section_rows};
use crate::nav::*;
use crate::pages::scroll_page;
use crate::state::JobState;
use crate::t;
use crate::theme::*;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::instances::Instance;

#[derive(Clone, Copy)]
struct ShapePoint {
    x: f32,
    y: f32,
}

/// Sample a rounded rectangle clockwise in screen coordinates.
fn rounded_rect_polygon(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    segments: usize,
) -> Vec<ShapePoint> {
    let radius = radius.min(width / 2.).min(height / 2.);
    let mut points = Vec::with_capacity((segments + 1) * 4);
    let corners = [
        (x + width - radius, y + radius, -90.0_f32, 0.0_f32),
        (x + width - radius, y + height - radius, 0.0, 90.0),
        (x + radius, y + height - radius, 90.0, 180.0),
        (x + radius, y + radius, 180.0, 270.0),
    ];
    for (cx, cy, start, end) in corners {
        for step in 0..=segments {
            let t = step as f32 / segments as f32;
            let angle = (start + (end - start) * t).to_radians();
            points.push(ShapePoint {
                x: cx + radius * angle.cos(),
                y: cy + radius * angle.sin(),
            });
        }
    }
    points
}

/// Sample a circle clockwise in screen coordinates.
fn circle_polygon(cx: f32, cy: f32, radius: f32, segments: usize) -> Vec<ShapePoint> {
    (0..segments)
        .map(|step| {
            let angle = step as f32 / segments as f32 * std::f32::consts::TAU;
            ShapePoint {
                x: cx + radius * angle.cos(),
                y: cy + radius * angle.sin(),
            }
        })
        .collect()
}

/// Intersect two convex polygons. Both use the same clockwise screen winding.
fn clip_polygon(subject: &[ShapePoint], clip: &[ShapePoint]) -> Vec<ShapePoint> {
    let mut output = subject.to_vec();
    for edge in 0..clip.len() {
        if output.is_empty() {
            break;
        }
        let a = clip[edge];
        let b = clip[(edge + 1) % clip.len()];
        let edge_x = b.x - a.x;
        let edge_y = b.y - a.y;
        let inside = |p: ShapePoint| edge_x * (p.y - a.y) - edge_y * (p.x - a.x) >= -1e-4;

        let mut input = output;
        output = Vec::with_capacity(input.len() + 1);
        let mut previous = *input.last().expect("non-empty subject");
        let mut previous_inside = inside(previous);
        for &current in &input {
            let current_inside = inside(current);
            if current_inside != previous_inside {
                let ray_x = current.x - previous.x;
                let ray_y = current.y - previous.y;
                let denominator = ray_x * edge_y - ray_y * edge_x;
                if denominator.abs() > f32::EPSILON {
                    let t =
                        ((a.x - previous.x) * edge_y - (a.y - previous.y) * edge_x) / denominator;
                    output.push(ShapePoint {
                        x: previous.x + t * ray_x,
                        y: previous.y + t * ray_y,
                    });
                }
            }
            if current_inside {
                output.push(current);
            }
            previous = current;
            previous_inside = current_inside;
        }
        input.clear();
    }
    output
}

fn paint_polygon(points: &[ShapePoint], color: Rgba, window: &mut Window) {
    let Some((&first, rest)) = points.split_first() else {
        return;
    };
    if rest.len() < 2 {
        return;
    }
    let mut path = PathBuilder::fill();
    path.move_to(point(px(first.x), px(first.y)));
    for p in rest {
        path.line_to(point(px(p.x), px(p.y)));
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Paint the Material 3 Expressive shape motif behind the hero content.
///
/// Upstream GPUI clips overflow to a rectangle, so shapes touching the card's
/// corners would spill past its rounded outline. Each shape is intersected
/// with the card's rounded rectangle before painting instead.
fn paint_hero_shapes(bounds: Bounds<Pixels>, colors: [Rgba; 4], window: &mut Window) {
    let x = f32::from(bounds.origin.x);
    let y = f32::from(bounds.origin.y);
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if width <= 0. || height <= 0. {
        return;
    }
    let card = rounded_rect_polygon(x, y, width, height, RADIUS_DIALOG, 12);
    let shapes = [
        (
            circle_polygon(x + width - 49., y + 41., 105., 128),
            colors[0],
        ),
        (
            rounded_rect_polygon(x + width - 172., y + 92., 76., 76., 26., 8),
            colors[1],
        ),
        (
            circle_polygon(x + 28., y + height - 12., 100., 128),
            colors[2],
        ),
        (
            rounded_rect_polygon(x + 176., y + height - 52., 26., 26., 9., 6),
            colors[3],
        ),
    ];
    for (shape, color) in shapes {
        let clipped = clip_polygon(&shape, &card);
        paint_polygon(&clipped, color, window);
    }
}

fn instance_meta(instance: &Instance, now_millis: i64) -> String {
    let loader = match &instance.loader {
        Some(info) if info.kind != qelvo_core::instances::LoaderKind::Vanilla => {
            format!(" · {}", info.kind.label())
        }
        _ => String::new(),
    };
    let last = match instance.last_played {
        Some(ms) if ms > 0 => t!(
            "home.last_played",
            arg0 = (ui::format_relative_millis(ms, now_millis))
        ),
        _ => String::new(),
    };
    format!("{}{loader}{last}", instance.base_version)
}

impl AppView {
    pub fn render_home(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let handle = self.scroll_handle("home");
        let account = self.selected_account().cloned();
        let instance = self.selected_instance().cloned();
        let running = self.logs.game_running;
        let active_job = self
            .jobs
            .iter()
            .find(|j| j.state == JobState::Running)
            .map(|j| (j.progress.fraction(), j.title.clone()));
        let width = f32::from(window.viewport_size().width);
        let now_millis = qelvo_core::instances::now_millis() as i64;

        let instance_name = instance
            .as_ref()
            .map(|i| i.name.clone())
            .unwrap_or_else(|| t!("home.no_instance").to_string());
        let meta_line = match &instance {
            Some(inst) => instance_meta(inst, now_millis),
            None => account
                .as_ref()
                .map(|acc| {
                    t!(
                        "home.current_account_line",
                        label = (t!("home.current_account")),
                        name = (acc.username),
                        kind = (acc.kind_label())
                    )
                })
                .unwrap_or_else(|| t!("home.no_account").to_string()),
        };

        // Hero card (UI_SPEC §5): padding 32, radius 28, max width 840.
        let mut hero = div()
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap(rem(SP16))
            .w_full()
            .max_w(px(CONTENT_MAX_WIDTH))
            .p(rem(HERO_PADDING))
            .rounded(px(RADIUS_DIALOG))
            .bg(color(ColorRole::SURFACE_CONTAINER_LOW));
        // Material 3 Expressive shape motif: bold tonal circles and a
        // squircle tucked behind the hero content, clipped by the card's
        // rounded outline.
        let shape_colors = [
            color(ColorRole::TERTIARY_CONTAINER).opacity(0.45),
            color(ColorRole::PRIMARY_CONTAINER).opacity(0.38),
            color(ColorRole::SECONDARY_CONTAINER).opacity(0.45),
            color(ColorRole::TERTIARY).opacity(0.3),
        ];
        let hero_shapes = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| paint_hero_shapes(bounds, shape_colors, window),
        )
        .absolute()
        .inset_0();
        hero = hero.child(hero_shapes);
        // Expressive hero header: a tonal squircle badge carrying the
        // instance identity, echoing Material 3 Expressive's bold shapes.
        let badge_bg = if running {
            ColorRole::TERTIARY_CONTAINER
        } else {
            ColorRole::SECONDARY_CONTAINER
        };
        let badge_icon_color = if running {
            ColorRole::ON_TERTIARY_CONTAINER
        } else {
            ColorRole::ON_SECONDARY_CONTAINER
        };
        let hero_badge = div()
            .relative()
            .flex_shrink_0()
            .size(px(64.))
            .rounded(px(22.))
            .bg(color(badge_bg))
            .flex()
            .items_center()
            .justify_center()
            .child(
                gpui_kit_material::icons::Icon::from(crate::app::symbol(if running {
                    "terminal"
                } else {
                    "rocket_launch"
                }))
                .size(px(30.))
                .color(color(badge_icon_color)),
            )
            .child(
                div()
                    .absolute()
                    .right(px(5.))
                    .bottom(px(5.))
                    .size(px(14.))
                    .rounded_full()
                    .bg(color(if running {
                        ColorRole::SUCCESS
                    } else {
                        ColorRole::TERTIARY
                    }))
                    .border_2()
                    .border_color(color(ColorRole::SURFACE_CONTAINER_LOW)),
            );
        let hero_text = div()
            .flex()
            .flex_col()
            .gap(rem(SP4))
            .flex_1()
            .min_w_0()
            .child(ui::styled(
                LABEL_LARGE,
                ColorRole::ON_SURFACE_VARIANT,
                t!("home.current_instance"),
            ))
            .child(ui::styled(
                DISPLAY_SMALL,
                ColorRole::ON_SURFACE,
                instance_name,
            ))
            .child(ui::styled(
                BODY_MEDIUM,
                ColorRole::ON_SURFACE_VARIANT,
                meta_line,
            ));
        hero = hero.child(
            div()
                .flex()
                .items_center()
                .gap(rem(SP16))
                .w_full()
                .child(hero_badge)
                .child(hero_text),
        );
        // Expressive dot-and-bar motif separating identity from actions.
        hero = hero.child(
            div()
                .flex()
                .items_center()
                .gap(rem(SP8))
                .w_full()
                .child(
                    div()
                        .h(px(6.))
                        .w(px(44.))
                        .rounded_full()
                        .bg(color(ColorRole::PRIMARY)),
                )
                .child(
                    div()
                        .size(px(6.))
                        .rounded_full()
                        .bg(color(ColorRole::TERTIARY)),
                )
                .child(
                    div()
                        .size(px(6.))
                        .rounded_full()
                        .bg(color(ColorRole::SECONDARY)),
                ),
        );

        if account.is_none() || instance.is_none() {
            hero = hero.child(ui::info_box("home-first-run", t!("home.empty_hint")));
        }
        if running {
            hero = hero.child(ui::info_box("home-running", t!("home.running_hint")));
        }
        if let Some((fraction, title)) = &active_job {
            hero = hero.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(SP4))
                    .child(ui::secondary(t!(
                        "common.label_value",
                        label = (t!("home.downloading")),
                        value = (title)
                    )))
                    .child(linear_progress(
                        "home-job-progress",
                        t!("home.downloading"),
                        Some(*fraction),
                        px(4.),
                        false,
                        window,
                        cx,
                    )),
            );
        }

        let action_label = if running {
            t!("home.running")
        } else if active_job.is_some() {
            t!("home.downloading")
        } else if account.is_none() {
            t!("home.login")
        } else if instance.is_none() {
            t!("home.install_game")
        } else {
            t!("home.launch")
        };
        let action_icon = if running {
            "terminal"
        } else if account.is_none() {
            "login"
        } else if instance.is_none() {
            "download"
        } else {
            "play_arrow"
        };
        // Launch button (UI_SPEC §4): filled, height 56 (ButtonSize::Medium),
        // min width 200, icon 24, title_medium text.
        let launch_button = div().min_w(px(200.)).child(
            MaterialButton::new("home-primary-action")
                .variant(ButtonVariant::Filled)
                .button_size(ButtonSize::Medium)
                .icon(crate::app::symbol(action_icon))
                .child(action_label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.logs.game_running {
                        this.open_log_window(cx);
                    } else if this.selected_account().is_none() {
                        this.navigate(Page::Accounts, cx);
                    } else if this.selected_instance().is_none() {
                        this.navigate(Page::Download(DownloadTab::Game), cx);
                    } else {
                        this.launch_selected(cx);
                    }
                })),
        );
        let switch_button = MaterialButton::new("home-switch-instance")
            .variant(ButtonVariant::Text)
            .button_size(ButtonSize::Small)
            .icon(crate::app::symbol("swap_horiz"))
            .child(t!("home.switch_instance"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.navigate(Page::Instances, cx);
            }));

        // Narrow windows stack the actions at full width (UI_SPEC §5).
        let narrow = width < 600.;
        let mut actions = if narrow {
            div().flex().flex_col().gap(rem(SP8)).w_full()
        } else {
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(rem(SP8))
                .w_full()
        };
        if running {
            actions = actions.child(
                MaterialButton::new("home-open-log")
                    .variant(ButtonVariant::Outlined)
                    .button_size(ButtonSize::Small)
                    .icon(crate::app::symbol("terminal"))
                    .child(t!("home.open_log"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_log_window(cx);
                    })),
            );
        }
        if narrow {
            actions = actions
                .child(div().w_full().child(switch_button))
                .child(div().w_full().child(launch_button));
        } else {
            actions = actions.child(switch_button).child(launch_button);
        }
        hero = hero.child(actions);

        // Recent play: at most 3 rows under the hero (§5).
        let current_id = instance.as_ref().map(|i| i.id.clone());
        let recent: Vec<(String, String, String)> = self
            .store
            .recent_instances()
            .into_iter()
            .filter(|inst| Some(inst.id.clone()) != current_id)
            .take(3)
            .map(|inst| {
                (
                    inst.id.clone(),
                    inst.name.clone(),
                    instance_meta(inst, now_millis),
                )
            })
            .collect();

        let mut column = div()
            .flex()
            .flex_col()
            .gap(rem(SP24))
            .w_full()
            .max_w(px(CONTENT_MAX_WIDTH))
            .child(hero);
        if !recent.is_empty() {
            let mut rows = Vec::new();
            for (id, name, meta) in &recent {
                let target = id.clone();
                let row_id = format!("home-recent-{id}");
                rows.push(
                    ItemRow::new(ElementId::Name(row_id.into()), name.clone())
                        .supporting(if meta.is_empty() {
                            t!("home.never_played")
                        } else {
                            meta.clone()
                        })
                        .leading(leading_icon("history", false))
                        .trailing(
                            gpui_kit_material::icons::Icon::from(crate::app::symbol("play_arrow"))
                                .size(px(20.))
                                .color(color(ColorRole::ON_SURFACE_VARIANT)),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.current_instance = Some(target.clone());
                            cx.notify();
                        })),
                );
            }
            column = column.child(section_rows(t!("home.recently_played"), rows));
        }

        // Vertically centred, slightly below middle (§5); grows with its
        // content so the surrounding scroll container can scroll when needed.
        let content = div()
            .w_full()
            .min_h_full()
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .p(rem(PAGE_PADDING))
            .child(column);

        div()
            .relative()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            // Transparent root: the floating content panel behind provides the surface.
            .child(scroll_page("home-scroll", handle, content))
            .into_any_element()
    }
}

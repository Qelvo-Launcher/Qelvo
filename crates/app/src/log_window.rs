//! Standalone game-log window. The log is a normal application window with
//! its own title bar so it can live beside the launcher, stay visible while
//! the game runs, and be moved or resized independently.

use crate::app::{AppView, TITLE_BAR_HEIGHT};
use crate::pages::{BrowseRequest, text_field};
use crate::runtime::Command;
use crate::t;
use crate::theme::{PAGE_PADDING, SP8, SP12, SP16, SP24, TITLE_MEDIUM};
use crate::ui;
use gpui_base::input::{InputEvent, InputState};
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use std::path::PathBuf;

pub struct LogWindowView {
    app: Entity<AppView>,
    export_path: Entity<InputState>,
    log_scroll: ScrollHandle,
    last_line: Option<String>,
    notice: Option<(String, bool)>,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    /// Show the game log in its own window. If it is already open, bring it
    /// to the foreground instead of creating a duplicate.
    pub fn open_log_window(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.log_window {
            if handle
                .update(cx, |_, window, _| {
                    window.activate_window();
                })
                .is_ok()
            {
                return;
            }
            self.log_window = None;
        }
        if self.log_window_opening {
            return;
        }
        self.log_window_opening = true;

        let app = cx.entity();
        let options = title_bar_window_options(
            t!("titlebar.log"),
            TITLE_BAR_HEIGHT,
            size(px(760.), px(620.)),
            cx,
        );
        let options = WindowOptions {
            window_min_size: Some(size(px(560.), px(460.))),
            ..options
        };
        let open_task = gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| LogWindowView::new(app, window, cx))
        });

        cx.spawn(async move |weak, cx| {
            let result = open_task.await;
            let _ = weak.update(cx, |this, cx| {
                this.log_window_opening = false;
                match result {
                    Ok((handle, _)) => {
                        this.log_window = Some(handle);
                        cx.notify();
                    }
                    Err(error) => {
                        this.set_status(t!("common.error_detail", error = (error)), true, cx);
                    }
                }
            });
        })
        .detach();
    }
}

impl LogWindowView {
    pub fn new(app: Entity<AppView>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let export_path = cx.new(|cx| InputState::new(window, cx));
        let mut subscriptions = vec![cx.observe(&app, |_, _, cx| cx.notify())];
        subscriptions.push(cx.subscribe_in(
            &export_path,
            window,
            |_this: &mut Self, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        Self {
            app,
            export_path,
            log_scroll: ScrollHandle::new(),
            last_line: None,
            notice: None,
            _subscriptions: subscriptions,
        }
    }

    fn browse_export_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.export_path.read(cx).value().to_string();
        let request = BrowseRequest::save()
            .filter(t!("common.browse_filter_log"), &["log"])
            .with_current(&current);
        let task = cx.background_spawn(async move { request.pick() });
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = task.await else {
                return;
            };
            let value = path.to_string_lossy().into_owned();
            let _ = this.update_in(cx, |this, window, cx| {
                this.export_path.update(cx, |state, cx| {
                    state.set_value(value, window, cx);
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn render_title_bar(&self, window: &mut Window) -> AnyElement {
        let insets = window.insets().effective();
        div()
            .id("qelvo-log-titlebar")
            .w_full()
            .flex_shrink_0()
            .pt(insets.top)
            .pl(insets.left)
            .pr(insets.right)
            .h(px(40.))
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(16.))
            .child(
                div()
                    .id("log-titlebar-drag")
                    .flex()
                    .items_center()
                    .gap(rem(SP8))
                    .flex_1()
                    .min_w_0()
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.start_window_move();
                    })
                    .child(
                        gpui_kit_material::icons::Icon::from(crate::app::symbol("terminal"))
                            .size(px(18.))
                            .color(color(ColorRole::ON_SURFACE_VARIANT)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(rem(TITLE_MEDIUM.size))
                            .line_height(rem(TITLE_MEDIUM.line_height))
                            .font_weight(TITLE_MEDIUM.weight)
                            .child(t!("titlebar.log")),
                    ),
            )
            .child(
                IconButton::new(
                    "log-win-min",
                    crate::app::symbol("minimize"),
                    t!("common.minimize"),
                )
                .variant(IconButtonVariant::Standard)
                .button_size(ButtonSize::ExtraSmall)
                .on_click(|_, window, _| window.minimize_window()),
            )
            .child(
                IconButton::new(
                    "log-win-max",
                    crate::app::symbol("fullscreen"),
                    t!("app.maximize_restore"),
                )
                .variant(IconButtonVariant::Standard)
                .button_size(ButtonSize::ExtraSmall)
                .on_click(|_, window, _| window.toggle_fullscreen()),
            )
            .child(
                IconButton::new(
                    "log-win-close",
                    crate::app::symbol("close"),
                    t!("common.close"),
                )
                .variant(IconButtonVariant::Standard)
                .button_size(ButtonSize::ExtraSmall)
                .on_click(|_, window, _| window.remove_window()),
            )
            .into_any_element()
    }

    fn render_content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (
            lines,
            crash,
            running,
            max_lines,
            auto_scroll,
            wrap,
            log_font,
            export_path,
            supporting,
        ) = {
            let app = self.app.read(cx);
            let export_path = self.export_path.read(cx).value().to_string();
            let supporting = match app.logs.last_exit {
                Some(code) => Some(t!(
                    "overlays.last_exit_code",
                    code = (code),
                    arg0 = (app
                        .logs
                        .log_path
                        .as_ref()
                        .map(|p| format!(" · {p}"))
                        .unwrap_or_default())
                )),
                None => app.logs.log_path.clone(),
            };
            (
                app.logs.lines.clone(),
                app.logs.crash.clone(),
                app.logs.game_running,
                app.logs.max_lines,
                app.logs.auto_scroll,
                app.logs.wrap,
                app.settings
                    .appearance
                    .log_font_family
                    .clone()
                    .unwrap_or_else(|| "Noto Sans Mono CJK SC".to_string()),
                export_path,
                supporting,
            )
        };

        let last_line = lines.last().cloned();
        if auto_scroll && last_line != self.last_line {
            self.log_scroll.scroll_to_bottom();
            self.last_line = last_line;
        }

        let mut content = div()
            .flex()
            .flex_col()
            .gap(rem(SP12))
            .flex_1()
            .min_h_0()
            .w_full()
            .px(rem(PAGE_PADDING))
            .pb(rem(SP24));

        // Line-count selector.
        let mut tools = div().flex().items_center().gap(rem(SP8)).flex_wrap();
        for count in [500usize, 2000, 10000] {
            let label = match count {
                500 => t!("overlays.500_lines"),
                2000 => t!("overlays.2000_lines"),
                _ => t!("overlays.10000_lines"),
            };
            let app = self.app.clone();
            tools = tools.child(
                FilterChip::new(format!("log-lines-{count}"), label)
                    .selected(max_lines == count)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        app.update(cx, |app, cx| {
                            app.logs.max_lines = count;
                            app.settings.log_window.max_lines = count;
                            app.trim_logs();
                            app.save_settings_silent(cx);
                            cx.notify();
                        });
                        this.notice = None;
                        cx.notify();
                    })),
            );
        }
        content = content.child(tools);

        // Display switches in a tonal card so labels and controls stay aligned.
        let mut switches = div()
            .flex()
            .flex_col()
            .gap(rem(SP8))
            .w_full()
            .p(rem(SP12))
            .rounded(RADIUS_CARD)
            .bg(color(ColorRole::SURFACE_CONTAINER_LOW));
        for (id, label_text, checked, tag) in [
            ("log-auto-scroll", t!("logs.auto_scroll"), auto_scroll, 0),
            ("log-wrap", t!("logs.wrap"), wrap, 1),
        ] {
            let app = self.app.clone();
            let switch = MaterialSwitch::new(id, label_text.clone())
                .show_label(false)
                .checked(checked)
                .on_change(cx.listener(move |this, value: &bool, _, cx| {
                    app.update(cx, |app, cx| {
                        match tag {
                            0 => {
                                app.logs.auto_scroll = *value;
                                app.settings.log_window.auto_scroll = *value;
                            }
                            _ => {
                                app.logs.wrap = *value;
                                app.settings.log_window.wrap_lines = *value;
                            }
                        }
                        app.save_settings_silent(cx);
                        cx.notify();
                    });
                    if tag == 0 && *value {
                        this.log_scroll.scroll_to_bottom();
                        this.last_line = None;
                    }
                    cx.notify();
                }));
            switches = switches.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(SP16))
                    .child(ui::label(label_text))
                    .child(switch),
            );
        }
        content = content.child(switches);

        let joined = lines.join("\n");
        let mut log_box = div()
            .id("log-lines-scroll")
            .flex()
            .flex_col()
            .gap(px(1.))
            .p(rem(SP8))
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.log_scroll)
            .rounded(RADIUS_CARD)
            .bg(color(ColorRole::SURFACE_CONTAINER_HIGHEST))
            .font_family(log_font)
            .text_size(rem(12.));
        if lines.is_empty() {
            log_box = log_box.child(ui::secondary(t!("logs.empty")));
        } else {
            for line in &lines {
                log_box = log_box.child(
                    div()
                        .when(!wrap, |d| d.whitespace_nowrap())
                        .when(wrap, |d| d.whitespace_normal())
                        .child(line.clone())
                        .into_any_element(),
                );
            }
        }
        content = content.child(log_box);

        if let Some(report) = &crash {
            let mut crash_box = div()
                .flex()
                .flex_col()
                .gap(rem(4.))
                .p(rem(SP12))
                .rounded(RADIUS_CARD)
                .bg(color(ColorRole::ERROR_CONTAINER))
                .child(
                    div()
                        .text_size(rem(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                        .child(t!(
                            "common.label_value",
                            label = (t!("crash.analysis")),
                            value = (report.cause.title())
                        )),
                )
                .child(
                    div()
                        .text_size(rem(13.))
                        .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                        .child(report.cause.explanation()),
                )
                .child(
                    div()
                        .text_size(rem(13.))
                        .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                        .child(t!(
                            "common.label_value",
                            label = (t!("crash.fix")),
                            value = (report.cause.solution())
                        )),
                );
            if !report.matched_line.is_empty() {
                crash_box = crash_box.child(
                    div()
                        .text_size(rem(11.))
                        .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                        .child(qelvo_core::logs::redact_patterns(&report.matched_line)),
                );
            }
            content = content.child(crash_box);
        }

        let export_field = text_field("log-export-field", &self.export_path, t!("logs.export_ph"));
        content = content.child(
            div()
                .flex()
                .items_end()
                .gap(rem(SP8))
                .w_full()
                .min_w_0()
                .child(div().flex_1().min_w(px(180.)).child(export_field))
                .child(
                    MaterialButton::new("log-export-browse")
                        .variant(ButtonVariant::Tonal)
                        .button_size(ButtonSize::Small)
                        .icon(crate::app::symbol("folder_open"))
                        .child(t!("common.browse"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.browse_export_path(window, cx);
                        })),
                ),
        );

        let default_target = if export_path.trim().is_empty() {
            self.app.read(cx).paths.logs_dir().join(format!(
                "qelvo-export-{}.log",
                qelvo_core::instances::now_millis()
            ))
        } else {
            PathBuf::from(export_path.trim())
        };
        let target_copy = default_target.clone();
        let joined_copy = joined.clone();
        let app = self.app.clone();
        let mut action_buttons = div().flex().gap(rem(SP8)).flex_wrap();
        action_buttons = action_buttons
            .child(
                MaterialButton::new("log-copy")
                    .variant(ButtonVariant::Text)
                    .icon(crate::app::symbol("content_copy"))
                    .child(t!("logs.copy"))
                    .on_click(cx.listener({
                        let joined_copy = joined_copy.clone();
                        move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(joined_copy.clone()));
                            this.notice = Some((t!("status.copied"), false));
                            cx.notify();
                        }
                    })),
            )
            .child(
                MaterialButton::new("log-export")
                    .variant(ButtonVariant::Outlined)
                    .child(t!("logs.export"))
                    .on_click(cx.listener({
                        let app = app.clone();
                        let target = default_target.clone();
                        let text = joined.clone();
                        move |this, _, _, cx| {
                            app.update(cx, |app, cx| {
                                app.export_log_task(
                                    target.clone(),
                                    text.clone(),
                                    "export_logs",
                                    cx,
                                );
                            });
                            this.notice = None;
                            cx.notify();
                        }
                    })),
            )
            .child(
                MaterialButton::new("log-export-threads")
                    .variant(ButtonVariant::Outlined)
                    .child(t!("logs.export_threads"))
                    .on_click(cx.listener({
                        let app = app.clone();
                        let target = target_copy.clone();
                        move |this, _, _, cx| {
                            app.update(cx, |app, cx| {
                                app.export_thread_stack(target.clone(), cx);
                            });
                            this.notice = None;
                            cx.notify();
                        }
                    })),
            );
        if crash.is_some() {
            let text = joined.clone();
            let app = app.clone();
            action_buttons = action_buttons.child(
                MaterialButton::new("log-export-crash")
                    .variant(ButtonVariant::Outlined)
                    .child(t!("crash.export"))
                    .on_click(cx.listener({
                        let app = app.clone();
                        let target = default_target.with_extension("crash.txt");
                        move |this, _, _, cx| {
                            app.update(cx, |app, cx| {
                                app.export_crash_task(target.clone(), text.clone(), cx);
                            });
                            this.notice = None;
                            cx.notify();
                        }
                    })),
            );
        }
        if running {
            action_buttons = action_buttons.child(
                MaterialButton::new("log-kill")
                    .variant(ButtonVariant::Filled)
                    .tone(ButtonTone::Danger)
                    .child(t!("logs.kill"))
                    .on_click(cx.listener({
                        move |this, _, _, cx| {
                            app.update(cx, |app, cx| {
                                app.runtime.send(Command::KillGame);
                                app.set_status(
                                    t!("overlays.requested_game_process_termination"),
                                    false,
                                    cx,
                                );
                            });
                            this.notice =
                                Some((t!("overlays.requested_game_process_termination"), false));
                            cx.notify();
                        }
                    })),
            );
        }
        content = content.child(action_buttons);

        if let Some(text) = supporting {
            content = content.child(ui::secondary(text));
        }

        content.into_any_element()
    }
}

impl Render for LogWindowView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Secondary windows start with GPUI's default 16px rem base. Match
        // the main window's overall UI scale (Material's 14px base times the
        // user's text-scale setting) so both windows render at the same level.
        let scale = self
            .app
            .read(cx)
            .settings
            .appearance
            .text_scale
            .clamp(0.5, 2.0);
        let rem_size = px(BASE_PX * scale);
        if window.rem_size() != rem_size {
            window.set_rem_size(rem_size);
        }
        let title_bar = self.render_title_bar(window);
        let content = self.render_content(cx);

        let mut root = div()
            .id("qelvo-log-window")
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .text_color(color(ColorRole::ON_SURFACE))
            .font_family("Google Sans")
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, _| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                }
            }))
            .child(title_bar)
            .child(content);

        if let Some((message, is_error)) = self.notice.clone() {
            let weak = cx.weak_entity();
            let close = move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.notice = None;
                    cx.notify();
                });
            };
            let snack = Snackbar::new(
                "qelvo-log-status",
                if is_error {
                    t!("common.error_detail", error = (message))
                } else {
                    message
                },
            )
            .open(true)
            .duration(SnackbarDuration::Short)
            .position(SnackbarPosition::Center)
            .close(t!("common.close"), {
                let weak = cx.weak_entity();
                move |_, _window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.notice = None;
                        cx.notify();
                    });
                    let _ = cx;
                }
            })
            .on_dismiss(close);
            root = root.child(snack);
        }

        root
    }
}

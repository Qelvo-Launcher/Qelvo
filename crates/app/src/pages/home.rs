//! Home page: clean hero area with one primary launch action.

use crate::app::AppView;
use crate::i18n as t;
use crate::nav::*;
use crate::pages::scroll_page;
use crate::state::JobState;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::settings::BackgroundSetting;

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
        let background = self.settings.appearance.background.clone();
        let opacity = self.settings.appearance.opacity.clamp(0.2, 1.0);
        let width = f32::from(window.viewport_size().width);

        let mut background_layer = div().absolute().inset_0();
        if let BackgroundSetting::Image(path) = &background {
            if path.is_file() {
                background_layer = background_layer
                    .child(
                        img(path.clone())
                            .absolute()
                            .inset_0()
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .opacity(opacity),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(color(ColorRole::SURFACE).opacity(0.55)),
                    );
            }
        } else if let BackgroundSetting::Solid(_) = &background {
            background_layer = background_layer.child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(color(ColorRole::SURFACE_CONTAINER_LOW)),
            );
        }

        let mut body = div()
            .flex()
            .flex_col()
            .gap(rem(16.))
            .w_full()
            .max_w(px(960.))
            .min_h(px(420.))
            .justify_between()
            .p(rem(24.))
            .rounded(RADIUS_HERO)
            .bg(color(ColorRole::SURFACE_CONTAINER_LOW).opacity(0.86));

        // Top: current account + instance summary.
        let account_line = match &account {
            Some(acc) => format!(
                "{} · {}（{}）",
                t::HOME_CURRENT_ACCOUNT,
                acc.username,
                acc.kind_label()
            ),
            None => format!("{} · {}", t::HOME_CURRENT_ACCOUNT, t::HOME_NO_ACCOUNT),
        };
        let instance_line = match &instance {
            Some(inst) => format!("{} · {}", t::HOME_CURRENT_INSTANCE, inst.name),
            None => format!("{} · {}", t::HOME_CURRENT_INSTANCE, t::HOME_NO_INSTANCE),
        };
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(rem(6.))
                .child(
                    div()
                        .text_size(rem(34.))
                        .line_height(rem(42.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color(ColorRole::ON_SURFACE))
                        .child(t::APP_NAME),
                )
                .child(
                    div()
                        .text_size(rem(14.))
                        .text_color(color(ColorRole::ON_SURFACE_VARIANT))
                        .child(t::APP_TAGLINE),
                )
                .child(
                    div()
                        .mt(rem(12.))
                        .flex()
                        .gap(rem(12.))
                        .flex_wrap()
                        .child(ui::secondary(account_line))
                        .child(ui::secondary(instance_line)),
                ),
        );

        if account.is_none() || instance.is_none() {
            body = body.child(ui::info_box("home-first-run", t::HOME_EMPTY_HINT));
        }
        if running {
            body = body.child(ui::info_box("home-running", t::HOME_RUNNING_HINT));
        }
        if let Some((fraction, title)) = &active_job {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(6.))
                    .child(ui::secondary(format!("{}：{title}", t::HOME_DOWNLOADING)))
                    .child(linear_progress(
                        "home-job-progress",
                        t::HOME_DOWNLOADING,
                        Some(*fraction),
                        px(6.),
                        false,
                        window,
                        cx,
                    )),
            );
        }

        // Bottom-right primary action, the only visual focus of the page.
        let action_label = if running {
            t::HOME_RUNNING
        } else if active_job.is_some() {
            t::HOME_DOWNLOADING
        } else if account.is_none() {
            t::HOME_LOGIN
        } else if instance.is_none() {
            t::HOME_INSTALL_GAME
        } else {
            t::HOME_LAUNCH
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
        let launch_button = MaterialButton::new("home-primary-action")
            .variant(ButtonVariant::Filled)
            .button_size(ButtonSize::ExtraLarge)
            .icon(crate::app::symbol(action_icon))
            .child(action_label)
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.logs.game_running {
                    this.show_log_dialog = true;
                    cx.notify();
                } else if this.selected_account().is_none() {
                    this.navigate(Page::Accounts, cx);
                } else if this.selected_instance().is_none() {
                    this.navigate(Page::Download(DownloadTab::Game), cx);
                } else {
                    this.launch_selected(cx);
                }
            }));
        let switch_button = MaterialButton::new("home-switch-instance")
            .variant(ButtonVariant::Tonal)
            .icon(crate::app::symbol("swap_horiz"))
            .child(t::HOME_SWITCH_INSTANCE)
            .on_click(cx.listener(|this, _, _, cx| {
                this.navigate(Page::Instances, cx);
            }));
        let mut actions = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(rem(12.))
            .w_full();
        if running {
            actions = actions.child(
                MaterialButton::new("home-open-log")
                    .variant(ButtonVariant::Outlined)
                    .icon(crate::app::symbol("terminal"))
                    .child(t::HOME_OPEN_LOG)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_log_dialog = true;
                        cx.notify();
                    })),
            );
        }
        actions = actions.child(switch_button).child(launch_button);
        body = body.child(actions);

        let content = if width < 520. {
            div()
                .size_full()
                .flex()
                .flex_col()
                .justify_end()
                .p(rem(12.))
                .child(body)
        } else {
            div()
                .size_full()
                .flex()
                .flex_col()
                .justify_end()
                .items_end()
                .p(rem(24.))
                .child(body)
        };

        div()
            .relative()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .bg(color(ColorRole::SURFACE))
            .child(background_layer)
            .child(scroll_page("home-scroll", handle, content))
            .into_any_element()
    }
}

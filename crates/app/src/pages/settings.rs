//! Launcher settings page: global presets, Java management, general options,
//! appearance/theme packs, download/proxy configuration and help/about tabs.

use crate::app::{AppView, symbol};
use crate::components::{
    ItemRow, SettingOption, dropdown_row, expandable_row, form_tile, leading_icon, raw_tile,
    section_group, section_rows, set_settings_open, switch_row, toggle_settings_open,
};
use crate::nav::*;
use crate::pages::{BrowseRequest, browse_button_for, text_field};
use crate::runtime::Command;
use crate::t;
use crate::theme;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::download::CancellationToken;
use qelvo_core::settings::{
    AddonSource, BackgroundSetting, DownloadSource, ProxyMode, ThemeColorSetting, ThemeColorStyle,
    ThemeModeSetting, UpdateChannel,
};
use std::path::PathBuf;

fn parse_seed(text: &str) -> Option<u32> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(t, 16).ok().map(|v| v & 0x00ff_ffff)
}

fn format_seed(seed: u32) -> String {
    format!("#{:06X}", seed & 0x00ff_ffff)
}

fn fallback_java_major(mc_version: &str) -> u32 {
    let v = mc_version.trim();
    let mut parts = v.split('.');
    if parts.next() == Some("1") {
        let minor = parts
            .next()
            .and_then(|p| p.parse::<u32>().ok())
            .unwrap_or(0);
        let patch = parts
            .next()
            .and_then(|p| p.split(['-', '+']).next())
            .and_then(|p| p.parse::<u32>().ok())
            .unwrap_or(0);
        return match (minor, patch) {
            (m, p) if m > 20 || (m == 20 && p >= 5) => 21,
            (m, _) if m >= 18 => 17,
            (17, _) => 16,
            _ => 8,
        };
    }
    if v.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        21
    } else {
        17
    }
}

fn seed_invalid_hint() -> String {
    t!("settings.seed_color_must_be_rrggbb_or")
}

fn update_channel_label(channel: UpdateChannel) -> String {
    match channel {
        UpdateChannel::Stable => t!("settings.update_channel_stable"),
        UpdateChannel::Development => t!("settings.update_channel_development"),
    }
}

impl AppView {
    fn settings_scroll(&mut self, cx: &mut Context<Self>, column: Div) -> AnyElement {
        let handle = self.scroll_handle("settings");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            // Transparent root: the floating content panel behind provides the surface.
            .child(crate::pages::scroll_page("settings", handle, content))
            .into_any_element()
    }

    pub fn render_settings(
        &mut self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match tab {
            SettingsTab::GlobalGame => self.render_settings_global_game(window, cx),
            SettingsTab::Java => self.render_settings_java(cx),
            SettingsTab::General => self.render_settings_general(window, cx),
            SettingsTab::Appearance => self.render_settings_appearance(window, cx),
            SettingsTab::Download => self.render_settings_download(cx),
            SettingsTab::Help => self.render_settings_help(cx),
            SettingsTab::Feedback => self.render_settings_feedback(cx),
            SettingsTab::About => self.render_settings_about(cx),
        }
    }

    // ------------------------------------------------------------------
    // Java management
    // ------------------------------------------------------------------

    fn add_java_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.inputs.text("settings_java_add", cx).trim().to_string();
        if raw.is_empty() {
            self.set_status(t!("settings.enter_a_java_executable_or_java"), true, cx);
            return;
        }
        self.inputs.clear("settings_java_add", window, cx);
        self.ui.java_add_status = None;
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "java_add".into(),
            task: Box::new(move || {
                let p = PathBuf::from(&raw);
                if !p.exists() {
                    anyhow::bail!(
                        "{}",
                        t!("settings.path_does_not_exist", arg0 = (p.display()))
                    );
                }
                let java = qelvo_core::java::probe_java(&p, &t!("settings.manual_add"))
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "{}",
                            t!(
                                "settings.failed_to_parse_java_version",
                                arg0 = (p.display())
                            )
                        )
                    })?;
                Ok(serde_json::to_string(&java)?)
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn download_java_runtime(&mut self, major: u32, cx: &mut Context<Self>) {
        let cancel = CancellationToken::new();
        let paths = self.paths.clone();
        let http = self.http();
        let options = self.download_options();
        let paths_r = paths.clone();
        let http_r = http.clone();
        let options_r = options.clone();
        let retry: Box<dyn Fn(u64, CancellationToken) -> Command> =
            Box::new(move |new_id, cancel| Command::DownloadJava {
                id: new_id,
                major,
                paths: paths_r.clone(),
                http: http_r.clone(),
                options: options_r.clone(),
                cancel,
            });
        let cancel_cmd = cancel.clone();
        let id = self.start_job(
            t!("settings.download_java_runtime", major = (major)),
            cancel,
            Some(retry),
            None,
            cx,
        );
        self.ui.loader_loading = true;
        self.pending_refreshes += 1;
        self.runtime.send(Command::DownloadJava {
            id,
            major,
            paths,
            http,
            options,
            cancel: cancel_cmd,
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn render_settings_java(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();
        if let Some(status) = self.ui.java_add_status.clone() {
            column = column.child(ui::info_box("settings-java-status", status));
        }
        if let Some(warning) = self.secrets.warning_message() {
            column = column.child(ui::warning_box("settings-java-keyring", warning));
        }

        let selected_instance = self.selected_instance().cloned();
        let mc_version = selected_instance
            .as_ref()
            .map(|i| i.base_version.clone())
            .unwrap_or_else(|| "1.20.1".into());
        let (major, major_source) = match selected_instance.as_ref().and_then(|inst| {
            self.required_java_major_for_instance(inst)
                .map(|m| (m, inst.base_version.clone()))
        }) {
            Some((major, version)) => (
                major,
                t!(
                    "settings.version_json_javaversion_majorversion_for_version",
                    version = (version)
                ),
            ),
            None => (
                fallback_java_major(&mc_version),
                t!(
                    "settings.reference_value_for_version_version_json",
                    mc_version = (mc_version)
                ),
            ),
        };

        let refresh_button = MaterialButton::new("settings-java-refresh")
            .variant(ButtonVariant::Filled)
            .icon(symbol("refresh"))
            .disabled(self.java_loading)
            .child(if self.java_loading {
                t!("common.loading").to_string()
            } else {
                t!("settings.java_refresh").to_string()
            })
            .on_click(cx.listener(|this, _, _, cx| this.refresh_java(cx)));
        let add_field = div().flex_1().min_w(px(220.)).child(text_field(
            "settings-java-add-field",
            self.inputs.entity("settings_java_add"),
            t!("settings.java_add_ph"),
        ));
        let add_button = MaterialButton::new("settings-java-add-button")
            .variant(ButtonVariant::Tonal)
            .icon(symbol("add"))
            .child(t!("common.add"))
            .on_click(cx.listener(|this, _, window, cx| this.add_java_path(window, cx)));
        let download_button = MaterialButton::new("settings-java-download")
            .variant(ButtonVariant::Tonal)
            .icon(symbol("download"))
            .disabled(self.ui.loader_loading)
            .child(t!("settings.java_download_button"))
            .on_click(cx.listener(move |this, _, _, cx| this.download_java_runtime(major, cx)));

        let tools_tiles = vec![
            raw_tile(
                "settings-java-refresh-tile",
                div()
                    .flex()
                    .items_center()
                    .gap(rem(theme::SP12))
                    .flex_wrap()
                    .child(refresh_button),
            ),
            form_tile(
                "settings-java-add-tile",
                t!("settings.java_add"),
                None,
                div()
                    .flex()
                    .items_end()
                    .gap(rem(theme::SP8))
                    .flex_wrap()
                    .child(add_field)
                    .child(browse_button_for(
                        "settings-java-add-browse",
                        "settings_java_add",
                        BrowseRequest::file(),
                        cx,
                    ))
                    .child(add_button),
            ),
            form_tile(
                "settings-java-download-tile",
                t!("settings.java_download"),
                Some(t!(
                    "settings.recommended_java_source_downloads_come_from",
                    major = (major),
                    major_source = (major_source)
                )),
                div()
                    .flex()
                    .items_center()
                    .gap(rem(theme::SP12))
                    .flex_wrap()
                    .child(download_button)
                    .child(ui::secondary(t!(
                        "settings.downloaded_runtimes_are_stored_in_the"
                    ))),
            ),
        ];
        column = column.child(section_group(t!("settings.java"), tools_tiles));

        let java_list = self.settings.java_installations.clone();
        if java_list.is_empty() {
            column = column.child(section_rows(
                t!("settings.java_detected"),
                vec![
                    ItemRow::new("settings-java-empty", t!("settings.java_empty"))
                        .leading(leading_icon("coffee", false)),
                ],
            ));
        } else {
            let mut rows = Vec::new();
            for (index, java) in java_list.into_iter().enumerate() {
                let path = java.path.clone();
                let disabled = java.disabled;
                let path_toggle = path.clone();
                let path_remove = path.clone();
                let mut meta = t!(
                    "settings.java_meta",
                    version = (java.version_string),
                    major = (java.major_version),
                    vendor = (java.vendor),
                    arch = (java.arch),
                    source = (java.source)
                );
                if disabled {
                    meta.push_str(&t!("settings.disabled"));
                }
                let toggle = MaterialButton::new(("settings-java-toggle", index))
                    .variant(ButtonVariant::Tonal)
                    .button_size(ButtonSize::Small)
                    .child(if disabled {
                        t!("settings.java_enable").to_string()
                    } else {
                        t!("settings.java_disable").to_string()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(item) = this
                            .settings
                            .java_installations
                            .iter_mut()
                            .find(|j| j.path == path_toggle)
                        {
                            item.disabled = !item.disabled;
                        }
                        this.save_settings_silent(cx);
                        cx.notify();
                    }));
                let remove = MaterialButton::new(("settings-java-remove", index))
                    .variant(ButtonVariant::Text)
                    .tone(ButtonTone::Danger)
                    .button_size(ButtonSize::Small)
                    .child(t!("settings.java_remove"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings
                            .java_installations
                            .retain(|j| j.path != path_remove);
                        this.save_settings_silent(cx);
                        this.set_status(t!("settings.java_removed_from_the_list_files"), false, cx);
                        cx.notify();
                    }));
                rows.push(
                    ItemRow::new(
                        ElementId::Name(format!("settings-java-{index}").into()),
                        path.display().to_string(),
                    )
                    .supporting(format!(
                        "{}\n{}",
                        meta,
                        t!("settings.disable_remove_only_affects_launcher_records")
                    ))
                    .leading(leading_icon("coffee", false))
                    .trailing(
                        div()
                            .flex()
                            .items_center()
                            .gap(rem(4.))
                            .child(toggle)
                            .child(remove),
                    ),
                );
            }
            column = column.child(section_rows(t!("settings.java_detected"), rows));
        }
        self.settings_scroll(cx, column)
    }

    // ------------------------------------------------------------------
    // General
    // ------------------------------------------------------------------

    fn export_launcher_logs(&mut self, cx: &mut Context<Self>) {
        let raw = self
            .inputs
            .text("settings_export_logs", cx)
            .trim()
            .to_string();
        let target = if raw.is_empty() {
            self.paths.logs_dir().join("qelvo-export.log")
        } else {
            PathBuf::from(raw)
        };
        let lines = self.logs.lines.join("\n");
        let crash_text = self.logs.crash.as_ref().map(|report| {
            let mut out = String::new();
            out.push_str(&t!("settings.crash_cause", arg0 = (report.cause.title())));
            out.push_str(&t!(
                "overlays.explanation",
                arg0 = (report.cause.explanation())
            ));
            out.push_str(&t!("overlays.solution", arg0 = (report.cause.solution())));
            if !report.matched_line.is_empty() {
                out.push_str(&t!("overlays.matched_line", arg0 = (report.matched_line)));
            }
            out.push_str(&t!("settings.excerpt", arg0 = (report.excerpt.join("\n"))));
            out
        });
        let version = env!("CARGO_PKG_VERSION").to_string();
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "export_logs".into(),
            task: Box::new(move || {
                if let Some(parent) = target.parent()
                    && !parent.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out = String::new();
                out.push_str(&t!(
                    "settings.qelvo_launcher_log_export",
                    version = (version)
                ));
                out.push_str(&t!(
                    "settings.platform",
                    arg0 = (std::env::consts::OS),
                    arg1 = (std::env::consts::ARCH)
                ));
                if let Some(crash) = crash_text {
                    out.push_str(&crash);
                    out.push('\n');
                }
                out.push_str(&t!("settings.log_redacted_again_before_export"));
                out.push_str(&lines);
                let safe = qelvo_core::logs::redact_patterns(&out);
                qelvo_core::hash::atomic_write(&target, safe.as_bytes())?;
                Ok(target.to_string_lossy().into_owned())
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn render_settings_general(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

        // Interface language: native names are always shown in their own
        // language so users can find their way back regardless of the active
        // locale.
        let current_language = crate::i18n::normalize_language(&self.settings.language);
        let language_open = self.ui.settings_open.as_deref() == Some("settings-language");
        let mut language_options = Vec::new();
        for tag in crate::i18n::LANGUAGES {
            let tag = *tag;
            let label = crate::i18n::language_native_name(tag);
            let tag_value = tag.to_string();
            language_options.push(SettingOption::new(
                label,
                current_language == tag,
                cx.listener(move |this, _, _, cx| {
                    this.settings.language = tag_value.clone();
                    crate::i18n::set_language(&tag_value);
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        let language_tile = dropdown_row(
            "settings-language",
            Some("language"),
            t!("settings.language"),
            None,
            crate::i18n::language_native_name(current_language),
            language_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-language", *open);
                cx.notify();
            }),
            language_options,
        );
        column = column.child(section_group(t!("settings.language"), vec![language_tile]));

        // Updates.
        let mut update_tiles = Vec::new();
        update_tiles.push(switch_row(
            "settings-check-updates",
            t!("settings.check_for_updates_on_startup"),
            None,
            self.settings.check_updates,
            cx.listener(|this, value: &bool, _, cx| {
                this.settings.check_updates = *value;
                this.save_settings_silent(cx);
                if *value {
                    this.set_status(t!("diagnostics.update_blocked"), true, cx);
                }
                cx.notify();
            }),
        ));
        let current_channel = self.settings.update_channel;
        let channel_open = self.ui.settings_open.as_deref() == Some("settings-update-channel");
        let mut channel_options = Vec::new();
        for channel in [UpdateChannel::Stable, UpdateChannel::Development] {
            channel_options.push(SettingOption::new(
                update_channel_label(channel),
                current_channel == channel,
                cx.listener(move |this, _, _, cx| {
                    this.settings.update_channel = channel;
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        update_tiles.push(dropdown_row(
            "settings-update-channel",
            Some("update"),
            t!("settings.update_channel"),
            None,
            update_channel_label(current_channel),
            channel_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-update-channel", *open);
                cx.notify();
            }),
            channel_options,
        ));
        update_tiles.push(switch_row(
            "settings-accept-preview",
            t!("settings.accept_preview_update"),
            None,
            self.settings.accept_preview_update,
            cx.listener(|this, value: &bool, _, cx| {
                this.settings.accept_preview_update = *value;
                this.save_settings_silent(cx);
                cx.notify();
            }),
        ));
        update_tiles.push(switch_row(
            "settings-auto-update-dialog",
            t!("settings.disable_auto_show_update_dialog"),
            None,
            self.settings.disable_auto_show_update_dialog,
            cx.listener(|this, value: &bool, _, cx| {
                this.settings.disable_auto_show_update_dialog = *value;
                this.save_settings_silent(cx);
                cx.notify();
            }),
        ));
        update_tiles.push(
            ItemRow::new("settings-check-updates-row", t!("settings.updates"))
                .trailing(
                    MaterialButton::new("settings-check-updates-button")
                        .variant(ButtonVariant::Text)
                        .button_size(ButtonSize::Small)
                        .icon(symbol("update"))
                        .child(t!("manage.content_check_updates"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_status(t!("diagnostics.update_blocked"), true, cx);
                        })),
                )
                .into_tile(),
        );
        column = column.child(section_group(t!("settings.updates"), update_tiles));

        // Other behavior.
        column = column.child(section_group(
            t!("settings.other"),
            vec![switch_row(
                "settings-disable-april-fools",
                t!("settings.disable_april_fools"),
                None,
                self.settings.disable_april_fools,
                cx.listener(|this, value: &bool, _, cx| {
                    this.settings.disable_april_fools = *value;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            )],
        ));

        // Logs.
        let logs_dir = self.paths.logs_dir();
        let export_logs_open = self.ui.settings_open.as_deref() == Some("settings-export-logs");
        let log_tiles = vec![
            ItemRow::new("settings-open-logs-row", t!("settings.open_logs_folder"))
                .leading(leading_icon("folder_open", false))
                .trailing(
                    MaterialButton::new("settings-open-logs-button")
                        .variant(ButtonVariant::Text)
                        .button_size(ButtonSize::Small)
                        .icon(symbol("folder_open"))
                        .child(t!("common.open"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_path_task(logs_dir.clone(), cx);
                        })),
                )
                .into_tile(),
            expandable_row(
                "settings-export-logs",
                None,
                t!("settings.export_logs"),
                None,
                None,
                export_logs_open,
                cx.listener(|this, _, _, cx| {
                    toggle_settings_open(&mut this.ui.settings_open, "settings-export-logs");
                    cx.notify();
                }),
                div()
                    .flex()
                    .items_end()
                    .gap(rem(theme::SP8))
                    .flex_wrap()
                    .w_full()
                    .child(div().flex_1().min_w(px(220.)).child(text_field(
                        "settings-export-logs-field",
                        self.inputs.entity("settings_export_logs"),
                        t!("settings.export_logs_ph"),
                    )))
                    .child(browse_button_for(
                        "settings-export-logs-browse",
                        "settings_export_logs",
                        BrowseRequest::save().filter(t!("common.browse_filter_log"), &["log"]),
                        cx,
                    ))
                    .child(
                        MaterialButton::new("settings-export-logs-button")
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .icon(symbol("download"))
                            .child(t!("settings.export_logs_button"))
                            .on_click(cx.listener(|this, _, _, cx| this.export_launcher_logs(cx))),
                    ),
            ),
        ];
        column = column.child(section_group(t!("settings.logs"), log_tiles));
        if let Some(path) = &self.ui.selected_log_export {
            column = column.child(ui::success_box(
                "settings-export-logs-last",
                t!("settings.last_export", path = (path)),
            ));
        }
        self.settings_scroll(cx, column)
    }

    // ------------------------------------------------------------------
    // Appearance
    // ------------------------------------------------------------------

    fn render_settings_appearance(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.ui.settings_appearance_loaded {
            let appearance = self.settings.appearance.clone();
            let seed = match &appearance.theme_color {
                ThemeColorSetting::Custom(seed) => format_seed(*seed),
                _ => match &appearance.background {
                    BackgroundSetting::Solid(seed) => format_seed(*seed),
                    _ => String::new(),
                },
            };
            self.inputs.set("settings_seed", seed, window, cx);
            let bg = match &appearance.background {
                BackgroundSetting::Image(path) => path.to_string_lossy().into_owned(),
                _ => String::new(),
            };
            self.inputs.set("settings_bg_image", bg, window, cx);
            self.inputs.set(
                "settings_opacity",
                format!("{:.2}", appearance.opacity),
                window,
                cx,
            );
            self.inputs.set(
                "settings_font",
                appearance.font_family.clone().unwrap_or_default(),
                window,
                cx,
            );
            self.inputs.set(
                "settings_log_font",
                appearance.log_font_family.clone().unwrap_or_default(),
                window,
                cx,
            );
            self.ui.settings_appearance_loaded = true;
        }
        let appearance = self.settings.appearance.clone();
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

        // ---- Theme ----
        let mut theme_tiles = Vec::new();

        let mode_open = self.ui.settings_open.as_deref() == Some("settings-theme-mode");
        let mut mode_options = Vec::new();
        for mode in [
            ThemeModeSetting::System,
            ThemeModeSetting::Light,
            ThemeModeSetting::Dark,
        ] {
            mode_options.push(SettingOption::new(
                mode_label(mode),
                appearance.theme_mode == mode,
                cx.listener(move |this, _, _, cx| {
                    this.settings.appearance.theme_mode = mode;
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    this.ui.settings_appearance_loaded = false;
                    cx.notify();
                }),
            ));
        }
        theme_tiles.push(dropdown_row(
            "settings-theme-mode",
            Some("brightness_6"),
            t!("settings.theme_mode"),
            None,
            mode_label(appearance.theme_mode),
            mode_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-theme-mode", *open);
                cx.notify();
            }),
            mode_options,
        ));

        let custom_seed = match &appearance.theme_color {
            ThemeColorSetting::Custom(seed) => Some(*seed),
            _ => parse_seed(&self.inputs.text("settings_seed", cx)),
        };
        let color_open = self.ui.settings_open.as_deref() == Some("settings-theme-color");
        let mut color_options = Vec::new();
        for (label, color) in [
            (
                t!("settings.theme_color_default"),
                ThemeColorSetting::Default,
            ),
            (
                t!("settings.theme_mode_system"),
                ThemeColorSetting::FollowSystem,
            ),
            (
                t!("settings.theme_color_custom"),
                ThemeColorSetting::Custom(custom_seed.unwrap_or(theme::DEFAULT_CUSTOM_SEED)),
            ),
            (
                t!("settings.theme_color_background"),
                ThemeColorSetting::FollowBackground,
            ),
        ] {
            let selected = match (&appearance.theme_color, &color) {
                (ThemeColorSetting::Custom(_), ThemeColorSetting::Custom(_)) => true,
                (a, b) => a == b,
            };
            let color_value = color.clone();
            color_options.push(SettingOption::new(
                label,
                selected,
                cx.listener(move |this, _, _, cx| {
                    match color_value.clone() {
                        ThemeColorSetting::Custom(_) => {
                            let text = this.inputs.text("settings_seed", cx);
                            match parse_seed(&text) {
                                Some(seed) => {
                                    this.settings.appearance.theme_color =
                                        ThemeColorSetting::Custom(seed);
                                    this.save_settings_silent(cx);
                                }
                                None => {
                                    this.set_status(seed_invalid_hint(), true, cx);
                                }
                            }
                        }
                        other => {
                            this.settings.appearance.theme_color = other;
                            this.save_settings_silent(cx);
                        }
                    }
                    this.ui.settings_open = None;
                    cx.notify();
                }),
            ));
        }
        theme_tiles.push(dropdown_row(
            "settings-theme-color",
            Some("palette"),
            t!("settings.theme_color"),
            None,
            theme_color_label(&appearance.theme_color),
            color_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-theme-color", *open);
                cx.notify();
            }),
            color_options,
        ));

        let seed_summary = match &appearance.theme_color {
            ThemeColorSetting::Custom(seed) => format_seed(*seed),
            _ => String::new(),
        };
        let seed_open = self.ui.settings_open.as_deref() == Some("settings-seed");
        theme_tiles.push(expandable_row(
            "settings-seed",
            None,
            t!("settings.theme_color_custom"),
            None,
            (!seed_summary.is_empty()).then_some(seed_summary),
            seed_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-seed");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().flex_1().min_w(px(180.)).child(text_field(
                    "settings-seed-field",
                    self.inputs.entity("settings_seed"),
                    t!("settings.theme_seed_ph"),
                )))
                .child(
                    MaterialButton::new("settings-seed-apply")
                        .variant(ButtonVariant::Tonal)
                        .button_size(ButtonSize::Small)
                        .icon(symbol("palette"))
                        .child(t!("settings.apply_seed"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            let text = this.inputs.text("settings_seed", cx);
                            match parse_seed(&text) {
                                Some(seed) => {
                                    this.settings.appearance.theme_color =
                                        ThemeColorSetting::Custom(seed);
                                    this.save_settings_silent(cx);
                                    this.inputs
                                        .set("settings_seed", format_seed(seed), window, cx);
                                    this.set_status(
                                        t!(
                                            "settings.theme_seed_color_applied",
                                            arg0 = (format_seed(seed))
                                        ),
                                        false,
                                        cx,
                                    );
                                    this.ui.settings_open = None;
                                }
                                None => {
                                    this.set_status(seed_invalid_hint(), true, cx);
                                }
                            }
                            cx.notify();
                        })),
                ),
        ));

        let style_open = self.ui.settings_open.as_deref() == Some("settings-theme-style");
        let mut style_options = Vec::new();
        for style in [
            ThemeColorStyle::TonalSpot,
            ThemeColorStyle::Fidelity,
            ThemeColorStyle::Vibrant,
            ThemeColorStyle::Expressive,
            ThemeColorStyle::Neutral,
            ThemeColorStyle::Monochrome,
        ] {
            style_options.push(SettingOption::new(
                style_label(style),
                appearance.theme_color_style == style,
                cx.listener(move |this, _, _, cx| {
                    this.settings.appearance.theme_color_style = style;
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        theme_tiles.push(dropdown_row(
            "settings-theme-style",
            None,
            t!("settings.theme_color_style"),
            None,
            style_label(appearance.theme_color_style),
            style_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-theme-style", *open);
                cx.notify();
            }),
            style_options,
        ));
        column = column.child(section_group(t!("settings.theme"), theme_tiles));

        // ---- Background ----
        let mut bg_tiles = Vec::new();
        let bg_open = self.ui.settings_open.as_deref() == Some("settings-background");
        let mut bg_options = Vec::new();
        for (label, kind) in [
            (t!("settings.theme_color_default"), 0usize),
            (t!("settings.background_solid"), 1usize),
            (t!("settings.background_image"), 2usize),
        ] {
            let selected = matches!(
                (&appearance.background, kind),
                (BackgroundSetting::Default, 0)
                    | (BackgroundSetting::Solid(_), 1)
                    | (BackgroundSetting::Image(_), 2)
            );
            bg_options.push(SettingOption::new(
                label,
                selected,
                cx.listener(move |this, _, window, cx| {
                    match kind {
                        0 => {
                            this.settings.appearance.background = BackgroundSetting::Default;
                            this.save_settings_silent(cx);
                        }
                        1 => {
                            let text = this.inputs.text("settings_seed", cx);
                            let seed = parse_seed(&text).unwrap_or(theme::DEFAULT_CUSTOM_SEED);
                            this.settings.appearance.background = BackgroundSetting::Solid(seed);
                            this.inputs
                                .set("settings_seed", format_seed(seed), window, cx);
                            this.save_settings_silent(cx);
                        }
                        _ => {
                            let text = this.inputs.text("settings_bg_image", cx);
                            let raw = text.trim();
                            if raw.is_empty() {
                                this.set_status(
                                    t!("settings.enter_a_background_image_path_first"),
                                    true,
                                    cx,
                                );
                            } else if !PathBuf::from(raw).is_file() {
                                this.set_status(
                                    t!("settings.background_image_does_not_exist", raw = (raw)),
                                    true,
                                    cx,
                                );
                            } else {
                                this.settings.appearance.background =
                                    BackgroundSetting::Image(PathBuf::from(raw));
                                this.save_settings_silent(cx);
                            }
                        }
                    }
                    this.ui.settings_open = None;
                    cx.notify();
                }),
            ));
        }
        bg_tiles.push(dropdown_row(
            "settings-background",
            Some("image"),
            t!("settings.background"),
            None,
            background_label(&appearance.background),
            bg_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-background", *open);
                cx.notify();
            }),
            bg_options,
        ));
        let bg_image_open = self.ui.settings_open.as_deref() == Some("settings-bg-image");
        bg_tiles.push(expandable_row(
            "settings-bg-image",
            None,
            t!("settings.background_image"),
            None,
            None,
            bg_image_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-bg-image");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().flex_1().min_w(px(220.)).child(text_field(
                    "settings-bg-field",
                    self.inputs.entity("settings_bg_image"),
                    t!("settings.background_image_ph"),
                )))
                .child(browse_button_for(
                    "settings-bg-browse",
                    "settings_bg_image",
                    BrowseRequest::file().filter(
                        t!("common.browse_filter_images"),
                        &["png", "jpg", "jpeg", "webp", "bmp", "gif"],
                    ),
                    cx,
                ))
                .child(
                    MaterialButton::new("settings-bg-apply")
                        .variant(ButtonVariant::Tonal)
                        .button_size(ButtonSize::Small)
                        .child(t!("settings.apply_background"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let raw = this.inputs.text("settings_bg_image", cx);
                            let raw = raw.trim();
                            if raw.is_empty() {
                                this.set_status(
                                    t!("settings.enter_a_background_image_path_first"),
                                    true,
                                    cx,
                                );
                            } else if !PathBuf::from(raw).is_file() {
                                this.set_status(
                                    t!("settings.background_image_does_not_exist", raw = (raw)),
                                    true,
                                    cx,
                                );
                            } else {
                                this.settings.appearance.background =
                                    BackgroundSetting::Image(PathBuf::from(raw));
                                this.save_settings_silent(cx);
                                this.set_status(t!("settings.background_applied"), false, cx);
                                this.ui.settings_open = None;
                            }
                            cx.notify();
                        })),
                ),
        ));
        column = column.child(section_group(t!("settings.background"), bg_tiles));

        // ---- Window transparency ----
        let mut transparency_tiles = Vec::new();
        transparency_tiles.push(switch_row(
            "settings-titlebar-transparent",
            t!("settings.title_bar_transparent"),
            None,
            appearance.title_bar_transparent,
            cx.listener(|this, value: &bool, _, cx| {
                this.settings.appearance.title_bar_transparent = *value;
                this.save_settings_silent(cx);
                cx.notify();
            }),
        ));
        transparency_tiles.push(switch_row(
            "settings-window-transparent",
            t!("settings.window_transparent"),
            None,
            appearance.window_transparent,
            cx.listener(|this, value: &bool, _, cx| {
                this.settings.appearance.window_transparent = *value;
                this.save_settings_silent(cx);
                cx.notify();
            }),
        ));
        let opacity_open = self.ui.settings_open.as_deref() == Some("settings-opacity");
        transparency_tiles.push(expandable_row(
            "settings-opacity",
            Some("opacity"),
            t!("settings.opacity"),
            None,
            Some(t!(
                "settings.current",
                arg0 = (appearance.opacity * 100.0) : {:.0}
            )),
            opacity_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-opacity");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().w(px(140.)).child(text_field(
                    "settings-opacity-field",
                    self.inputs.entity("settings_opacity"),
                    t!("settings.opacity"),
                )))
                .child(
                    MaterialButton::new("settings-opacity-apply")
                        .variant(ButtonVariant::Tonal)
                        .button_size(ButtonSize::Small)
                        .child(t!("common.apply"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let text = this.inputs.text("settings_opacity", cx);
                            match text.trim().parse::<f32>() {
                                Ok(value) if (0.2..=1.0).contains(&value) => {
                                    this.settings.appearance.opacity = value;
                                    this.save_settings_silent(cx);
                                    this.set_status(t!("settings.opacity_saved"), false, cx);
                                    this.ui.settings_open = None;
                                }
                                _ => this.set_status(
                                    t!("settings.opacity_must_be_a_decimal_between"),
                                    true,
                                    cx,
                                ),
                            }
                            cx.notify();
                        })),
                ),
        ));
        column = column.child(section_group(
            t!("settings.window_transparency"),
            transparency_tiles,
        ));

        // ---- Typography ----
        let mut typography_tiles = Vec::new();
        let scale_open = self.ui.settings_open.as_deref() == Some("settings-text-scale");
        let mut scale_options = Vec::new();
        for (label, value) in [
            ("100%", 1.0f32),
            ("110%", 1.1),
            ("125%", 1.25),
            ("150%", 1.5),
        ] {
            let current = (appearance.text_scale - value).abs() < 0.01;
            scale_options.push(SettingOption::new(
                label,
                current,
                cx.listener(move |this, _, _, cx| {
                    this.settings.appearance.text_scale = value;
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        typography_tiles.push(dropdown_row(
            "settings-text-scale",
            Some("format_size"),
            t!("settings.text_scale"),
            None,
            format!("{:.0}%", appearance.text_scale * 100.0),
            scale_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-text-scale", *open);
                cx.notify();
            }),
            scale_options,
        ));
        let font_open = self.ui.settings_open.as_deref() == Some("settings-font");
        typography_tiles.push(expandable_row(
            "settings-font",
            None,
            t!("settings.font"),
            None,
            Some(
                appearance
                    .font_family
                    .clone()
                    .unwrap_or_else(|| "Google Sans".to_string()),
            ),
            font_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-font");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().flex_1().min_w(px(200.)).child(text_field(
                    "settings-font-field",
                    self.inputs.entity("settings_font"),
                    t!("settings.font_ph"),
                )))
                .child(
                    MaterialButton::new("settings-font-apply")
                        .variant(ButtonVariant::Tonal)
                        .button_size(ButtonSize::Small)
                        .child(t!("common.save"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let value = this.inputs.text("settings_font", cx);
                            let trimmed = value.trim();
                            this.settings.appearance.font_family =
                                (!trimmed.is_empty()).then(|| trimmed.to_string());
                            this.save_settings_silent(cx);
                            this.set_status(
                                t!("settings.interface_font_settings_saved"),
                                false,
                                cx,
                            );
                            this.ui.settings_open = None;
                            cx.notify();
                        })),
                ),
        ));
        let log_font_open = self.ui.settings_open.as_deref() == Some("settings-log-font");
        typography_tiles.push(expandable_row(
            "settings-log-font",
            Some("terminal"),
            t!("settings.log_font"),
            None,
            appearance.log_font_family.clone().filter(|s| !s.is_empty()),
            log_font_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-log-font");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().flex_1().min_w(px(200.)).child(text_field(
                    "settings-log-font-field",
                    self.inputs.entity("settings_log_font"),
                    t!("settings.log_font_ph"),
                )))
                .child(
                    MaterialButton::new("settings-log-font-apply")
                        .variant(ButtonVariant::Tonal)
                        .button_size(ButtonSize::Small)
                        .child(t!("common.save"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let value = this.inputs.text("settings_log_font", cx);
                            let trimmed = value.trim();
                            this.settings.appearance.log_font_family =
                                (!trimmed.is_empty()).then(|| trimmed.to_string());
                            this.save_settings_silent(cx);
                            this.set_status(t!("settings.log_font_settings_saved"), false, cx);
                            this.ui.settings_open = None;
                            cx.notify();
                        })),
                ),
        ));
        column = column.child(section_group(t!("settings.typography"), typography_tiles));

        // ---- Motion ----
        let motion_tiles = vec![
            switch_row(
                "settings-reduce-motion",
                t!("settings.reduce_motion"),
                None,
                appearance.reduce_motion,
                cx.listener(|this, value: &bool, _, cx| {
                    this.settings.appearance.reduce_motion = *value;
                    theme::apply_motion(&this.settings.appearance, cx);
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ),
            switch_row(
                "settings-close-animation",
                t!("settings.close_animation"),
                None,
                appearance.close_animation,
                cx.listener(|this, value: &bool, _, cx| {
                    this.settings.appearance.close_animation = *value;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ),
        ];
        column = column.child(section_group(t!("settings.animation"), motion_tiles));

        // ---- Theme pack ----
        let mut pack_tiles = Vec::new();
        let pack_import_open =
            self.ui.settings_open.as_deref() == Some("settings-theme-pack-import");
        pack_tiles.push(expandable_row(
            "settings-theme-pack-import",
            Some("download"),
            t!("settings.import_theme_pack"),
            None,
            None,
            pack_import_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-theme-pack-import");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().flex_1().min_w(px(220.)).child(text_field(
                    "settings-theme-pack-field",
                    self.inputs.entity("settings_theme_pack"),
                    t!("settings.theme_pack_ph"),
                )))
                .child(browse_button_for(
                    "settings-theme-pack-browse",
                    "settings_theme_pack",
                    BrowseRequest::file().filter(t!("common.browse_filter_zip"), &["zip"]),
                    cx,
                ))
                .child(
                    MaterialButton::new("settings-theme-pack-import-button")
                        .variant(ButtonVariant::Filled)
                        .button_size(ButtonSize::Small)
                        .icon(symbol("download"))
                        .child(t!("settings.import_theme_pack"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let raw = this.inputs.text("settings_theme_pack", cx);
                            let raw = raw.trim().to_string();
                            if raw.is_empty() {
                                this.set_status(
                                    t!("settings.enter_a_theme_pack_zip_path"),
                                    true,
                                    cx,
                                );
                            } else if !PathBuf::from(&raw).is_file() {
                                this.set_status(
                                    t!("settings.theme_pack_does_not_exist", raw = (raw)),
                                    true,
                                    cx,
                                );
                            } else {
                                this.ui.theme_pack_status = None;
                                this.pending_refreshes += 1;
                                this.runtime.send(Command::ImportThemePack {
                                    path: PathBuf::from(raw),
                                });
                                this.kick_poll(cx);
                            }
                            cx.notify();
                        })),
                ),
        ));
        let pack_export_open =
            self.ui.settings_open.as_deref() == Some("settings-theme-pack-export");
        pack_tiles.push(expandable_row(
            "settings-theme-pack-export",
            None,
            t!("settings.export_theme_pack"),
            None,
            None,
            pack_export_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-theme-pack-export");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().flex_1().min_w(px(220.)).child(text_field(
                    "settings-theme-export-field",
                    self.inputs.entity("settings_export_theme"),
                    t!("settings.export_theme_pack_ph"),
                )))
                .child(browse_button_for(
                    "settings-theme-export-browse",
                    "settings_export_theme",
                    BrowseRequest::save().filter(t!("common.browse_filter_zip"), &["zip"]),
                    cx,
                ))
                .child(
                    MaterialButton::new("settings-theme-pack-export-button")
                        .variant(ButtonVariant::Tonal)
                        .button_size(ButtonSize::Small)
                        .icon(symbol("share"))
                        .child(t!("settings.export_theme_pack"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let raw = this.inputs.text("settings_export_theme", cx);
                            let raw = raw.trim().to_string();
                            let target = if raw.is_empty() {
                                this.paths.config_dir.join("qelvo-theme.zip")
                            } else {
                                PathBuf::from(raw)
                            };
                            this.ui.export_theme_status = None;
                            this.pending_refreshes += 1;
                            this.runtime.send(Command::ExportThemePack {
                                path: target,
                                appearance: this.settings.appearance.clone(),
                            });
                            this.kick_poll(cx);
                            cx.notify();
                        })),
                ),
        ));
        column = column.child(section_group(t!("settings.theme_pack"), pack_tiles));
        if let Some(status) = &self.ui.theme_pack_status {
            column = column.child(ui::info_box("settings-theme-pack-status", status.clone()));
        }
        if let Some(status) = &self.ui.export_theme_status {
            column = column.child(ui::info_box("settings-theme-export-status", status.clone()));
        }

        self.settings_scroll(cx, column)
    }

    // ------------------------------------------------------------------
    // Download & proxy settings
    // ------------------------------------------------------------------

    fn clean_cache_task(&mut self, cx: &mut Context<Self>) {
        let dir = self
            .settings
            .download
            .cache_dir
            .clone()
            .unwrap_or_else(|| self.paths.cache_dir.clone());
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "clean_cache".into(),
            task: Box::new(move || {
                if dir.exists() {
                    for entry in std::fs::read_dir(&dir)? {
                        let entry = entry?;
                        let path = entry.path();
                        if path.is_dir() {
                            std::fs::remove_dir_all(&path)?;
                        } else {
                            std::fs::remove_file(&path)?;
                        }
                    }
                }
                Ok(t!("settings.cache_cleaned", path = (dir.display())))
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn save_download_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mirror = self.inputs.text("settings_mirror", cx).trim().to_string();
        let cache = self.inputs.text("settings_cache", cx).trim().to_string();
        let proxy_host = self
            .inputs
            .text("settings_proxy_host", cx)
            .trim()
            .to_string();
        let proxy_port = self
            .inputs
            .text("settings_proxy_port", cx)
            .trim()
            .to_string();
        let proxy_user = self
            .inputs
            .text("settings_proxy_user", cx)
            .trim()
            .to_string();
        let proxy_pass = self.inputs.text("settings_proxy_pass", cx);

        if !mirror.is_empty() && !mirror.starts_with("https://") {
            self.set_status(t!("settings.mirror_url_must_use_https"), true, cx);
            return;
        }
        if self.settings.download.source == DownloadSource::Mirror && mirror.is_empty() {
            self.set_status(t!("settings.an_https_mirror_url_is_required"), true, cx);
            return;
        }
        let mode = self.settings.download.proxy.mode;
        let mut host_value = proxy_host.clone();
        let mut port_value = self.settings.download.proxy.port;
        if matches!(mode, ProxyMode::Http | ProxyMode::Socks) {
            if proxy_host.is_empty() {
                self.set_status(t!("settings.proxy_host_required"), true, cx);
                return;
            }
            if let Some((scheme, rest)) = proxy_host.split_once("://") {
                let _ = scheme;
                host_value = rest.trim_end_matches('/').to_string();
            }
            match proxy_port.parse::<u16>() {
                Ok(port) if port > 0 => port_value = port,
                _ => {
                    self.set_status(t!("settings.proxy_port_invalid"), true, cx);
                    return;
                }
            }
        } else if let Ok(port) = proxy_port.parse::<u16>()
            && port > 0
        {
            port_value = port;
        }
        if proxy_host.contains("://") && host_value.is_empty() {
            self.set_status(t!("settings.proxy_host_required"), true, cx);
            return;
        }
        self.settings.download.mirror_base_url = mirror;
        self.settings.download.cache_dir = (!cache.is_empty()).then(|| PathBuf::from(&cache));
        self.settings.download.proxy.host = host_value;
        self.settings.download.proxy.port = port_value;
        self.settings.download.proxy.username = proxy_user;
        self.settings.download.proxy.url = self.settings.download.proxy.resolved_url();
        self.settings.download.concurrency = self.settings.download.concurrency.clamp(1, 64);
        self.settings.download.verify_official_hash = true;
        let mut note = String::new();
        if !proxy_pass.is_empty() {
            if self.secrets.save("proxy-password", &proxy_pass).is_ok() {
                self.proxy_password = Some(proxy_pass);
                if !self.secrets.system_available() {
                    note = t!("settings.no_system_keyring_detected_proxy_password");
                }
                self.inputs.clear("settings_proxy_pass", window, cx);
            } else {
                self.set_status(
                    t!("settings.failed_to_save_proxy_password_system"),
                    true,
                    cx,
                );
                return;
            }
        }
        if let Err(e) = self.settings.save(&self.paths.settings_file()) {
            self.set_status(
                t!(
                    "settings.saving_download_settings",
                    arg0 = (t!("common.error_prefix")),
                    e = (e)
                ),
                true,
                cx,
            );
            return;
        }
        self.ui.mirror_ok = self.settings.download.source == DownloadSource::Official
            || self
                .settings
                .download
                .mirror_base_url
                .starts_with("https://");
        self.set_status(
            t!(
                "status.download_settings_saved_note",
                saved = (t!("status.download_settings_saved")),
                note = (note)
            ),
            false,
            cx,
        );
        cx.notify();
    }

    fn render_settings_download(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let download = self.settings.download.clone();
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

        // ---- Download source ----
        let official = download.source == DownloadSource::Official;
        let source_open = self.ui.settings_open.as_deref() == Some("settings-download-source");
        let mut source_options = Vec::new();
        for (label, source) in [
            (
                t!("settings.download_source_official"),
                DownloadSource::Official,
            ),
            (
                t!("settings.download_source_mirror"),
                DownloadSource::Mirror,
            ),
        ] {
            source_options.push(SettingOption::new(
                label,
                download.source == source,
                cx.listener(move |this, _, _, cx| {
                    this.settings.download.source = source;
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        let verify_row = ItemRow::new(
            "settings-verify-hash-row",
            t!("settings.always_verify_official_hashes"),
        )
        .trailing(
            MaterialSwitch::new(
                "settings-verify-hash",
                t!("settings.always_verify_official_hashes"),
            )
            .show_label(false)
            .checked(true)
            .disabled(true),
        )
        .into_tile();
        column = column.child(section_group(
            t!("settings.download_source"),
            vec![
                dropdown_row(
                    "settings-download-source",
                    Some("download"),
                    t!("settings.download_source"),
                    None,
                    if official {
                        t!("settings.download_source_official")
                    } else {
                        t!("settings.download_source_mirror")
                    },
                    source_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(
                            &mut this.ui.settings_open,
                            "settings-download-source",
                            *open,
                        );
                        cx.notify();
                    }),
                    source_options,
                ),
                verify_row,
            ],
        ));

        // ---- Content sources ----
        let version_open = self.ui.settings_open.as_deref() == Some("settings-version-list-source");
        let mut version_options = Vec::new();
        for (label, source) in [
            (
                t!("settings.download_source_official"),
                DownloadSource::Official,
            ),
            (
                t!("settings.download_source_mirror"),
                DownloadSource::Mirror,
            ),
        ] {
            version_options.push(SettingOption::new(
                label,
                self.settings.version_list_source == source,
                cx.listener(move |this, _, _, cx| {
                    this.settings.version_list_source = source;
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        let addon_open = self.ui.settings_open.as_deref() == Some("settings-default-addon-source");
        let mut addon_options = Vec::new();
        for (label, source) in [
            (t!("settings.addon_source_modrinth"), AddonSource::Modrinth),
            (
                t!("settings.addon_source_curseforge"),
                AddonSource::CurseForge,
            ),
        ] {
            addon_options.push(SettingOption::new(
                label,
                self.settings.default_addon_source == source,
                cx.listener(move |this, _, _, cx| {
                    this.settings.default_addon_source = source;
                    this.search.source = match source {
                        AddonSource::Modrinth => "modrinth".into(),
                        AddonSource::CurseForge => "curseforge".into(),
                    };
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        column = column.child(section_group(
            t!("settings.content_sources"),
            vec![
                dropdown_row(
                    "settings-version-list-source",
                    None,
                    t!("settings.version_list_source"),
                    None,
                    if self.settings.version_list_source == DownloadSource::Official {
                        t!("settings.download_source_official")
                    } else {
                        t!("settings.download_source_mirror")
                    },
                    version_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(
                            &mut this.ui.settings_open,
                            "settings-version-list-source",
                            *open,
                        );
                        cx.notify();
                    }),
                    version_options,
                ),
                dropdown_row(
                    "settings-default-addon-source",
                    Some("extension"),
                    t!("settings.default_addon_source"),
                    None,
                    match self.settings.default_addon_source {
                        AddonSource::Modrinth => t!("settings.addon_source_modrinth"),
                        AddonSource::CurseForge => t!("settings.addon_source_curseforge"),
                    },
                    addon_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(
                            &mut this.ui.settings_open,
                            "settings-default-addon-source",
                            *open,
                        );
                        cx.notify();
                    }),
                    addon_options,
                ),
            ],
        ));

        // ---- Mirror & cache ----
        let mirror_open = self.ui.settings_open.as_deref() == Some("settings-mirror");
        let mirror_tile = expandable_row(
            "settings-mirror",
            Some("dns"),
            t!("settings.mirror_url"),
            None,
            (!download.mirror_base_url.is_empty()).then(|| download.mirror_base_url.clone()),
            mirror_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-mirror");
                cx.notify();
            }),
            text_field(
                "settings-mirror-field",
                self.inputs.entity("settings_mirror"),
                t!("settings.https_mirror_base_url_empty_by"),
            ),
        );
        let cache_open = self.ui.settings_open.as_deref() == Some("settings-cache");
        let cache_tile = expandable_row(
            "settings-cache",
            Some("folder"),
            t!("settings.cache_dir"),
            None,
            None,
            cache_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-cache");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().flex_1().min_w(px(220.)).child(text_field(
                    "settings-cache-field",
                    self.inputs.entity("settings_cache"),
                    t!("settings.cache_dir_ph"),
                )))
                .child(browse_button_for(
                    "settings-cache-browse",
                    "settings_cache",
                    BrowseRequest::folder(),
                    cx,
                ))
                .child(
                    MaterialButton::new("settings-cache-clean")
                        .variant(ButtonVariant::Text)
                        .button_size(ButtonSize::Small)
                        .icon(symbol("delete"))
                        .child(t!("settings.clean_cache"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clean_cache_task(cx);
                        })),
                ),
        );
        column = column.child(section_group(
            t!("settings.mirror_and_cache"),
            vec![mirror_tile, cache_tile],
        ));
        if !official {
            column = column.child(ui::warning_box(
                "settings-mirror-warning",
                t!("settings.mirror_download_source_selected_make_sure"),
            ));
        }

        // ---- Threads ----
        let auto_threads = self.settings.auto_download_threads;
        let threads_open = self.ui.settings_open.as_deref() == Some("settings-threads-mode");
        let mut threads_options = Vec::new();
        for (label, auto) in [
            (t!("settings.threads_auto"), true),
            (t!("settings.threads_custom"), false),
        ] {
            threads_options.push(SettingOption::new(
                label,
                auto_threads == auto,
                cx.listener(move |this, _, _, cx| {
                    this.settings.auto_download_threads = auto;
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        let mut concurrency_tiles = vec![dropdown_row(
            "settings-threads-mode",
            Some("settings"),
            t!("settings.threads_mode"),
            None,
            if auto_threads {
                t!("settings.threads_auto")
            } else {
                t!("settings.threads_custom")
            },
            threads_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-threads-mode", *open);
                cx.notify();
            }),
            threads_options,
        )];
        if !auto_threads {
            let conc_open = self.ui.settings_open.as_deref() == Some("settings-concurrency");
            let mut conc_options = Vec::new();
            for value in [4usize, 8, 16, 32] {
                conc_options.push(SettingOption::new(
                    t!("settings.threads", value = (value)),
                    download.concurrency == value,
                    cx.listener(move |this, _, _, cx| {
                        this.settings.download.concurrency = value;
                        this.ui.settings_open = None;
                        this.save_settings_silent(cx);
                        cx.notify();
                    }),
                ));
            }
            concurrency_tiles.push(dropdown_row(
                "settings-concurrency",
                None,
                t!("settings.concurrency"),
                None,
                t!("settings.threads", value = (download.concurrency)),
                conc_open,
                cx.listener(|this, open: &bool, _, cx| {
                    set_settings_open(&mut this.ui.settings_open, "settings-concurrency", *open);
                    cx.notify();
                }),
                conc_options,
            ));
        }
        column = column.child(section_group(t!("settings.concurrency"), concurrency_tiles));

        // ---- Proxy ----
        let mut proxy_tiles = Vec::new();
        let proxy_open = self.ui.settings_open.as_deref() == Some("settings-proxy-mode");
        let mut proxy_options = Vec::new();
        for (label, mode) in [
            (t!("settings.proxy_system"), ProxyMode::System),
            (t!("common.none"), ProxyMode::None),
            (t!("settings.proxy_http"), ProxyMode::Http),
            (t!("settings.proxy_socks"), ProxyMode::Socks),
        ] {
            proxy_options.push(SettingOption::new(
                label,
                download.proxy.mode == mode,
                cx.listener(move |this, _, _, cx| {
                    this.settings.download.proxy.mode = mode;
                    this.ui.settings_open = None;
                    this.save_settings_silent(cx);
                    cx.notify();
                }),
            ));
        }
        proxy_tiles.push(dropdown_row(
            "settings-proxy-mode",
            Some("public"),
            t!("settings.proxy_mode"),
            None,
            match download.proxy.mode {
                ProxyMode::System => t!("settings.proxy_system"),
                ProxyMode::None => t!("common.none"),
                ProxyMode::Http => t!("settings.proxy_http"),
                ProxyMode::Socks => t!("settings.proxy_socks"),
            },
            proxy_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-proxy-mode", *open);
                cx.notify();
            }),
            proxy_options,
        ));
        proxy_tiles.push(switch_row(
            "settings-proxy-authentication",
            t!("settings.proxy_authentication"),
            None,
            download.proxy.authentication,
            cx.listener(|this, value: &bool, _, cx| {
                this.settings.download.proxy.authentication = *value;
                this.save_settings_silent(cx);
                cx.notify();
            }),
        ));
        let address_open = self.ui.settings_open.as_deref() == Some("settings-proxy-address");
        let address_summary = if download.proxy.host.is_empty() {
            None
        } else {
            Some(format!("{}:{}", download.proxy.host, download.proxy.port))
        };
        proxy_tiles.push(expandable_row(
            "settings-proxy-address",
            None,
            t!("settings.proxy_address"),
            None,
            address_summary,
            address_open,
            cx.listener(|this, _, _, cx| {
                toggle_settings_open(&mut this.ui.settings_open, "settings-proxy-address");
                cx.notify();
            }),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .w_full()
                .child(div().flex_1().min_w(px(200.)).child(text_field(
                    "settings-proxy-host-field",
                    self.inputs.entity("settings_proxy_host"),
                    t!("settings.proxy_host"),
                )))
                .child(div().w(px(120.)).child(text_field(
                    "settings-proxy-port-field",
                    self.inputs.entity("settings_proxy_port"),
                    t!("settings.proxy_port"),
                ))),
        ));
        if download.proxy.authentication {
            let cred_open = self.ui.settings_open.as_deref() == Some("settings-proxy-credentials");
            proxy_tiles.push(expandable_row(
                "settings-proxy-credentials",
                None,
                t!("settings.proxy_credentials"),
                None,
                None,
                cred_open,
                cx.listener(|this, _, _, cx| {
                    toggle_settings_open(&mut this.ui.settings_open, "settings-proxy-credentials");
                    cx.notify();
                }),
                div()
                    .flex()
                    .items_end()
                    .gap(rem(theme::SP8))
                    .flex_wrap()
                    .w_full()
                    .child(div().flex_1().min_w(px(160.)).child(text_field(
                        "settings-proxy-user-field",
                        self.inputs.entity("settings_proxy_user"),
                        t!("settings.proxy_user"),
                    )))
                    .child(div().flex_1().min_w(px(160.)).child(text_field(
                        "settings-proxy-pass-field",
                        self.inputs.entity("settings_proxy_pass"),
                        t!("settings.proxy_pass"),
                    ))),
            ));
        }
        proxy_tiles.push(raw_tile(
            "settings-proxy-note-tile",
            ui::secondary(t!("settings.proxy_passwords_are_not_written_to")),
        ));
        column = column.child(section_group(t!("settings.proxy"), proxy_tiles));
        if let Some(warning) = self.secrets.warning_message() {
            column = column.child(ui::warning_box("settings-proxy-keyring", warning));
        }

        column = column.child(
            div().flex().items_center().gap(rem(12.)).flex_wrap().child(
                MaterialButton::new("settings-download-save")
                    .variant(ButtonVariant::Filled)
                    .icon(symbol("save"))
                    .child(t!("settings.save_download"))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.save_download_settings(window, cx)),
                    ),
            ),
        );
        self.settings_scroll(cx, column)
    }

    // ------------------------------------------------------------------
    // Help / feedback / about
    // ------------------------------------------------------------------

    fn render_settings_help(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rows = vec![
            ItemRow::new("help-accounts", t!("settings.help_accounts_title"))
                .supporting(t!("settings.help_accounts_body"))
                .leading(leading_icon("person", false)),
            ItemRow::new("help-versions", t!("settings.help_versions_title"))
                .supporting(t!("settings.help_versions_body"))
                .leading(leading_icon("download", false)),
            ItemRow::new("help-instances", t!("settings.help_instances_title"))
                .supporting(t!("settings.help_instances_body"))
                .leading(leading_icon("tune", false)),
            ItemRow::new("help-data", t!("settings.help_data_title"))
                .supporting(t!("settings.help_data_body"))
                .leading(leading_icon("lock", false)),
            ItemRow::new("help-security", t!("settings.help_security_title"))
                .supporting(t!("settings.help_security_body"))
                .leading(leading_icon("terminal", false)),
        ];
        let column = div()
            .flex()
            .flex_col()
            .gap(rem(theme::GROUP_GAP))
            .w_full()
            .child(section_rows(t!("settings.help_steps_title"), rows));
        self.settings_scroll(cx, column)
    }

    fn render_settings_feedback(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rows = vec![
            ItemRow::new("feedback-prepare", t!("settings.feedback_prepare_title"))
                .supporting(t!("settings.feedback_prepare_body"))
                .leading(leading_icon("terminal", false)),
            ItemRow::new("feedback-report", t!("settings.feedback_report_title"))
                .supporting(t!("settings.feedback_report_body"))
                .leading(leading_icon("public", false)),
            ItemRow::new("feedback-privacy", t!("settings.feedback_privacy_title"))
                .supporting(t!("settings.feedback_privacy_body"))
                .leading(leading_icon("lock", false)),
            ItemRow::new(
                "feedback-multiplayer",
                t!("settings.feedback_multiplayer_title"),
            )
            .supporting(t!("settings.feedback_multiplayer_body"))
            .leading(leading_icon("diversity_3", false)),
        ];
        let column = div()
            .flex()
            .flex_col()
            .gap(rem(theme::GROUP_GAP))
            .w_full()
            .child(section_rows(t!("home.feedback"), rows));
        self.settings_scroll(cx, column)
    }

    fn render_settings_about(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

        let about_rows = vec![
            ItemRow::new("settings-about-app", t!("app.name"))
                .supporting(t!("settings.about_tagline"))
                .leading(leading_icon("info", false)),
            ItemRow::new("settings-about-version", t!("settings.launcher_version"))
                .supporting(env!("CARGO_PKG_VERSION")),
            ItemRow::new(
                "settings-about-trademark",
                t!("settings.about_trademark_title"),
            )
            .supporting(t!("settings.about_trademark")),
        ];
        column = column.child(section_rows(t!("settings.about"), about_rows));

        let device_rows = vec![
            ItemRow::new(
                "settings-about-os",
                t!("settings.operating_system_architecture"),
            )
            .supporting(format!(
                "{} {}",
                std::env::consts::OS,
                std::env::consts::ARCH
            )),
            ItemRow::new("settings-about-engine", t!("settings.ui_engine"))
                .supporting(t!("settings.about_tech_stack")),
            ItemRow::new("settings-about-channel", t!("settings.update_channel"))
                .supporting(update_channel_label(self.settings.update_channel)),
            ItemRow::new(
                "settings-about-config",
                t!("settings.configuration_directory"),
            )
            .supporting(self.paths.config_dir.display().to_string()),
            ItemRow::new("settings-about-data", t!("settings.data_directory"))
                .supporting(self.paths.data_dir.display().to_string()),
            ItemRow::new("settings-about-cache", t!("settings.cache_dir"))
                .supporting(self.paths.cache_dir.display().to_string()),
            ItemRow::new(
                "settings-about-games",
                t!("download.default_game_directory"),
            )
            .supporting(self.paths.default_game_dir.display().to_string()),
            ItemRow::new("settings-about-logs", t!("folders.logs"))
                .supporting(self.paths.logs_dir().display().to_string()),
            ItemRow::new("settings-about-keys", t!("settings.key_storage")).supporting(
                if self.secrets.system_available() {
                    t!("settings.system_keyring_qelvo")
                } else {
                    t!("settings.memory_fallback_no_system_keyring_no")
                },
            ),
        ];
        column = column.child(section_rows(t!("settings.about_device"), device_rows));
        if let Some(warning) = self.secrets.warning_message() {
            column = column.child(ui::warning_box("settings-about-keyring", warning));
        }

        let license_rows = vec![
            ItemRow::new("settings-about-license", t!("settings.about_license_title"))
                .supporting(t!("settings.about_license_body")),
            ItemRow::new(
                "settings-about-dependencies",
                t!("settings.about_dependencies_title"),
            )
            .supporting(t!("settings.about_dependencies_body")),
        ];
        column = column.child(section_rows(t!("settings.about_open_source"), license_rows));
        self.settings_scroll(cx, column)
    }
}

fn mode_label(mode: ThemeModeSetting) -> String {
    match mode {
        ThemeModeSetting::System => t!("settings.theme_mode_system"),
        ThemeModeSetting::Light => t!("settings.theme_mode_light"),
        ThemeModeSetting::Dark => t!("settings.theme_mode_dark"),
    }
}

fn theme_color_label(color: &ThemeColorSetting) -> String {
    match color {
        ThemeColorSetting::Default => t!("settings.theme_color_default"),
        ThemeColorSetting::FollowSystem => t!("settings.theme_mode_system"),
        ThemeColorSetting::Custom(seed) => t!("settings.custom", arg0 = (format_seed(*seed))),
        ThemeColorSetting::FollowBackground => t!("settings.theme_color_background"),
    }
}

fn background_label(background: &BackgroundSetting) -> String {
    match background {
        BackgroundSetting::Default => t!("settings.theme_color_default"),
        BackgroundSetting::Solid(seed) => t!("settings.solid", arg0 = (format_seed(*seed))),
        BackgroundSetting::Image(path) => t!("settings.image", arg0 = (path.display())),
    }
}

fn style_label(style: ThemeColorStyle) -> String {
    match style {
        ThemeColorStyle::TonalSpot => t!("settings.style_tonal_spot"),
        ThemeColorStyle::Fidelity => t!("settings.style_fidelity"),
        ThemeColorStyle::Vibrant => t!("settings.style_vibrant"),
        ThemeColorStyle::Expressive => t!("settings.style_expressive"),
        ThemeColorStyle::Neutral => t!("settings.style_neutral"),
        ThemeColorStyle::Monochrome => t!("settings.style_monochrome"),
    }
}

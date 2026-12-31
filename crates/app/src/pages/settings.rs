//! Launcher settings page: global presets, Java management, general options,
//! appearance/theme packs, download/proxy configuration and help/about tabs.

use crate::app::{AppView, ConfirmAction, Modal, same_java_path, symbol};
use crate::components::{
    ItemRow, SegmentTile, SettingOption, dropdown_row, expandable_row, leading_icon, raw_tile,
    section_group, section_rows, set_settings_open, switch_row, toggle_settings_open,
};
use crate::nav::*;
use crate::pages::{BrowseRequest, browse_button_for, text_field};
use crate::runtime::Command;
use crate::t;
use crate::theme;
use crate::theme::{BODY_LARGE, BODY_SMALL, LABEL_MEDIUM};
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::download::CancellationToken;
use qelvo_core::settings::{
    AddonSource, BackgroundSetting, DownloadSource, ProxyMode, ThemeColorSetting, ThemeColorStyle,
    ThemeModeSetting,
};
use std::path::PathBuf;

pub(super) fn parse_seed(text: &str) -> Option<u32> {
    let t = text.trim().trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(t, 16).ok().map(|v| v & 0x00ff_ffff)
}

pub(super) fn format_seed(seed: u32) -> String {
    crate::color_picker::format_hex(seed)
}

/// The seed color used for previews and as the starting point for the color
/// picker. A custom theme seed wins, then a solid background color, otherwise
/// the default seed.
pub(super) fn current_seed(appearance: &qelvo_core::settings::AppearanceSettings) -> u32 {
    match &appearance.theme_color {
        ThemeColorSetting::Custom(seed) => *seed,
        _ => match &appearance.background {
            BackgroundSetting::Solid(seed) => *seed,
            _ => theme::DEFAULT_CUSTOM_SEED,
        },
    }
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

pub(super) fn seed_invalid_hint() -> String {
    t!("settings.seed_color_must_be_rrggbb_or")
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
    // Settings input auto-save
    // ------------------------------------------------------------------

    pub fn on_settings_input_changed(
        &mut self,
        key: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if key == "color_picker_hex" {
            self.on_color_picker_input_changed(cx);
            return;
        }
        if !is_settings_text_key(key) || key == "settings_proxy_pass" {
            return;
        }
        self.apply_settings_text(key, false, window, cx);
    }

    pub fn on_settings_input_committed(
        &mut self,
        key: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if key == "color_picker_hex" {
            self.on_color_picker_input_committed(window, cx);
            return;
        }
        if key == "settings_proxy_pass" {
            self.commit_proxy_password(window, cx);
            return;
        }
        if is_settings_text_key(key) {
            self.apply_settings_text(key, true, window, cx);
        }
    }

    fn apply_settings_text(
        &mut self,
        key: &'static str,
        announce: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match key {
            "settings_bg_image" => self.apply_bg_image_input(announce, cx),
            "settings_opacity" => self.apply_opacity_input(announce, cx),
            "settings_font" => self.apply_font_input(key, true, cx),
            "settings_log_font" => self.apply_font_input(key, false, cx),
            "settings_mirror"
            | "settings_cache"
            | "settings_proxy_host"
            | "settings_proxy_port"
            | "settings_proxy_user" => self.apply_download_inputs(announce, cx),
            key if key.starts_with("game_") => match self.page() {
                Page::Settings(SettingsTab::GlobalGame) => {
                    self.apply_global_game_settings(announce, cx)
                }
                Page::Manage(ManageTab::GameSettings) => {
                    self.apply_instance_overrides(announce, cx)
                }
                _ => {}
            },
            _ => {}
        }
    }

    pub(super) fn apply_seed_value(&mut self, seed: u32, cx: &mut Context<Self>) {
        let before = self.settings.appearance.clone();
        match &mut self.settings.appearance.theme_color {
            ThemeColorSetting::Custom(existing) => *existing = seed,
            _ => {
                if matches!(
                    self.settings.appearance.background,
                    BackgroundSetting::Solid(_)
                ) {
                    self.settings.appearance.background = BackgroundSetting::Solid(seed);
                } else {
                    self.settings.appearance.theme_color = ThemeColorSetting::Custom(seed);
                }
            }
        }
        let changed = self.settings.appearance.theme_color != before.theme_color
            || self.settings.appearance.background != before.background;
        if changed {
            self.save_settings_silent(cx);
        }
    }

    pub(super) fn open_color_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seed = current_seed(&self.settings.appearance);
        let (h, s, v) = crate::color_picker::rgb_to_hsv(seed);
        self.inputs
            .set("color_picker_hex", format_seed(seed), window, cx);
        self.ui.color_picker_drag = None;
        self.modal = Some(Modal::ColorPicker { h, s, v });
        cx.notify();
    }

    fn apply_bg_image_input(&mut self, announce: bool, cx: &mut Context<Self>) {
        let raw = self.inputs.text("settings_bg_image", cx);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            if announce {
                self.set_status(t!("settings.enter_a_background_image_path_first"), true, cx);
            }
            return;
        }
        let path = PathBuf::from(trimmed);
        if !path.is_file() {
            if announce {
                self.set_status(
                    t!("settings.background_image_does_not_exist", raw = (trimmed)),
                    true,
                    cx,
                );
            }
            return;
        }
        let next = BackgroundSetting::Image(path);
        if self.settings.appearance.background != next {
            self.settings.appearance.background = next;
            self.save_settings_silent(cx);
        }
    }

    fn apply_opacity_input(&mut self, announce: bool, cx: &mut Context<Self>) {
        let text = self.inputs.text("settings_opacity", cx);
        match text.trim().parse::<f32>() {
            Ok(value) if (0.2..=1.0).contains(&value) => {
                if (self.settings.appearance.opacity - value).abs() > f32::EPSILON {
                    self.settings.appearance.opacity = value;
                    self.save_settings_silent(cx);
                }
            }
            _ => {
                if announce {
                    self.set_status(t!("settings.opacity_must_be_a_decimal_between"), true, cx);
                }
            }
        }
    }

    fn apply_font_input(&mut self, key: &'static str, interface: bool, cx: &mut Context<Self>) {
        let trimmed = self.inputs.text(key, cx).trim().to_string();
        let next = (!trimmed.is_empty()).then(|| trimmed.clone());
        let target = if interface {
            &mut self.settings.appearance.font_family
        } else {
            &mut self.settings.appearance.log_font_family
        };
        if *target != next {
            *target = next;
            self.save_settings_silent(cx);
        }
    }

    fn apply_download_inputs(&mut self, announce: bool, cx: &mut Context<Self>) {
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

        let mut error: Option<String> = None;
        if !mirror.is_empty() && !mirror.starts_with("https://") {
            error = Some(t!("settings.mirror_url_must_use_https"));
        } else if self.settings.download.source == DownloadSource::Mirror && mirror.is_empty() {
            error = Some(t!("settings.an_https_mirror_url_is_required"));
        }
        let mode = self.settings.download.proxy.mode;
        let mut host_value = proxy_host.clone();
        let mut port_value = self.settings.download.proxy.port;
        if error.is_none() {
            if matches!(mode, ProxyMode::Http | ProxyMode::Socks) {
                if proxy_host.is_empty() {
                    error = Some(t!("settings.proxy_host_required"));
                } else {
                    if let Some((_, rest)) = proxy_host.split_once("://") {
                        host_value = rest.trim_end_matches('/').to_string();
                    }
                    match proxy_port.parse::<u16>() {
                        Ok(port) if port > 0 => port_value = port,
                        _ => error = Some(t!("settings.proxy_port_invalid")),
                    }
                }
            } else if let Ok(port) = proxy_port.parse::<u16>()
                && port > 0
            {
                port_value = port;
            }
            if error.is_none() && proxy_host.contains("://") && host_value.is_empty() {
                error = Some(t!("settings.proxy_host_required"));
            }
        }
        if let Some(message) = error {
            if announce {
                self.set_status(message, true, cx);
            }
            return;
        }
        let next_cache = (!cache.is_empty()).then(|| PathBuf::from(&cache));
        let download = &mut self.settings.download;
        let changed = download.mirror_base_url != mirror
            || download.cache_dir != next_cache
            || download.proxy.host != host_value
            || download.proxy.port != port_value
            || download.proxy.username != proxy_user;
        if changed {
            download.mirror_base_url = mirror;
            download.cache_dir = next_cache;
            download.proxy.host = host_value;
            download.proxy.port = port_value;
            download.proxy.username = proxy_user;
            download.proxy.url = download.proxy.resolved_url();
            download.concurrency = download.concurrency.clamp(1, 64);
            download.verify_official_hash = true;
            self.save_settings_silent(cx);
            self.ui.mirror_ok = self.settings.download.source == DownloadSource::Official
                || self
                    .settings
                    .download
                    .mirror_base_url
                    .starts_with("https://");
        }
    }

    fn commit_proxy_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let proxy_pass = self.inputs.text("settings_proxy_pass", cx);
        if proxy_pass.is_empty() {
            return;
        }
        match self.secrets.save("proxy-password", &proxy_pass) {
            Ok(()) => {
                self.proxy_password = Some(proxy_pass);
                let mut note = String::new();
                if !self.secrets.system_available() {
                    note = t!("settings.no_system_keyring_detected_proxy_password");
                }
                self.inputs.clear("settings_proxy_pass", window, cx);
                if note.is_empty() {
                    self.set_status(t!("status.download_settings_saved"), false, cx);
                } else {
                    self.set_status(
                        t!(
                            "status.download_settings_saved_note",
                            saved = (t!("status.download_settings_saved")),
                            note = (note)
                        ),
                        false,
                        cx,
                    );
                }
            }
            Err(_) => self.set_status(
                t!("settings.failed_to_save_proxy_password_system"),
                true,
                cx,
            ),
        }
        cx.notify();
    }

    // ------------------------------------------------------------------
    // Java management
    // ------------------------------------------------------------------

    fn open_java_add_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.inputs.clear("settings_java_add", window, cx);
        self.modal = Some(Modal::JavaAdd);
        cx.notify();
    }

    pub(super) fn add_java_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.inputs.text("settings_java_add", cx).trim().to_string();
        if raw.is_empty() {
            self.set_status(t!("settings.enter_a_java_executable_or_java"), true, cx);
            return;
        }
        self.inputs.clear("settings_java_add", window, cx);
        self.ui.java_add_status = None;
        self.modal = None;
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
                let p = p.canonicalize().unwrap_or(p);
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

    pub(super) fn download_java_runtimes(&mut self, majors: Vec<u32>, cx: &mut Context<Self>) {
        if self.ui.loader_loading || !self.ui.java_download_jobs.is_empty() {
            return;
        }
        let installed = self.managed_java_majors();
        let mut selected: Vec<u32> = majors
            .into_iter()
            .filter(|major| *major > 0 && !installed.contains(major))
            .collect();
        selected.sort_unstable();
        selected.dedup();
        if selected.is_empty() {
            return;
        }
        self.modal = None;
        self.ui.loader_loading = true;
        for major in selected {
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
            self.ui.java_download_jobs.push(id);
            self.pending_refreshes += 1;
            self.runtime.send(Command::DownloadJava {
                id,
                major,
                paths,
                http,
                options,
                cancel: cancel_cmd,
            });
        }
        self.kick_poll(cx);
        cx.notify();
    }

    pub(super) fn recommended_java_major(&self) -> (u32, String) {
        let selected_instance = self.selected_instance().cloned();
        let mc_version = selected_instance
            .as_ref()
            .map(|i| i.base_version.clone())
            .unwrap_or_else(|| "1.20.1".into());
        match selected_instance.as_ref().and_then(|inst| {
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
        }
    }

    pub(super) fn is_managed_java_path(&self, path: &std::path::Path) -> bool {
        let root = self.paths.cache_dir.join("java");
        let root = root.canonicalize().unwrap_or(root);
        let target = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        target != root && target.starts_with(&root)
    }

    /// Major versions currently installed inside the launcher's managed
    /// runtime cache.
    pub(super) fn managed_java_majors(&self) -> Vec<u32> {
        let mut majors: Vec<u32> = self
            .settings
            .java_installations
            .iter()
            .filter(|java| self.is_managed_java_path(&java.path))
            .map(|java| java.major_version)
            .collect();
        majors.sort_unstable();
        majors.dedup();
        majors
    }

    /// Mojang runtime majors offered in the download dialog, including the
    /// major required by the selected instance if it is not in the default set.
    pub(super) fn java_download_majors(&self, recommended: u32) -> Vec<u32> {
        let mut majors = vec![8, 16, 17, 21];
        if recommended > 0 && !majors.contains(&recommended) {
            majors.push(recommended);
        }
        majors.sort_unstable();
        majors
    }

    pub(super) fn open_java_download_modal(&mut self, cx: &mut Context<Self>) {
        let (recommended, _) = self.recommended_java_major();
        let installed = self.managed_java_majors();
        let majors = self.java_download_majors(recommended);
        self.ui.java_download_selected = if recommended > 0 && !installed.contains(&recommended) {
            vec![recommended]
        } else {
            majors
                .iter()
                .copied()
                .find(|major| !installed.contains(major))
                .into_iter()
                .collect()
        };
        self.modal = Some(Modal::JavaDownload);
        cx.notify();
    }

    fn open_java_disabled_modal(&mut self, cx: &mut Context<Self>) {
        if self
            .settings
            .java_installations
            .iter()
            .any(|java| java.disabled)
        {
            self.modal = Some(Modal::JavaDisabled);
            cx.notify();
        }
    }

    fn open_java_remove_confirm(
        &mut self,
        java: &qelvo_core::java::JavaInstallation,
        cx: &mut Context<Self>,
    ) {
        if self.is_managed_java_path(&java.path) {
            self.modal = Some(Modal::Confirm {
                title: t!("settings.java_uninstall"),
                body: t!("settings.java_uninstall_confirm"),
                confirm_label: t!("settings.java_uninstall"),
                danger: true,
                action: ConfirmAction::UninstallJava {
                    path: java.path.clone(),
                },
            });
        } else {
            self.modal = Some(Modal::Confirm {
                title: t!("settings.java_disable_java"),
                body: format!(
                    "{}\n{}",
                    t!("settings.java_disable_confirm"),
                    t!("settings.disable_remove_only_affects_launcher_records")
                ),
                confirm_label: t!("settings.java_disable_java"),
                danger: false,
                action: ConfirmAction::DisableJava {
                    path: java.path.clone(),
                },
            });
        }
        cx.notify();
    }

    pub(super) fn reveal_java(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let target = java_reveal_target(path);
        if target.exists() {
            self.open_path_task(target, cx);
        } else {
            self.set_status(
                t!("settings.path_does_not_exist", arg0 = (path.display())),
                true,
                cx,
            );
        }
        cx.notify();
    }

    pub(super) fn restore_disabled_java(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        if !path.exists() {
            self.set_status(t!("settings.java_missing_cannot_restore"), true, cx);
            cx.notify();
            return;
        }
        if let Some(java) = self
            .settings
            .java_installations
            .iter_mut()
            .find(|java| same_java_path(&java.path, path))
        {
            java.disabled = false;
        }
        self.save_settings_silent(cx);
        self.set_status(t!("settings.java_restored_notice"), false, cx);
        if !self
            .settings
            .java_installations
            .iter()
            .any(|java| java.disabled)
        {
            self.modal = None;
        }
        cx.notify();
    }

    pub(super) fn remove_disabled_java(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        self.settings
            .java_installations
            .retain(|java| !(java.disabled && same_java_path(&java.path, path)));
        self.save_settings_silent(cx);
        self.set_status(t!("settings.java_removed_from_the_list_files"), false, cx);
        if !self
            .settings
            .java_installations
            .iter()
            .any(|java| java.disabled)
        {
            self.modal = None;
        }
        cx.notify();
    }

    pub(super) fn disable_java_confirmed(
        &mut self,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        if let Some(java) = self
            .settings
            .java_installations
            .iter_mut()
            .find(|java| same_java_path(&java.path, path))
        {
            java.disabled = true;
        }
        self.save_settings_silent(cx);
        self.set_status(t!("settings.java_disabled_notice"), false, cx);
        cx.notify();
    }

    pub(super) fn uninstall_java_confirmed(
        &mut self,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        let Some(java) = self
            .settings
            .java_installations
            .iter()
            .find(|java| same_java_path(&java.path, path))
            .cloned()
        else {
            return;
        };
        let cache_java = self.paths.cache_dir.join("java");
        let cache_canon = cache_java.canonicalize().unwrap_or(cache_java.clone());
        let runtime_dir = java
            .path
            .parent()
            .and_then(|parent| parent.parent())
            .map(|dir| dir.to_path_buf());
        let valid_runtime_dir = runtime_dir.as_ref().is_some_and(|dir| {
            let canon = dir.canonicalize().unwrap_or_else(|_| dir.clone());
            canon != cache_canon && canon.starts_with(&cache_canon)
        });
        if !valid_runtime_dir {
            self.set_status(t!("settings.java_uninstall_outside_cache"), true, cx);
            cx.notify();
            return;
        }
        let runtime_dir = runtime_dir.expect("validated above");
        if runtime_dir.exists()
            && let Err(e) = std::fs::remove_dir_all(&runtime_dir)
        {
            self.set_status(t!("common.error_detail", error = (e)), true, cx);
            cx.notify();
            return;
        }
        self.settings
            .java_installations
            .retain(|java| !same_java_path(&java.path, path));
        self.save_settings_silent(cx);
        self.set_status(t!("settings.java_uninstalled_notice"), false, cx);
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

        let enabled: Vec<qelvo_core::java::JavaInstallation> = self
            .settings
            .java_installations
            .iter()
            .filter(|java| !java.disabled)
            .cloned()
            .collect();
        let disabled_count = self
            .settings
            .java_installations
            .iter()
            .filter(|java| java.disabled)
            .count();

        let refresh_button = MaterialButton::new("settings-java-refresh")
            .variant(ButtonVariant::Tonal)
            .icon(symbol("refresh"))
            .disabled(self.java_loading)
            .child(if self.java_loading {
                t!("common.loading").to_string()
            } else {
                t!("settings.java_refresh").to_string()
            })
            .on_click(cx.listener(|this, _, _, cx| this.refresh_java(cx)));
        let download_button = MaterialButton::new("settings-java-download")
            .variant(ButtonVariant::Tonal)
            .icon(symbol("download"))
            .disabled(self.ui.loader_loading)
            .child(t!("settings.java_download"))
            .on_click(cx.listener(|this, _, _, cx| this.open_java_download_modal(cx)));
        let add_button = MaterialButton::new("settings-java-add-button")
            .variant(ButtonVariant::Filled)
            .icon(symbol("add"))
            .child(t!("settings.java_add"))
            .on_click(cx.listener(|this, _, window, cx| this.open_java_add_modal(window, cx)));
        let disabled_label = t!("settings.java_disabled_management");
        let disabled_button = MaterialButton::new("settings-java-disabled")
            .variant(ButtonVariant::Outlined)
            .icon(symbol("list"))
            .disabled(disabled_count == 0)
            .child(if disabled_count > 0 {
                format!("{disabled_label} ({disabled_count})")
            } else {
                disabled_label
            })
            .on_click(cx.listener(|this, _, _, cx| this.open_java_disabled_modal(cx)));
        let toolbar = div()
            .flex()
            .items_center()
            .gap(rem(theme::SP8))
            .flex_wrap()
            .w_full()
            .child(refresh_button)
            .child(download_button)
            .child(add_button)
            .child(disabled_button);

        let mut tiles: Vec<SegmentTile> = Vec::new();
        if enabled.is_empty() {
            tiles.push(
                ItemRow::new("settings-java-empty", t!("settings.java_empty"))
                    .leading(leading_icon("coffee", false))
                    .into_tile(),
            );
        } else {
            for (index, java) in enabled.iter().enumerate() {
                let major = if java.major_version > 0 {
                    java.major_version.to_string()
                } else {
                    "?".to_string()
                };
                let badge = div()
                    .size(px(32.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(2.))
                    .bg(color(ColorRole::SECONDARY_CONTAINER))
                    .text_size(rem(16.))
                    .line_height(rem(20.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(color(ColorRole::ON_SECONDARY_CONTAINER))
                    .child(major);
                let vendor = if java.vendor.trim().is_empty() {
                    t!("core.java.unknown_vendor")
                } else {
                    java.vendor.clone()
                };
                let kind = if java.is_jdk { "JDK" } else { "JRE" };
                let title = format!("{vendor} {kind} {}", java.version_string);
                let path_text = java.path.display().to_string();
                let arch_tag = div()
                    .px(px(8.))
                    .py(px(2.))
                    .rounded(px(6.))
                    .bg(color(ColorRole::SURFACE_CONTAINER_HIGH))
                    .child(ui::styled(
                        LABEL_MEDIUM,
                        ColorRole::ON_SURFACE_VARIANT,
                        java.arch.clone(),
                    ));
                let managed = self.is_managed_java_path(&java.path);
                let reveal_tip_text = t!("settings.java_reveal_in_file_manager");
                let reveal_path = java.path.clone();
                let reveal_button = IconButton::new(
                    ("settings-java-reveal", index),
                    symbol("folder_open"),
                    reveal_tip_text.clone(),
                )
                .disabled(!java.path.exists())
                .on_click(cx.listener(move |this, _, _, cx| this.reveal_java(&reveal_path, cx)));
                let reveal =
                    MaterialTooltip::plain(("settings-java-reveal-tip", index), reveal_tip_text)
                        .trigger(reveal_button);
                let remove_tip_text = if managed {
                    t!("settings.java_uninstall")
                } else {
                    t!("settings.java_disable_java")
                };
                let remove_java = java.clone();
                let remove_button = IconButton::new(
                    ("settings-java-remove", index),
                    symbol("delete"),
                    remove_tip_text.clone(),
                )
                .tone(ButtonTone::Danger)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_java_remove_confirm(&remove_java, cx)
                }));
                let remove =
                    MaterialTooltip::plain(("settings-java-remove-tip", index), remove_tip_text)
                        .trigger(remove_button);
                let trailing = div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(rem(4.))
                    .child(arch_tag)
                    .child(reveal)
                    .child(remove);
                let row = div()
                    .flex()
                    .items_center()
                    .gap(rem(12.))
                    .w_full()
                    .min_w_0()
                    .px(px(theme::SP16))
                    .py(px(10.))
                    .min_h(px(64.))
                    .child(badge)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(rem(2.))
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(ui::styled(BODY_LARGE, ColorRole::ON_SURFACE, title)),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(ui::styled(
                                        BODY_SMALL,
                                        ColorRole::ON_SURFACE_VARIANT,
                                        path_text,
                                    )),
                            ),
                    )
                    .child(trailing);
                tiles.push(SegmentTile::new(("settings-java-row", index), row).flush());
            }
        }
        let list_section = section_group(t!("settings.java_detected"), tiles);
        column = column.child(
            div()
                .flex()
                .flex_col()
                .gap(rem(theme::SP12))
                .w_full()
                .child(toolbar)
                .child(list_section),
        );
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
            Some(t!("settings.language_support")),
            crate::i18n::language_native_name(current_language),
            language_open,
            cx.listener(|this, open: &bool, _, cx| {
                set_settings_open(&mut this.ui.settings_open, "settings-language", *open);
                cx.notify();
            }),
            language_options,
        );
        column = column.child(section_group(t!("settings.language"), vec![language_tile]));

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

        let seed_preview = current_seed(&appearance);
        let custom_seed = match &appearance.theme_color {
            ThemeColorSetting::Custom(seed) => *seed,
            _ => seed_preview,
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
                ThemeColorSetting::Custom(custom_seed),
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
                        ThemeColorSetting::Custom(seed) => {
                            this.settings.appearance.theme_color = ThemeColorSetting::Custom(seed);
                        }
                        other => {
                            this.settings.appearance.theme_color = other;
                        }
                    }
                    this.save_settings_silent(cx);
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

        theme_tiles.push(
            ItemRow::new("settings-seed", t!("settings.theme_color_custom"))
                .trailing(
                    div()
                        .w(px(52.))
                        .h(px(28.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(color(ColorRole::OUTLINE_VARIANT))
                        .bg(rgb(seed_preview)),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_color_picker(window, cx);
                }))
                .into_tile(),
        );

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
            Some(style_description(appearance.theme_color_style)),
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
                cx.listener(move |this, _, _, cx| {
                    match kind {
                        0 => {
                            this.settings.appearance.background = BackgroundSetting::Default;
                            this.save_settings_silent(cx);
                        }
                        1 => {
                            let seed = current_seed(&this.settings.appearance);
                            this.settings.appearance.background = BackgroundSetting::Solid(seed);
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
            Some(t!("settings.background_support")),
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
                )),
        ));
        let opacity_open = self.ui.settings_open.as_deref() == Some("settings-opacity");
        bg_tiles.push(expandable_row(
            "settings-opacity",
            Some("opacity"),
            t!("settings.opacity"),
            Some(t!("settings.background_opacity_support")),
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
                ))),
        ));
        column = column.child(section_group(t!("settings.background"), bg_tiles));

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
                    MaterialButton::new("settings-font-reset")
                        .variant(ButtonVariant::Text)
                        .button_size(ButtonSize::Small)
                        .icon(symbol("undo"))
                        .child(t!("common.reset"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.inputs.clear("settings_font", window, cx);
                            if this.settings.appearance.font_family.is_some() {
                                this.settings.appearance.font_family = None;
                                this.save_settings_silent(cx);
                            }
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
                    MaterialButton::new("settings-log-font-reset")
                        .variant(ButtonVariant::Text)
                        .button_size(ButtonSize::Small)
                        .icon(symbol("undo"))
                        .child(t!("common.reset"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.inputs.clear("settings_log_font", window, cx);
                            if this.settings.appearance.log_font_family.is_some() {
                                this.settings.appearance.log_font_family = None;
                                this.save_settings_silent(cx);
                            }
                            cx.notify();
                        })),
                ),
        ));
        column = column.child(section_group(t!("settings.typography"), typography_tiles));

        // ---- Motion ----
        let motion_tiles = vec![switch_row(
            "settings-reduce-motion",
            t!("settings.reduce_motion"),
            Some(t!("settings.reduce_motion_support")),
            appearance.reduce_motion,
            cx.listener(|this, value: &bool, _, cx| {
                this.settings.appearance.reduce_motion = *value;
                theme::apply_motion(&this.settings.appearance, cx);
                this.save_settings_silent(cx);
                cx.notify();
            }),
        )];
        column = column.child(section_group(t!("settings.animation"), motion_tiles));

        // ---- Theme pack ----
        let mut pack_tiles = Vec::new();
        let pack_import_open =
            self.ui.settings_open.as_deref() == Some("settings-theme-pack-import");
        pack_tiles.push(expandable_row(
            "settings-theme-pack-import",
            Some("download"),
            t!("settings.import_theme_pack"),
            Some(t!("settings.import_theme_pack_support")),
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
            Some(t!("settings.export_theme_pack_support")),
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
        column = column.child(ui::secondary(t!("settings.auto_save_hint")));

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
                    Some(download_source_description(download.source)),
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
                    Some(download_source_description(
                        self.settings.version_list_source,
                    )),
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
        let cache_summary = download
            .cache_dir
            .clone()
            .unwrap_or_else(|| self.paths.cache_dir.clone())
            .display()
            .to_string();
        let cache_tile = expandable_row(
            "settings-cache",
            Some("folder"),
            t!("settings.cache_dir"),
            None,
            Some(cache_summary),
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

        column = column.child(ui::secondary(t!("settings.auto_save_hint")));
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

fn is_settings_text_key(key: &str) -> bool {
    matches!(
        key,
        "settings_bg_image"
            | "settings_opacity"
            | "settings_font"
            | "settings_log_font"
            | "settings_mirror"
            | "settings_cache"
            | "settings_proxy_host"
            | "settings_proxy_port"
            | "settings_proxy_user"
            | "game_memory_mb"
            | "game_min_memory"
            | "game_metaspace"
            | "game_natives_dir"
            | "game_window_w"
            | "game_window_h"
            | "game_language"
            | "game_jvm_args"
            | "game_args"
            | "game_env"
            | "game_pre_cmd"
            | "game_post_cmd"
            | "game_wrapper"
            | "game_run_path"
            | "game_renderer"
            | "game_quick_play"
    )
}

fn java_reveal_target(path: &std::path::Path) -> PathBuf {
    if let Some(parent) = path.parent() {
        if parent.file_name().is_some_and(|name| name == "bin")
            && parent
                .parent()
                .is_some_and(|home| home.join("release").is_file())
            && let Some(home) = parent.parent()
        {
            return home.to_path_buf();
        }
        if parent.is_dir() {
            return parent.to_path_buf();
        }
    }
    path.to_path_buf()
}

fn style_description(style: ThemeColorStyle) -> String {
    match style {
        ThemeColorStyle::TonalSpot => t!("settings.style_tonal_spot_desc"),
        ThemeColorStyle::Fidelity => t!("settings.style_fidelity_desc"),
        ThemeColorStyle::Vibrant => t!("settings.style_vibrant_desc"),
        ThemeColorStyle::Expressive => t!("settings.style_expressive_desc"),
        ThemeColorStyle::Neutral => t!("settings.style_neutral_desc"),
        ThemeColorStyle::Monochrome => t!("settings.style_monochrome_desc"),
    }
}

fn download_source_description(source: DownloadSource) -> String {
    match source {
        DownloadSource::Official => t!("settings.download_source_official_desc"),
        DownloadSource::Mirror => t!("settings.download_source_mirror_desc"),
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

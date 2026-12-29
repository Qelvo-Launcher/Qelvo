//! Launcher settings page: global presets, Java management, general options,
//! appearance/theme packs, download/proxy configuration and help/about tabs.

use crate::app::{AppView, symbol};
use crate::i18n as t;
use crate::nav::*;
use crate::pages::manage::choice_chip;
use crate::pages::{setting_row, text_field};
use crate::runtime::Command;
use crate::theme;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::download::CancellationToken;
use qelvo_core::settings::{
    BackgroundSetting, DownloadSource, ProxyMode, ThemeColorSetting, ThemeModeSetting,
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

const SEED_INVALID_HINT: &str = "种子色格式应为 #RRGGBB 或 RRGGBB";

fn multiline(text: &str) -> Div {
    let mut col = div().flex().flex_col().gap(rem(4.));
    for line in text.split('\n') {
        if line.trim().is_empty() {
            col = col.child(div().h(rem(6.)));
        } else {
            col = col.child(ui::label(line.to_string()));
        }
    }
    col
}

impl AppView {
    fn settings_scroll(&mut self, cx: &mut Context<Self>, column: Div) -> AnyElement {
        let handle = self.scroll_handle("settings");
        let content = crate::pages::page_column(cx, false, column);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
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
            SettingsTab::Help => {
                self.render_settings_text(t::SETTINGS_HELP, t::SETTINGS_HELP_BODY, cx)
            }
            SettingsTab::Feedback => {
                self.render_settings_text(t::SETTINGS_FEEDBACK, t::SETTINGS_FEEDBACK_BODY, cx)
            }
            SettingsTab::About => self.render_settings_about(cx),
        }
    }

    // ------------------------------------------------------------------
    // Java management
    // ------------------------------------------------------------------

    fn add_java_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.inputs.text("settings_java_add", cx).trim().to_string();
        if raw.is_empty() {
            self.set_status("请填写 Java 可执行文件或 JAVA_HOME 路径", true, cx);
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
                    anyhow::bail!("路径不存在：{}", p.display());
                }
                let java = qelvo_core::java::probe_java(&p, "手动添加")
                    .ok_or_else(|| anyhow::anyhow!("无法解析 Java 版本：{}", p.display()))?;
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
            format!("下载 Java {major} 运行时"),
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
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::SETTINGS_JAVA,
            Some("检测本机 Java、手动添加、禁用/移除，或从 Mojang 官方运行时清单下载并校验。"),
        ));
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
                format!("版本 {version} 的版本 JSON javaVersion.majorVersion"),
            ),
            None => (
                fallback_java_major(&mc_version),
                format!(
                    "版本号 {mc_version} 的参考值（尚未找到版本 JSON，实际启动始终以版本 JSON 为准）"
                ),
            ),
        };

        let mut tools = ui::card("settings-java-tools")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        MaterialButton::new("settings-java-refresh")
                            .variant(ButtonVariant::Filled)
                            .icon(symbol("refresh"))
                            .disabled(self.java_loading)
                            .child(if self.java_loading {
                                t::LOADING.to_string()
                            } else {
                                t::SETTINGS_JAVA_REFRESH.to_string()
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_java(cx))),
                    )
                    .child(
                        div().w(px(280.)).child(text_field(
                            "settings-java-add-field",
                            self.inputs.entity("settings_java_add"),
                            t::SETTINGS_JAVA_ADD_PH,
                        )),
                    )
                    .child(
                        MaterialButton::new("settings-java-add-button")
                            .variant(ButtonVariant::Tonal)
                            .icon(symbol("add"))
                            .child(t::SETTINGS_JAVA_ADD_BUTTON)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_java_path(window, cx)
                            })),
                    ),
            )
            .child(ui::divider())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(rem(2.))
                            .child(ui::label(t::SETTINGS_JAVA_DOWNLOAD))
                            .child(ui::secondary(format!(
                                "建议 Java {major}（来源：{major_source}）；下载源为 Mojang 官方清单，文件逐个校验 SHA-1。"
                            ))),
                    )
                    .child(
                        MaterialButton::new("settings-java-download")
                            .variant(ButtonVariant::Tonal)
                            .icon(symbol("download"))
                            .disabled(self.ui.loader_loading)
                            .child(t::SETTINGS_JAVA_DOWNLOAD_BUTTON)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.download_java_runtime(major, cx)
                            })),
                    ),
            );
        tools = tools.child(ui::secondary(
            "下载的运行时保存在启动器缓存目录；即使没有系统 Java，也能用下载的官方运行时启动游戏。",
        ));
        column = column.child(tools);

        let mut list = ui::card("settings-java-list")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(format!(
                "{}（{}）",
                t::SETTINGS_JAVA_DETECTED,
                self.settings.java_installations.len()
            )));
        if self.settings.java_installations.is_empty() {
            list = list.child(ui::empty_state(
                "settings-java-empty",
                t::SETTINGS_JAVA_EMPTY,
            ));
        }
        for (index, java) in self
            .settings
            .java_installations
            .clone()
            .into_iter()
            .enumerate()
        {
            let path = java.path.clone();
            let disabled = java.disabled;
            let path_toggle = path.clone();
            let path_remove = path.clone();
            let mut row = div()
                .flex()
                .flex_col()
                .gap(rem(4.))
                .p(rem(8.))
                .rounded(RADIUS_CARD)
                .bg(color(ColorRole::SURFACE_CONTAINER))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w(px(220.))
                                .child(ui::label(java.path.display().to_string()))
                                .child(ui::secondary(format!(
                                    "{} · Java {} · {} · {} · {}{}",
                                    java.version_string,
                                    java.major_version,
                                    java.vendor,
                                    java.arch,
                                    java.source,
                                    if disabled { " · 已禁用" } else { "" }
                                ))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(rem(4.))
                                .flex_wrap()
                                .child(
                                    MaterialButton::new(("settings-java-toggle", index))
                                        .variant(ButtonVariant::Tonal)
                                        .button_size(ButtonSize::Small)
                                        .child(if disabled {
                                            t::SETTINGS_JAVA_ENABLE.to_string()
                                        } else {
                                            t::SETTINGS_JAVA_DISABLE.to_string()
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
                                        })),
                                )
                                .child(
                                    MaterialButton::new(("settings-java-remove", index))
                                        .variant(ButtonVariant::Text)
                                        .tone(ButtonTone::Danger)
                                        .button_size(ButtonSize::Small)
                                        .child(t::SETTINGS_JAVA_REMOVE)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.settings
                                                .java_installations
                                                .retain(|j| j.path != path_remove);
                                            this.save_settings_silent(cx);
                                            this.set_status(
                                                "Java 已从列表移除（未删除磁盘文件）",
                                                false,
                                                cx,
                                            );
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(ui::divider())
                .child(ui::stat_row(
                    t::SETTINGS_JAVA_MAJOR,
                    java.major_version.to_string(),
                ))
                .child(ui::stat_row(t::SETTINGS_JAVA_VENDOR, java.vendor.clone()))
                .child(ui::stat_row(t::SETTINGS_JAVA_SOURCE, java.source.clone()));
            row = row.child(ui::secondary(
                "禁用/移除只影响启动器记录，不会卸载系统上的 Java。",
            ));
            list = list.child(row);
        }
        column = column.child(list);
        self.settings_scroll(cx, column)
    }

    // ------------------------------------------------------------------
    // General
    // ------------------------------------------------------------------

    fn save_client_id(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .inputs
            .text("settings_client_id", cx)
            .trim()
            .to_string();
        if value.is_empty() || value.len() > 128 || value.contains(char::is_whitespace) {
            self.set_status("Client ID 不能为空，且不能包含空白字符", true, cx);
            return;
        }
        match qelvo_core::config::save_client_id(&self.paths, &value) {
            Ok(()) => {
                self.inputs
                    .set("settings_client_id", value.clone(), window, cx);
                self.client_id_configured = true;
                self.client_id_source = "microsoft.json".into();
                self.set_status(
                    "Microsoft Client ID 已保存；请在 Azure 完成 API 权限审批后再登录。",
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(format!("{}保存 Client ID：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    fn save_curse_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .inputs
            .text("settings_curse_key", cx)
            .trim()
            .to_string();
        if value.is_empty() {
            let _ = self.secrets.delete("curseforge-api-key");
            self.ui.curse_api_key = None;
            self.inputs.clear("settings_curse_key", window, cx);
            self.set_status("CurseForge API Key 已清除", false, cx);
            cx.notify();
            return;
        }
        match self.secrets.save("curseforge-api-key", &value) {
            Ok(()) => {
                self.ui.curse_api_key = Some(value);
                self.inputs.clear("settings_curse_key", window, cx);
                if self.secrets.system_available() {
                    self.set_status("CurseForge API Key 已保存到系统密钥环", false, cx);
                } else {
                    self.set_status(
                        "未检测到系统密钥环：CurseForge API Key 仅保存在本次运行内存中，关闭后失效",
                        false,
                        cx,
                    );
                }
            }
            Err(e) => self.set_status(format!("保存 CurseForge API Key 失败：{e}"), true, cx),
        }
        cx.notify();
    }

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
            out.push_str(&format!("崩溃原因：{}\n", report.cause.title()));
            out.push_str(&format!("说明：{}\n", report.cause.explanation()));
            out.push_str(&format!("解决办法：{}\n", report.cause.solution()));
            if !report.matched_line.is_empty() {
                out.push_str(&format!("匹配行：{}\n", report.matched_line));
            }
            out.push_str(&format!("摘录：\n{}\n", report.excerpt.join("\n")));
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
                out.push_str(&format!("Qelvo {version} 启动器日志导出\n"));
                out.push_str(&format!(
                    "平台：{} {}\n\n",
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ));
                if let Some(crash) = crash_text {
                    out.push_str(&crash);
                    out.push('\n');
                }
                out.push_str("日志（导出前再次打码）：\n");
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::SETTINGS_GENERAL,
            Some("语言、更新检查、Microsoft Client ID 与日志导出。"),
        ));

        let mut lang_card = ui::card("settings-general-lang")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(4.))
            .child(setting_row(
                t::SETTINGS_LANGUAGE,
                Some("界面文案集中管理；当前版本仅提供简体中文。"),
                choice_chip("settings-lang-zh", t::SETTINGS_LANGUAGE_VALUE, true),
            ));
        lang_card = lang_card.child(ui::secondary(format!(
            "已保存语言：{}",
            self.settings.language
        )));
        column = column.child(lang_card);

        let mut updates = ui::card("settings-general-updates")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::SETTINGS_CHECK_UPDATES))
            .child(setting_row(
                "启动时检查更新",
                Some("更新包必须经过发布渠道签名验证；未配置渠道与公钥前不会下载或安装。"),
                MaterialSwitch::new("settings-check-updates", "启动时检查更新")
                    .show_label(false)
                    .checked(self.settings.check_updates)
                    .on_change(cx.listener(|this, value: &bool, _, cx| {
                        this.settings.check_updates = *value;
                        this.save_settings_silent(cx);
                        if *value {
                            this.set_status(t::UPDATE_BLOCKED, true, cx);
                        }
                        cx.notify();
                    })),
            ))
            .child(ui::warning_box(
                "settings-update-blocked",
                t::UPDATE_BLOCKED,
            ))
            .child(
                MaterialButton::new("settings-check-updates-button")
                    .variant(ButtonVariant::Tonal)
                    .icon(symbol("update"))
                    .child(t::SETTINGS_CHECK_UPDATES)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.set_status(t::UPDATE_BLOCKED, true, cx);
                    })),
            );
        updates = updates.child(ui::secondary(
            "当前没有配置发布渠道和签名公钥，因此更新检查标记为受阻；不会进行网络自更新。",
        ));
        column = column.child(updates);

        let client_card = ui::card("settings-general-client")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::SETTINGS_CLIENT_ID))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div().flex_1().min_w(px(240.)).child(text_field(
                            "settings-client-field",
                            self.inputs.entity("settings_client_id"),
                            t::SETTINGS_CLIENT_ID_PH,
                        )),
                    )
                    .child(
                        MaterialButton::new("settings-client-save")
                            .variant(ButtonVariant::Filled)
                            .icon(symbol("save"))
                            .child(t::SETTINGS_SAVE_CLIENT_ID)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save_client_id(window, cx)
                            })),
                    ),
            )
            .child(ui::stat_row(
                "当前来源",
                format!(
                    "{}（{}）",
                    self.client_id_source,
                    if self.client_id_configured {
                        "已配置"
                    } else {
                        "未配置"
                    }
                ),
            ))
            .child(ui::secondary(
                "Qelvo 不内置或借用其他启动器的 Client ID。请按 docs/AZURE_SETUP.md 注册自己的 Azure 应用并申请 Minecraft API 权限；审批通过前微软登录会被拒绝（不会绕过正版验证）。",
            ));
        column = column.child(client_card);

        let mut curse_card = ui::card("settings-general-curse")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title("CurseForge API Key（可选）"))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().flex_1().min_w(px(240.)).child(text_field(
                        "settings-curse-field",
                        self.inputs.entity("settings_curse_key"),
                        "仅保存在系统密钥环或本次运行内存，不写入设置文件",
                    )))
                    .child(
                        MaterialButton::new("settings-curse-save")
                            .variant(ButtonVariant::Tonal)
                            .icon(symbol("save"))
                            .child(t::SAVE)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_curse_key(window, cx)),
                            ),
                    ),
            )
            .child(ui::secondary(if self.ui.curse_api_key.is_some() {
                "已配置 CurseForge API Key；CurseForge 搜索可用。"
            } else {
                t::CURSEFORGE_BLOCKED
            }));
        if let Some(warning) = self.secrets.warning_message() {
            curse_card = curse_card.child(ui::warning_box("settings-general-keyring", warning));
        }
        column = column.child(curse_card);

        let mut logs_card = ui::card("settings-general-logs")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::SETTINGS_EXPORT_LOGS))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div().flex_1().min_w(px(240.)).child(text_field(
                            "settings-export-logs-field",
                            self.inputs.entity("settings_export_logs"),
                            t::SETTINGS_EXPORT_LOGS_PH,
                        )),
                    )
                    .child(
                        MaterialButton::new("settings-export-logs-button")
                            .variant(ButtonVariant::Tonal)
                            .icon(symbol("download"))
                            .child(t::SETTINGS_EXPORT_LOGS_BUTTON)
                            .on_click(cx.listener(|this, _, _, cx| this.export_launcher_logs(cx))),
                    ),
            )
            .child(ui::secondary(
                "留空时导出到启动器日志目录的 qelvo-export.log。导出内容会再次移除令牌、授权码与常见密钥字段。",
            ));
        if let Some(path) = &self.ui.selected_log_export {
            logs_card = logs_card.child(ui::success_box(
                "settings-export-logs-last",
                format!("上次导出：{path}"),
            ));
        }
        column = column.child(logs_card);
        let _ = window;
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

        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::SETTINGS_APPEARANCE,
            Some("主题模式、动态种子色、背景、字体、动画与主题包；所有颜色通过语义角色使用。"),
        ));

        // Theme mode.
        let mut mode_chips: Vec<AnyElement> = Vec::new();
        for (i, (mode, label)) in [
            (ThemeModeSetting::System, t::SETTINGS_THEME_MODE_SYSTEM),
            (ThemeModeSetting::Light, t::SETTINGS_THEME_MODE_LIGHT),
            (ThemeModeSetting::Dark, t::SETTINGS_THEME_MODE_DARK),
        ]
        .into_iter()
        .enumerate()
        {
            mode_chips.push(
                choice_chip(
                    ("settings-theme-mode", i),
                    label,
                    appearance.theme_mode == mode,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    this.settings.appearance.theme_mode = mode;
                    this.save_settings_silent(cx);
                    this.ui.settings_appearance_loaded = false;
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        let mut mode_card = ui::card("settings-appearance-mode")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::SETTINGS_THEME_MODE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .children(mode_chips),
            );
        mode_card = mode_card.child(ui::secondary(format!(
            "当前生效模式：{}；浅色与深色均使用 Material 3 语义角色。",
            match appearance.theme_mode {
                ThemeModeSetting::System => "跟随系统",
                ThemeModeSetting::Light => "浅色",
                ThemeModeSetting::Dark => "深色",
            }
        )));
        column = column.child(mode_card);

        // Theme color.
        let mut color_chips: Vec<AnyElement> = Vec::new();
        let custom_seed = match &appearance.theme_color {
            ThemeColorSetting::Custom(seed) => Some(*seed),
            _ => parse_seed(&self.inputs.text("settings_seed", cx)),
        };
        for (i, (label, color)) in [
            (t::SETTINGS_THEME_COLOR_DEFAULT, ThemeColorSetting::Default),
            (
                t::SETTINGS_THEME_COLOR_SYSTEM,
                ThemeColorSetting::FollowSystem,
            ),
            (
                t::SETTINGS_THEME_COLOR_CUSTOM,
                ThemeColorSetting::Custom(custom_seed.unwrap_or(theme::DEFAULT_CUSTOM_SEED)),
            ),
            (
                t::SETTINGS_THEME_COLOR_BACKGROUND,
                ThemeColorSetting::FollowBackground,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = match (&appearance.theme_color, &color) {
                (ThemeColorSetting::Custom(_), ThemeColorSetting::Custom(_)) => true,
                (a, b) => a == b,
            };
            let _seed = match &color {
                ThemeColorSetting::Custom(seed) => *seed,
                _ => 0,
            };
            color_chips.push(
                choice_chip(("settings-theme-color", i), label, selected)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        match color.clone() {
                            ThemeColorSetting::Custom(_) => {
                                let text = this.inputs.text("settings_seed", cx);
                                match parse_seed(&text) {
                                    Some(seed) => {
                                        this.settings.appearance.theme_color =
                                            ThemeColorSetting::Custom(seed);
                                        this.save_settings_silent(cx);
                                    }
                                    None => {
                                        this.set_status(SEED_INVALID_HINT, true, cx);
                                    }
                                }
                            }
                            other => {
                                this.settings.appearance.theme_color = other;
                                this.save_settings_silent(cx);
                            }
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let mut color_card = ui::card("settings-appearance-color")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::SETTINGS_THEME_COLOR))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .children(color_chips),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div().w(px(200.)).child(text_field(
                            "settings-seed-field",
                            self.inputs.entity("settings_seed"),
                            t::SETTINGS_THEME_SEED_PH,
                        )),
                    )
                    .child(
                        MaterialButton::new("settings-seed-apply")
                            .variant(ButtonVariant::Tonal)
                            .icon(symbol("palette"))
                            .child(t::SETTINGS_APPLY_SEED)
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
                                            format!("主题种子色已应用：{}", format_seed(seed)),
                                            false,
                                            cx,
                                        );
                                    }
                                    None => {
                                        this.set_status(SEED_INVALID_HINT, true, cx);
                                    }
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(ui::secondary(
                "“跟随背景图”从纯色种子或背景图片路径推导稳定种子；未选择背景时回退到默认配色。“跟随系统”目前使用中性基线色（系统强调色来源未实现，标记为未验证）。",
            ));
        color_card = color_card.child(ui::secondary(format!(
            "当前主题色：{}",
            match &appearance.theme_color {
                ThemeColorSetting::Default => "默认".to_string(),
                ThemeColorSetting::FollowSystem => "跟随系统".to_string(),
                ThemeColorSetting::Custom(seed) => format!("自定义 {}", format_seed(*seed)),
                ThemeColorSetting::FollowBackground => "跟随背景".to_string(),
            }
        )));
        column = column.child(color_card);

        // Background.
        let mut bg_chips: Vec<AnyElement> = Vec::new();
        for (i, (label, kind)) in [
            (t::SETTINGS_BACKGROUND_DEFAULT, 0usize),
            (t::SETTINGS_BACKGROUND_SOLID, 1usize),
            (t::SETTINGS_BACKGROUND_IMAGE, 2usize),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = matches!(
                (&appearance.background, kind),
                (BackgroundSetting::Default, 0)
                    | (BackgroundSetting::Solid(_), 1)
                    | (BackgroundSetting::Image(_), 2)
            );
            bg_chips.push(
                choice_chip(("settings-bg-kind", i), label, selected)
                    .on_toggle(cx.listener(move |this, _, window, cx| {
                        match kind {
                            0 => {
                                this.settings.appearance.background = BackgroundSetting::Default;
                                this.save_settings_silent(cx);
                            }
                            1 => {
                                let text = this.inputs.text("settings_seed", cx);
                                let seed = parse_seed(&text).unwrap_or(theme::DEFAULT_CUSTOM_SEED);
                                this.settings.appearance.background =
                                    BackgroundSetting::Solid(seed);
                                this.inputs
                                    .set("settings_seed", format_seed(seed), window, cx);
                                this.save_settings_silent(cx);
                            }
                            _ => {
                                let text = this.inputs.text("settings_bg_image", cx);
                                let raw = text.trim();
                                if raw.is_empty() {
                                    this.set_status("请先填写背景图片路径", true, cx);
                                } else if !PathBuf::from(raw).is_file() {
                                    this.set_status(format!("背景图片不存在：{raw}"), true, cx);
                                } else {
                                    this.settings.appearance.background =
                                        BackgroundSetting::Image(PathBuf::from(raw));
                                    this.save_settings_silent(cx);
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let bg_card = ui::card("settings-appearance-bg")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::SETTINGS_BACKGROUND))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .children(bg_chips),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().w(px(300.)).child(text_field(
                        "settings-bg-field",
                        self.inputs.entity("settings_bg_image"),
                        t::SETTINGS_BACKGROUND_IMAGE_PH,
                    )))
                    .child(
                        MaterialButton::new("settings-bg-apply")
                            .variant(ButtonVariant::Tonal)
                            .child(t::SETTINGS_APPLY_BACKGROUND)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let raw = this.inputs.text("settings_bg_image", cx);
                                let raw = raw.trim();
                                if raw.is_empty() {
                                    this.set_status("请先填写背景图片路径", true, cx);
                                } else if !PathBuf::from(raw).is_file() {
                                    this.set_status(format!("背景图片不存在：{raw}"), true, cx);
                                } else {
                                    this.settings.appearance.background =
                                        BackgroundSetting::Image(PathBuf::from(raw));
                                    this.save_settings_silent(cx);
                                    this.set_status("背景已应用", false, cx);
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(ui::secondary(format!(
                "当前背景：{}",
                match &appearance.background {
                    BackgroundSetting::Default => "默认".to_string(),
                    BackgroundSetting::Solid(seed) => format!("纯色 {}", format_seed(*seed)),
                    BackgroundSetting::Image(path) => {
                        format!("图片 {}", path.display())
                    }
                }
            )))
            .child(ui::secondary(
                "背景图片仅从本机路径读取；图片不存在时不会上传或回退到网络资源。",
            ));
        column = column.child(bg_card);

        // Opacity & text scale.
        let mut display = ui::card("settings-appearance-display")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title("不透明度与文字缩放"))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().w(px(140.)).child(text_field(
                        "settings-opacity-field",
                        self.inputs.entity("settings_opacity"),
                        format!("当前 {:.0}%", appearance.opacity * 100.0),
                    )))
                    .child(
                        MaterialButton::new("settings-opacity-apply")
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child("应用不透明度")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let text = this.inputs.text("settings_opacity", cx);
                                match text.trim().parse::<f32>() {
                                    Ok(value) if (0.2..=1.0).contains(&value) => {
                                        this.settings.appearance.opacity = value;
                                        this.save_settings_silent(cx);
                                        this.set_status("不透明度已保存", false, cx);
                                    }
                                    _ => this.set_status(
                                        "不透明度必须是 0.2 到 1.0 之间的小数",
                                        true,
                                        cx,
                                    ),
                                }
                                cx.notify();
                            })),
                    ),
            );
        let mut scale_chips: Vec<AnyElement> = Vec::new();
        for (i, (label, value)) in [
            ("100%", 1.0f32),
            ("110%", 1.1),
            ("125%", 1.25),
            ("150%", 1.5),
        ]
        .into_iter()
        .enumerate()
        {
            let current = (appearance.text_scale - value).abs() < 0.01;
            scale_chips.push(
                choice_chip(("settings-text-scale", i), label, current)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        this.settings.appearance.text_scale = value;
                        this.save_settings_silent(cx);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        display = display.child(
            div()
                .flex()
                .items_center()
                .gap(rem(8.))
                .flex_wrap()
                .child(ui::label("文字缩放"))
                .children(scale_chips),
        );
        column = column.child(display);

        // Fonts.
        let font_card = ui::card("settings-appearance-font")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::SETTINGS_FONT))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div().flex_1().min_w(px(220.)).child(text_field(
                            "settings-font-field",
                            self.inputs.entity("settings_font"),
                            t::SETTINGS_FONT_PH,
                        )),
                    )
                    .child(
                        MaterialButton::new("settings-font-apply")
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t::SAVE)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let value = this.inputs.text("settings_font", cx);
                                let trimmed = value.trim();
                                this.settings.appearance.font_family =
                                    (!trimmed.is_empty()).then(|| trimmed.to_string());
                                this.save_settings_silent(cx);
                                this.set_status("界面字体设置已保存", false, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div().flex_1().min_w(px(220.)).child(text_field(
                            "settings-log-font-field",
                            self.inputs.entity("settings_log_font"),
                            t::SETTINGS_LOG_FONT_PH,
                        )),
                    )
                    .child(
                        MaterialButton::new("settings-log-font-apply")
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t::SAVE)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let value = this.inputs.text("settings_log_font", cx);
                                let trimmed = value.trim();
                                this.settings.appearance.log_font_family =
                                    (!trimmed.is_empty()).then(|| trimmed.to_string());
                                this.save_settings_silent(cx);
                                this.set_status("日志字体设置已保存", false, cx);
                                cx.notify();
                            })),
                    ),
            )
            .child(ui::secondary(
                "字体需要本机已安装；留空时回退到内置字体与系统中文字体回退链（实际字体渲染效果需运行验证）。",
            ));
        column = column.child(font_card);

        // Motion.
        let mut motion = ui::card("settings-appearance-motion")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(6.))
            .child(ui::section_title("动画"))
            .child(setting_row(
                t::SETTINGS_REDUCE_MOTION,
                Some("关闭过渡动画，减少视觉运动。"),
                MaterialSwitch::new("settings-reduce-motion", t::SETTINGS_REDUCE_MOTION)
                    .show_label(false)
                    .checked(appearance.reduce_motion)
                    .on_change(cx.listener(|this, value: &bool, _, cx| {
                        this.settings.appearance.reduce_motion = *value;
                        theme::apply_motion(&this.settings.appearance, cx);
                        this.save_settings_silent(cx);
                        cx.notify();
                    })),
            ))
            .child(setting_row(
                t::SETTINGS_CLOSE_ANIMATION,
                Some("关闭窗口时播放收起动画。"),
                MaterialSwitch::new("settings-close-animation", t::SETTINGS_CLOSE_ANIMATION)
                    .show_label(false)
                    .checked(appearance.close_animation)
                    .on_change(cx.listener(|this, value: &bool, _, cx| {
                        this.settings.appearance.close_animation = *value;
                        this.save_settings_silent(cx);
                        cx.notify();
                    })),
            ));
        motion = motion.child(ui::secondary(
            "“关闭窗口动画”当前仅保存偏好；窗口关闭动画的实现标记为未验证。",
        ));
        column = column.child(motion);

        // Theme pack.
        let mut pack = ui::card("settings-appearance-pack")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::SETTINGS_THEME_PACK))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div().flex_1().min_w(px(220.)).child(text_field(
                            "settings-theme-pack-field",
                            self.inputs.entity("settings_theme_pack"),
                            t::SETTINGS_THEME_PACK_PH,
                        )),
                    )
                    .child(
                        MaterialButton::new("settings-theme-pack-import")
                            .variant(ButtonVariant::Filled)
                            .icon(symbol("download"))
                            .child(t::SETTINGS_IMPORT_THEME_PACK)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let raw = this.inputs.text("settings_theme_pack", cx);
                                let raw = raw.trim().to_string();
                                if raw.is_empty() {
                                    this.set_status("请填写主题包 zip 路径", true, cx);
                                } else if !PathBuf::from(&raw).is_file() {
                                    this.set_status(format!("主题包不存在：{raw}"), true, cx);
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
            )
            .child(ui::secondary(
                "主题包是不可信输入：仅读取 zip 内单个 theme.json，拒绝符号链接、路径穿越、未知文件与超限配置，并强制限制数值范围；不会被赋予自定义命令。",
            ))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div().flex_1().min_w(px(220.)).child(text_field(
                            "settings-theme-export-field",
                            self.inputs.entity("settings_export_theme"),
                            t::SETTINGS_EXPORT_THEME_PACK_PH,
                        )),
                    )
                    .child(
                        MaterialButton::new("settings-theme-pack-export")
                            .variant(ButtonVariant::Tonal)
                            .icon(symbol("share"))
                            .child(t::SETTINGS_EXPORT_THEME_PACK)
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
            );
        if let Some(status) = &self.ui.theme_pack_status {
            pack = pack.child(ui::info_box("settings-theme-pack-status", status.clone()));
        }
        if let Some(status) = &self.ui.export_theme_status {
            pack = pack.child(ui::info_box("settings-theme-export-status", status.clone()));
        }
        column = column.child(pack);

        self.settings_scroll(cx, column)
    }

    // ------------------------------------------------------------------
    // Download & proxy settings
    // ------------------------------------------------------------------

    fn save_download_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mirror = self.inputs.text("settings_mirror", cx).trim().to_string();
        let cache = self.inputs.text("settings_cache", cx).trim().to_string();
        let proxy_url = self
            .inputs
            .text("settings_proxy_url", cx)
            .trim()
            .to_string();
        let proxy_user = self
            .inputs
            .text("settings_proxy_user", cx)
            .trim()
            .to_string();
        let proxy_pass = self.inputs.text("settings_proxy_pass", cx);

        if !mirror.is_empty() && !mirror.starts_with("https://") {
            self.set_status("镜像地址必须使用 https://", true, cx);
            return;
        }
        if self.settings.download.source == DownloadSource::Mirror && mirror.is_empty() {
            self.set_status("启用镜像时必须填写 https:// 镜像地址", true, cx);
            return;
        }
        let mode = self.settings.download.proxy.mode;
        match mode {
            ProxyMode::Http => {
                if proxy_url.is_empty()
                    || !(proxy_url.starts_with("http://") || proxy_url.starts_with("https://"))
                {
                    self.set_status("HTTP 代理地址必须以 http:// 或 https:// 开头", true, cx);
                    return;
                }
            }
            ProxyMode::Socks => {
                if proxy_url.is_empty()
                    || !(proxy_url.starts_with("socks5://")
                        || proxy_url.starts_with("socks5h://")
                        || proxy_url.starts_with("socks://"))
                {
                    self.set_status(
                        "SOCKS 代理地址必须以 socks5://、socks5h:// 或 socks:// 开头",
                        true,
                        cx,
                    );
                    return;
                }
            }
            ProxyMode::None | ProxyMode::System => {}
        }
        self.settings.download.mirror_base_url = mirror;
        self.settings.download.cache_dir = (!cache.is_empty()).then(|| PathBuf::from(&cache));
        self.settings.download.proxy.url = proxy_url;
        self.settings.download.proxy.username = proxy_user;
        self.settings.download.concurrency = self.settings.download.concurrency.clamp(1, 64);
        self.settings.download.verify_official_hash = true;
        let mut note = String::new();
        if !proxy_pass.is_empty() {
            if self.secrets.save("proxy-password", &proxy_pass).is_ok() {
                self.proxy_password = Some(proxy_pass);
                if !self.secrets.system_available() {
                    note = "；未检测到系统密钥环，代理密码仅保存在本次运行内存中".into();
                }
                self.inputs.clear("settings_proxy_pass", window, cx);
            } else {
                self.set_status(
                    "无法保存代理密码：系统密钥环不可用，且不允许明文回退",
                    true,
                    cx,
                );
                return;
            }
        }
        if let Err(e) = self.settings.save(&self.paths.settings_file()) {
            self.set_status(format!("{} 保存下载设置：{e}", t::ERROR_PREFIX), true, cx);
            return;
        }
        self.ui.mirror_ok = self.settings.download.source == DownloadSource::Official
            || self
                .settings
                .download
                .mirror_base_url
                .starts_with("https://");
        self.set_status(format!("{}{note}", t::DOWNLOAD_SETTINGS_SAVED), false, cx);
        cx.notify();
    }

    fn render_settings_download(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let download = self.settings.download.clone();
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::SETTINGS_DOWNLOAD,
            Some("下载源、并发、缓存、代理；镜像默认关闭，所有下载仍按官方元数据校验哈希。"),
        ));

        let mut source_card = ui::card("settings-download-source")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title(t::SETTINGS_DOWNLOAD_SOURCE));
        let official = download.source == DownloadSource::Official;
        source_card = source_card
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        choice_chip(
                            "settings-source-official",
                            t::SETTINGS_DOWNLOAD_SOURCE_OFFICIAL,
                            official,
                        )
                        .on_toggle(cx.listener(|this, _, _, cx| {
                            this.settings.download.source = DownloadSource::Official;
                            this.save_settings_silent(cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        choice_chip(
                            "settings-source-mirror",
                            t::SETTINGS_DOWNLOAD_SOURCE_MIRROR,
                            !official,
                        )
                        .on_toggle(cx.listener(|this, _, _, cx| {
                            this.settings.download.source = DownloadSource::Mirror;
                            this.save_settings_silent(cx);
                            cx.notify();
                        })),
                    ),
            )
            .child(ui::warning_box(
                "settings-download-hash-note",
                t::SETTINGS_VERIFY_HASH_NOTE,
            ))
            .child(setting_row(
                "始终校验官方哈希",
                Some("该选项固定开启，不允许关闭。"),
                MaterialSwitch::new("settings-verify-hash", "始终校验官方哈希")
                    .show_label(false)
                    .checked(true)
                    .disabled(true),
            ));
        source_card = source_card.child(ui::secondary(
            "官方源为 Mojang/Modrinth/CurseForge 的官方 HTTPS 域名；镜像只替换下载 URL，校验哈希仍来自官方元数据。",
        ));
        column = column.child(source_card);

        let mut mirror_card = ui::card("settings-download-mirror")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title("镜像与缓存"))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(div().flex_1().min_w(px(240.)).child(text_field(
                        "settings-mirror-field",
                        self.inputs.entity("settings_mirror"),
                        "https:// 镜像基础地址（默认留空）",
                    )))
                    .child(div().flex_1().min_w(px(220.)).child(text_field(
                        "settings-cache-field",
                        self.inputs.entity("settings_cache"),
                        t::SETTINGS_CACHE_DIR_PH,
                    ))),
            );
        let mut conc_chips: Vec<AnyElement> = Vec::new();
        for (i, value) in [4usize, 8, 16, 32].into_iter().enumerate() {
            let selected = download.concurrency == value;
            conc_chips.push(
                choice_chip(
                    ("settings-concurrency", i),
                    format!("{value} 线程"),
                    selected,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    this.settings.download.concurrency = value;
                    this.save_settings_silent(cx);
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        mirror_card = mirror_card.child(
            div()
                .flex()
                .items_center()
                .gap(rem(8.))
                .flex_wrap()
                .child(ui::label(t::SETTINGS_CONCURRENCY))
                .children(conc_chips)
                .child(ui::secondary(format!(
                    "当前 {}（允许 1–64）",
                    download.concurrency
                ))),
        );
        if !official {
            mirror_card = mirror_card.child(ui::warning_box(
                "settings-mirror-warning",
                "已选择镜像下载源：请确保地址可信并使用 HTTPS；镜像服务器不可用时可切回官方源。",
            ));
        }
        column = column.child(mirror_card);

        let mut proxy_card = ui::card("settings-download-proxy")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(8.))
            .child(ui::section_title("代理"));
        let mut proxy_chips: Vec<AnyElement> = Vec::new();
        for (i, (label, mode)) in [
            (t::SETTINGS_PROXY_SYSTEM, ProxyMode::System),
            (t::SETTINGS_PROXY_NONE, ProxyMode::None),
            (t::SETTINGS_PROXY_HTTP, ProxyMode::Http),
            (t::SETTINGS_PROXY_SOCKS, ProxyMode::Socks),
        ]
        .into_iter()
        .enumerate()
        {
            proxy_chips.push(
                choice_chip(
                    ("settings-proxy-mode", i),
                    label,
                    download.proxy.mode == mode,
                )
                .on_toggle(cx.listener(move |this, _, _, cx| {
                    this.settings.download.proxy.mode = mode;
                    this.save_settings_silent(cx);
                    cx.notify();
                }))
                .into_any_element(),
            );
        }
        proxy_card = proxy_card
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(ui::label(t::SETTINGS_PROXY_MODE))
                    .children(proxy_chips),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(
                        div().flex_1().min_w(px(200.)).child(text_field(
                            "settings-proxy-url-field",
                            self.inputs.entity("settings_proxy_url"),
                            t::SETTINGS_PROXY_URL_PH,
                        )),
                    )
                    .child(
                        div().w(px(160.)).child(text_field(
                            "settings-proxy-user-field",
                            self.inputs.entity("settings_proxy_user"),
                            t::SETTINGS_PROXY_USER,
                        )),
                    )
                    .child(
                        div().w(px(200.)).child(text_field(
                            "settings-proxy-pass-field",
                            self.inputs.entity("settings_proxy_pass"),
                            t::SETTINGS_PROXY_PASS,
                        )),
                    ),
            )
            .child(ui::secondary(
                "代理密码不会写入 settings.json：仅保存到系统密钥环；无密钥环时仅保留在本次运行内存中并明确提示，关闭后需重新输入。",
            ));
        if let Some(warning) = self.secrets.warning_message() {
            proxy_card = proxy_card.child(ui::warning_box("settings-proxy-keyring", warning));
        }
        column = column.child(proxy_card);

        column = column.child(
            div()
                .flex()
                .items_center()
                .gap(rem(12.))
                .flex_wrap()
                .child(
                    MaterialButton::new("settings-download-save")
                        .variant(ButtonVariant::Filled)
                        .icon(symbol("save"))
                        .child(t::SETTINGS_SAVE_DOWNLOAD)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.save_download_settings(window, cx)
                        })),
                )
                .child(ui::secondary("修改地址/缓存/代理后点击保存生效。")),
        );
        self.settings_scroll(cx, column)
    }

    // ------------------------------------------------------------------
    // Help / feedback / about
    // ------------------------------------------------------------------

    fn render_settings_text(
        &mut self,
        title: &'static str,
        body: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(title, None));
        column = column.child(
            ui::card("settings-text-card")
                .p(rem(16.))
                .flex()
                .flex_col()
                .gap(rem(8.))
                .child(multiline(body)),
        );
        self.settings_scroll(cx, column)
    }

    fn render_settings_about(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(t::SETTINGS_ABOUT, None));
        column = column.child(
            ui::card("settings-about-body")
                .p(rem(16.))
                .flex()
                .flex_col()
                .gap(rem(8.))
                .child(multiline(t::SETTINGS_ABOUT_BODY)),
        );
        let mut device = ui::card("settings-about-device")
            .p(rem(16.))
            .flex()
            .flex_col()
            .gap(rem(4.))
            .child(ui::section_title(t::SETTINGS_ABOUT_DEVICE))
            .child(ui::stat_row(
                "操作系统 / 架构",
                format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            ))
            .child(ui::stat_row("启动器版本", env!("CARGO_PKG_VERSION")))
            .child(ui::stat_row(
                "配置目录",
                self.paths.config_dir.display().to_string(),
            ))
            .child(ui::stat_row(
                "数据目录",
                self.paths.data_dir.display().to_string(),
            ))
            .child(ui::stat_row(
                "缓存目录",
                self.paths.cache_dir.display().to_string(),
            ))
            .child(ui::stat_row(
                "默认游戏目录",
                self.paths.default_game_dir.display().to_string(),
            ))
            .child(ui::stat_row(
                "日志目录",
                self.paths.logs_dir().display().to_string(),
            ))
            .child(ui::stat_row(
                "密钥存储",
                if self.secrets.system_available() {
                    "系统密钥环（qelvo）"
                } else {
                    "内存回退（无系统密钥环，无明文回退）"
                },
            ))
            .child(ui::stat_row(
                "Microsoft Client ID",
                format!(
                    "{}（{}）",
                    if self.client_id_configured {
                        "已配置"
                    } else {
                        "未配置"
                    },
                    self.client_id_source
                ),
            ))
            .child(ui::stat_row(
                "CurseForge API Key",
                if self.ui.curse_api_key.is_some() {
                    "已配置"
                } else {
                    "未配置（受阻）"
                },
            ))
            .child(ui::stat_row("更新渠道", "未配置（受阻）"))
            .child(ui::stat_row(
                "界面引擎",
                "GPUI + gpui-kit-material（Material 3）",
            ));
        if let Some(warning) = self.secrets.warning_message() {
            device = device.child(ui::warning_box("settings-about-keyring", warning));
        }
        column = column.child(device);
        self.settings_scroll(cx, column)
    }
}

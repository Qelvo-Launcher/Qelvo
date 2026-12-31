//! Accounts page: Microsoft device-code login, offline accounts and authlib
//! servers, with clear ownership-verification gating.

use crate::app::{AccountsAddMode, AppView, ConfirmAction, Modal};
use crate::pages::{BrowseRequest, browse_button_for, scroll_page, text_field};
use crate::runtime::Command;
use crate::state::{AccountKind, AccountRecord, LoginDialog};
use crate::t;
use crate::theme;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::accounts::create_offline_account;
use qelvo_core::config::load_client_id;
use qelvo_core::download::CancellationToken;
use std::time::Duration;

impl AppView {
    pub fn start_microsoft_login(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.client_id_configured {
            self.set_status(t!("diagnostics.client_id_missing"), true, cx);
            return;
        }
        let client_id = match load_client_id(&self.paths) {
            Ok(cfg) => cfg.client_id,
            Err(e) => {
                self.set_status(t!("common.error_detail", error = (e)), true, cx);
                return;
            }
        };
        let Some(client_id) = client_id.filter(|s| !s.trim().is_empty()) else {
            self.client_id_configured = false;
            self.set_status(t!("diagnostics.client_id_missing"), true, cx);
            return;
        };
        let cancel = CancellationToken::new();
        self.login = Some(LoginDialog {
            user_code: None,
            verification_url: String::new(),
            status: t!("accounts.device_wait").to_string(),
            failure: None,
            cancel: cancel.clone(),
            waiting: true,
            expires_at: None,
        });
        self.ui.accounts_add_mode = AccountsAddMode::Microsoft;
        self.runtime.send(Command::MicrosoftLogin {
            client_id,
            http: self.http(),
            cancel,
        });
        self.kick_poll(cx);
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let keep = weak
                    .update(cx, |this, cx| {
                        if this.login.as_ref().is_some_and(|l| l.waiting) {
                            cx.notify();
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub fn add_offline_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_verified_microsoft() {
            self.set_status(t!("diagnostics.login_blocked_offline"), true, cx);
            return;
        }
        let name = self.inputs.text("acct_offline_name", cx);
        let uuid = self.inputs.text("acct_offline_uuid", cx);
        let custom = (!uuid.trim().is_empty()).then_some(uuid.trim());
        match create_offline_account(name.trim(), custom) {
            Ok(account) => {
                let mut record = AccountRecord::from_core(&account);
                record.refresh_token.clear();
                self.current_account = Some(record.id.clone());
                self.accounts.push(record);
                self.save_accounts(cx);
                self.inputs.clear("acct_offline_name", window, cx);
                self.inputs.clear("acct_offline_uuid", window, cx);
                self.set_status(t!("accounts.saved"), false, cx);
            }
            Err(e) => self.ui.account_error = Some(e.to_string()),
        }
        cx.notify();
    }

    pub fn add_authlib_server(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let verified = self.has_verified_microsoft();
        let name = self.inputs.text("acct_authlib_name", cx);
        let url = self.inputs.text("acct_authlib_url", cx);
        match self
            .ui
            .authlib
            .add(name.trim(), url.trim(), false, verified)
        {
            Ok(_) => {
                if let Err(e) = self.ui.authlib.save(&self.paths.authlib_file()) {
                    self.set_status(t!("common.error_detail", error = (e)), true, cx);
                } else {
                    self.inputs.clear("acct_authlib_name", window, cx);
                    self.inputs.clear("acct_authlib_url", window, cx);
                    self.ui.account_error = None;
                    self.set_status(t!("accounts.saved"), false, cx);
                }
            }
            Err(e) => self.ui.account_error = Some(e.to_string()),
        }
        cx.notify();
    }

    pub fn remove_authlib_server(&mut self, url: &str, cx: &mut Context<Self>) {
        if self.ui.authlib.remove(url) {
            let _ = self.ui.authlib.save(&self.paths.authlib_file());
            self.set_status(t!("accounts.authentication_server_removed"), false, cx);
        }
        cx.notify();
    }

    pub fn authlib_login(
        &mut self,
        server_url: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_verified_microsoft() {
            self.ui.account_error = Some(t!("diagnostics.login_blocked_offline").to_string());
            cx.notify();
            return;
        }
        if self.ui.authlib_logging {
            return;
        }
        let username = self.inputs.text("acct_authlib_user", cx).trim().to_string();
        let password = self.inputs.text("acct_authlib_pass", cx);
        if username.is_empty() || password.is_empty() {
            self.ui.account_error = Some(t!("accounts.enter_the_external_login_username_and"));
            cx.notify();
            return;
        }
        self.inputs.clear("acct_authlib_pass", window, cx);
        self.ui.account_error = None;
        self.ui.authlib_logging = true;
        self.pending_refreshes += 1;
        self.runtime.send(Command::AuthlibLogin {
            server_url,
            username,
            password,
            http: self.http(),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn save_authlib_injector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self
            .inputs
            .text("acct_authlib_injector", cx)
            .trim()
            .to_string();
        if raw.is_empty() {
            self.settings.authlib_injector = None;
            self.save_settings_silent(cx);
            self.set_status(t!("accounts.authlib_injector_jar_path_cleared"), false, cx);
            cx.notify();
            return;
        }
        let path = std::path::PathBuf::from(&raw);
        match qelvo_core::accounts::authlib_injector_arg(&path, "https://authlib.invalid") {
            Ok(_) => {
                self.settings.authlib_injector = Some(path);
                self.save_settings_silent(cx);
                self.inputs.set("acct_authlib_injector", raw, window, cx);
                self.set_status(
                    t!("accounts.authlib_injector_jar_path_saved_only"),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn apply_offline_skin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.selected_account().cloned() else {
            self.set_status(t!("accounts.select_an_account_first"), true, cx);
            return;
        };
        if account.kind != AccountKind::Offline {
            self.set_status(t!("accounts.local_skin_files_are_only_for"), true, cx);
            cx.notify();
            return;
        }
        let raw = self.inputs.text("acct_skin_path", cx).trim().to_string();
        if raw.is_empty() {
            if let Some(a) = self.accounts.iter_mut().find(|a| a.id == account.id) {
                a.skin_path = None;
            }
            self.save_accounts(cx);
            self.set_status(t!("accounts.offline_skin_path_cleared"), false, cx);
            cx.notify();
            return;
        }
        let path = std::path::PathBuf::from(&raw);
        let is_png = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if !path.is_file() || !is_png {
            self.set_status(t!("accounts.the_offline_skin_must_be_an"), true, cx);
            cx.notify();
            return;
        }
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == account.id) {
            a.skin_path = Some(path);
        }
        self.save_accounts(cx);
        let _ = window;
        self.set_status(t!("accounts.offline_skin_preview_path_saved"), false, cx);
        cx.notify();
    }

    pub fn refresh_account(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(record) = self.accounts.iter().find(|a| a.id == id).cloned() else {
            return;
        };
        if !record.is_microsoft() {
            self.set_status(
                t!("accounts.offline_accounts_do_not_need_refreshing"),
                true,
                cx,
            );
            return;
        }
        if record.refresh_token.is_empty() {
            self.set_status(t!("accounts.this_account_has_no_saved_refresh"), true, cx);
            return;
        }
        let config = load_client_id(&self.paths).ok();
        let Some(client_id) = config.and_then(|c| c.client_id) else {
            self.set_status(t!("diagnostics.client_id_missing"), true, cx);
            return;
        };
        self.pending_refreshes += 1;
        self.runtime.send(Command::RefreshAccount {
            account_id: id.to_string(),
            client_id,
            refresh_token: record.refresh_token.clone(),
            http: self.http(),
        });
        self.kick_poll(cx);
        self.set_status(t!("accounts.refreshing_account_token"), false, cx);
    }

    pub fn remove_account(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(record) = self.accounts.iter().find(|a| a.id == id).cloned() else {
            return;
        };
        self.modal = Some(Modal::Confirm {
            title: t!("common.delete").to_string(),
            body: t!(
                "accounts.delete_account_the_saved_token_will",
                arg0 = (record.username)
            ),
            confirm_label: t!("common.delete").to_string(),
            danger: true,
            action: ConfirmAction::DeleteAccount { id: id.to_string() },
        });
        cx.notify();
    }

    pub fn delete_account_confirmed(&mut self, id: &str, cx: &mut Context<Self>) {
        self.accounts.retain(|a| a.id != id);
        let _ = self.secrets.delete(&format!("account-access-{id}"));
        let _ = self.secrets.delete(&format!("account-refresh-{id}"));
        if self.current_account.as_deref() == Some(id) {
            self.current_account = self.accounts.first().map(|a| a.id.clone());
        }
        self.save_accounts(cx);
        self.set_status(t!("accounts.removed"), false, cx);
        cx.notify();
    }

    pub fn render_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::components::{
            ItemRow, form_tile, leading_icon, leading_monogram, raw_tile, section_group, text_tile,
        };
        let handle = self.scroll_handle("accounts");
        let verified = self.has_verified_microsoft();
        let mode = self.ui.accounts_add_mode;
        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();
        if let Some(warning) = self.secrets.warning_message() {
            column = column.child(ui::warning_box("accounts-no-keyring", warning));
        }
        if let Some(error) = &self.ui.account_error {
            column = column.child(ui::error_box("accounts-error", error.clone()));
        }
        if self.ui.refresh_result.is_some() && self.accounts.is_empty() {
            column = column.child(ui::info_box(
                "accounts-refresh",
                self.ui.refresh_result.clone().unwrap_or_default(),
            ));
        }

        // Add-account panel driven by the sidebar's add-account group.
        match mode {
            AccountsAddMode::None => {}
            AccountsAddMode::Microsoft => {
                let mut tiles = vec![text_tile(
                    "accounts-ms-desc",
                    t!("accounts.microsoft"),
                    t!("accounts.ms_desc"),
                )];
                if !self.client_id_configured {
                    tiles.push(raw_tile(
                        "accounts-ms-placeholder-tile",
                        div()
                            .flex()
                            .flex_col()
                            .gap(rem(theme::SP8))
                            .child(ui::warning_box(
                                "accounts-ms-placeholder",
                                t!("diagnostics.client_id_missing"),
                            ))
                            .child(ui::secondary(t!("diagnostics.client_id_placeholder"))),
                    ));
                } else {
                    tiles.push(raw_tile(
                        "accounts-ms-client-tile",
                        ui::info_box(
                            "accounts-ms-client",
                            t!("accounts.client_id_source", arg0 = (self.client_id_source)),
                        ),
                    ));
                }
                tiles.push(raw_tile(
                    "accounts-ms-actions",
                    div().flex().justify_end().child(
                        MaterialButton::new("accounts-ms-start")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("login"))
                            .disabled(!self.client_id_configured)
                            .child(t!("accounts.ms_login"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_microsoft_login(window, cx);
                            })),
                    ),
                ));
                column = column.child(section_group(t!("accounts.microsoft"), tiles));
            }
            AccountsAddMode::Offline => {
                if !verified {
                    column = column.child(ui::warning_box(
                        "accounts-offline-blocked",
                        t!("diagnostics.login_blocked_offline"),
                    ));
                }
                let tile = form_tile(
                    "accounts-offline-tile",
                    t!("accounts.offline_title"),
                    None,
                    div()
                        .flex()
                        .flex_col()
                        .gap(rem(theme::SP12))
                        .w_full()
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .gap(rem(theme::SP8))
                                .flex_wrap()
                                .child(div().w(px(220.)).max_w_full().child(text_field(
                                    "accounts-offline-name",
                                    self.inputs.entity("acct_offline_name"),
                                    t!("accounts.offline_name"),
                                )))
                                .child(div().w(px(240.)).max_w_full().child(text_field(
                                    "accounts-offline-uuid",
                                    self.inputs.entity("acct_offline_uuid"),
                                    t!("accounts.offline_uuid"),
                                ))),
                        )
                        .child(
                            MaterialButton::new("accounts-offline-create")
                                .variant(ButtonVariant::Filled)
                                .icon(crate::app::symbol("person_add"))
                                .disabled(!verified)
                                .child(t!("accounts.offline_create"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_offline_account(window, cx);
                                })),
                        ),
                );
                column = column.child(section_group(t!("accounts.offline_title"), vec![tile]));
            }
            AccountsAddMode::Authlib => {
                let servers = self.ui.authlib.servers.clone();
                if !verified {
                    column = column.child(ui::warning_box(
                        "accounts-authlib-blocked",
                        t!("diagnostics.login_blocked_offline"),
                    ));
                }
                let add_tile = form_tile(
                    "accounts-authlib-add-tile",
                    t!("accounts.authlib_title"),
                    Some(t!("accounts.authlib_risk")),
                    div()
                        .flex()
                        .flex_col()
                        .gap(rem(theme::SP12))
                        .w_full()
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .gap(rem(theme::SP8))
                                .flex_wrap()
                                .child(div().w(px(220.)).max_w_full().child(text_field(
                                    "accounts-authlib-name",
                                    self.inputs.entity("acct_authlib_name"),
                                    t!("accounts.authlib_name"),
                                )))
                                .child(div().w(px(320.)).max_w_full().child(text_field(
                                    "accounts-authlib-url",
                                    self.inputs.entity("acct_authlib_url"),
                                    t!("accounts.authlib_url"),
                                ))),
                        )
                        .child(
                            MaterialButton::new("accounts-authlib-add")
                                .variant(ButtonVariant::Filled)
                                .icon(crate::app::symbol("add"))
                                .disabled(!verified)
                                .child(t!("accounts.add_authlib"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_authlib_server(window, cx);
                                })),
                        ),
                );
                column = column.child(section_group(t!("accounts.authlib_title"), vec![add_tile]));

                let selected_server = self
                    .ui
                    .authlib_selected_server
                    .clone()
                    .filter(|u| servers.iter().any(|s| &s.url == u))
                    .or_else(|| servers.first().map(|s| s.url.clone()));
                if servers.is_empty() {
                    column = column.child(section_group(
                        t!("accounts.authlib_list"),
                        vec![
                            ItemRow::new("accounts-authlib-empty", t!("accounts.authlib_empty"))
                                .leading(leading_icon("dns", false))
                                .into_tile(),
                        ],
                    ));
                } else {
                    let mut rows = Vec::new();
                    for (index, server) in servers.iter().enumerate() {
                        let url = server.url.clone();
                        let url_row = url.clone();
                        let is_selected = selected_server.as_deref() == Some(url.as_str());
                        let trailing = div()
                            .flex()
                            .items_center()
                            .gap(rem(4.))
                            .child(
                                MaterialButton::new(("accounts-authlib-select", index))
                                    .variant(if is_selected {
                                        ButtonVariant::Tonal
                                    } else {
                                        ButtonVariant::Text
                                    })
                                    .button_size(ButtonSize::Small)
                                    .child(t!("accounts.sign_in_method"))
                                    .on_click(cx.listener({
                                        let url = server.url.clone();
                                        move |this, _, _, cx| {
                                            this.ui.authlib_selected_server = Some(url.clone());
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                MaterialButton::new(("accounts-authlib-remove", index))
                                    .variant(ButtonVariant::Text)
                                    .tone(ButtonTone::Danger)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("common.remove"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.remove_authlib_server(&url, cx);
                                    })),
                            );
                        rows.push(
                            ItemRow::new(
                                ElementId::Name(format!("accounts-authlib-row-{index}").into()),
                                server.name.clone(),
                            )
                            .supporting(server.url.clone())
                            .leading(leading_icon("dns", is_selected))
                            .selected(is_selected)
                            .trailing(trailing)
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.ui.authlib_selected_server = Some(url_row.clone());
                                    cx.notify();
                                },
                            )),
                        );
                    }
                    column = column.child(section_group(
                        t!("accounts.authlib_list"),
                        rows.into_iter().map(ItemRow::into_tile).collect(),
                    ));
                }

                if let Some(server_url) = selected_server {
                    let title = t!(
                        "common.value_paren",
                        value = (t!("accounts.authlib_login")),
                        detail = (server_url)
                    );
                    column = column.child(section_group(
                        title,
                        vec![form_tile(
                            "accounts-authlib-login-tile",
                            t!("accounts.authlib_login"),
                            Some(t!("accounts.failed_sign_ins_never_save_passwords")),
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(theme::SP12))
                                .w_full()
                                .child(
                                    div()
                                        .flex()
                                        .items_end()
                                        .gap(rem(theme::SP8))
                                        .flex_wrap()
                                        .child(div().w(px(240.)).max_w_full().child(text_field(
                                            "accounts-authlib-user",
                                            self.inputs.entity("acct_authlib_user"),
                                            t!("accounts.authlib_user"),
                                        )))
                                        .child(div().w(px(240.)).max_w_full().child(text_field(
                                            "accounts-authlib-pass",
                                            self.inputs.entity("acct_authlib_pass"),
                                            t!("accounts.authlib_pass"),
                                        ))),
                                )
                                .child(
                                    MaterialButton::new("accounts-authlib-login")
                                        .variant(ButtonVariant::Filled)
                                        .icon(crate::app::symbol("login"))
                                        .disabled(!verified || self.ui.authlib_logging)
                                        .child(if self.ui.authlib_logging {
                                            t!("common.loading").to_string()
                                        } else {
                                            t!("accounts.authlib_login").to_string()
                                        })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.authlib_login(server_url.clone(), window, cx);
                                        })),
                                ),
                        )],
                    ));
                }

                column = column.child(section_group(
                    t!("accounts.authlib_injector"),
                    vec![form_tile(
                        "accounts-authlib-injector-tile",
                        t!("accounts.authlib_injector"),
                        Some(t!("accounts.authlib_injector_hint")),
                        div()
                            .flex()
                            .items_end()
                            .gap(rem(theme::SP8))
                            .flex_wrap()
                            .child(div().flex_1().min_w(px(240.)).child(text_field(
                                "accounts-authlib-injector",
                                self.inputs.entity("acct_authlib_injector"),
                                t!("accounts.authlib_injector"),
                            )))
                            .child(browse_button_for(
                                "accounts-authlib-browse",
                                "acct_authlib_injector",
                                BrowseRequest::file()
                                    .filter(t!("common.browse_filter_jar"), &["jar"]),
                                cx,
                            ))
                            .child(
                                MaterialButton::new("accounts-authlib-save-injector")
                                    .variant(ButtonVariant::Tonal)
                                    .icon(crate::app::symbol("save"))
                                    .child(t!("common.save"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.save_authlib_injector(window, cx)
                                    })),
                            ),
                    )],
                ));
            }
        }

        // Account list.
        let accounts = self.accounts.clone();
        let current = self
            .current_account
            .clone()
            .or_else(|| accounts.first().map(|a| a.id.clone()));
        if accounts.is_empty() {
            column = column.child(section_group(
                t!("accounts.saved"),
                vec![
                    ItemRow::new("accounts-empty", t!("accounts.empty"))
                        .leading(leading_icon("group", false))
                        .into_tile(),
                ],
            ));
        } else {
            let mut rows: Vec<ItemRow> = Vec::new();
            for (index, account) in accounts.iter().enumerate() {
                let is_current = current.as_deref() == Some(account.id.as_str());
                let id_current = account.id.clone();
                let id_refresh = account.id.clone();
                let id_remove = account.id.clone();
                let id_skin = account.id.clone();
                let short_uuid: String = account.uuid.chars().take(8).collect();
                let monogram: String = account.username.chars().take(1).collect();
                let skin_label = skin_model_label(&account.skin_model);
                let meta = t!(
                    "accounts.uuid_line",
                    kind = (account.kind_label()),
                    uuid = (short_uuid),
                    skin = (skin_label)
                );
                let next_model = if account.skin_model.eq_ignore_ascii_case("slim") {
                    "classic"
                } else {
                    "slim"
                };
                let mut actions = div().flex().items_center().gap(rem(4.)).flex_wrap();
                if is_current {
                    actions = actions.child(
                        div()
                            .px(rem(8.))
                            .py(px(2.))
                            .rounded_full()
                            .bg(color(if is_current {
                                ColorRole::SURFACE
                            } else {
                                ColorRole::SECONDARY_CONTAINER
                            }))
                            .text_color(color(ColorRole::ON_SECONDARY_CONTAINER))
                            .text_size(rem(11.))
                            .child(t!("accounts.current")),
                    );
                } else {
                    actions = actions.child(
                        MaterialButton::new(("accounts-switch", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t!("accounts.switch"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.current_account = Some(id_current.clone());
                                this.save_accounts(cx);
                                cx.notify();
                            })),
                    );
                }
                if account.kind == AccountKind::Offline {
                    actions = actions.child(
                        MaterialButton::new(("accounts-skin-model", index))
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .child(t!(
                                "common.label_value",
                                label = (t!("accounts.skin_model")),
                                value = (skin_label)
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(a) = this.accounts.iter_mut().find(|a| a.id == id_skin)
                                {
                                    a.skin_model = next_model.to_string();
                                }
                                this.save_accounts(cx);
                                cx.notify();
                            })),
                    );
                }
                if account.is_microsoft() {
                    actions = actions.child(
                        MaterialButton::new(("accounts-refresh", index))
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .child(t!("common.refresh"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.refresh_account(&id_refresh, cx);
                            })),
                    );
                }
                actions = actions.child(
                    MaterialButton::new(("accounts-remove", index))
                        .variant(ButtonVariant::Text)
                        .tone(ButtonTone::Danger)
                        .button_size(ButtonSize::Small)
                        .child(t!("common.delete"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_account(&id_remove, cx);
                        })),
                );
                rows.push(
                    ItemRow::new(
                        ElementId::Name(format!("account-row-{}", account.id).into()),
                        account.username.clone(),
                    )
                    .supporting(meta)
                    .leading(leading_monogram(monogram, is_current))
                    .selected(is_current)
                    .trailing(actions)
                    .on_click(cx.listener({
                        let id = account.id.clone();
                        move |this, _, _, cx| {
                            this.current_account = Some(id.clone());
                            this.save_accounts(cx);
                            cx.notify();
                        }
                    })),
                );
            }
            column = column.child(section_group(
                t!("accounts.saved"),
                rows.into_iter().map(ItemRow::into_tile).collect(),
            ));
        }
        let preview_account = self.selected_account().cloned();
        let mut skin_tiles = Vec::new();
        if let Some(account) = &preview_account {
            let mut preview_row = div()
                .flex()
                .items_center()
                .gap(rem(theme::SP12))
                .w_full()
                .min_w_0();
            let model = skin_model_label(&account.skin_model);
            preview_row = preview_row.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(2.))
                    .flex_1()
                    .min_w_0()
                    .child(ui::styled(
                        crate::theme::BODY_LARGE,
                        ColorRole::ON_SURFACE,
                        account.username.clone(),
                    ))
                    .child(ui::secondary(t!(
                        "accounts.skin_model_2",
                        arg0 = (account.kind_label()),
                        arg1 = (model)
                    ))),
            );
            if let Some(path) = &account.skin_path
                && path.is_file()
            {
                preview_row = preview_row.child(
                    div()
                        .w(px(56.))
                        .h(px(112.))
                        .flex_shrink_0()
                        .rounded(RADIUS_CARD)
                        .overflow_hidden()
                        .bg(color(ColorRole::SURFACE_CONTAINER_HIGHEST))
                        .child(
                            img(path.clone())
                                .w(px(56.))
                                .h(px(112.))
                                .object_fit(ObjectFit::Contain),
                        ),
                );
            }
            skin_tiles.push(raw_tile("accounts-skin-preview-tile", preview_row));
        }
        skin_tiles.push(form_tile(
            "accounts-skin-path-tile",
            t!("accounts.skin_path"),
            Some(t!("accounts.offline_skins_are_local_png_previews")),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .child(div().flex_1().min_w(px(240.)).child(text_field(
                    "accounts-skin-path",
                    self.inputs.entity("acct_skin_path"),
                    t!("accounts.skin_path"),
                )))
                .child(browse_button_for(
                    "accounts-skin-browse",
                    "acct_skin_path",
                    BrowseRequest::file().filter(
                        t!("common.browse_filter_images"),
                        &["png", "jpg", "jpeg", "webp", "bmp", "gif"],
                    ),
                    cx,
                ))
                .child(
                    MaterialButton::new("accounts-skin-apply")
                        .variant(ButtonVariant::Tonal)
                        .icon(crate::app::symbol("palette"))
                        .child(t!("accounts.skin_apply"))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.apply_offline_skin(window, cx)),
                        ),
                ),
        ));
        column = column.child(section_group(t!("accounts.skin_preview"), skin_tiles));
        let content = crate::pages::page_column(cx, false, column);
        let _ = window;
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("accounts-scroll", handle, content))
            .into_any_element()
    }
}

fn skin_model_label(model: &str) -> String {
    if model.eq_ignore_ascii_case("slim") {
        t!("accounts.skin_slim")
    } else {
        t!("accounts.skin_classic")
    }
}

//! Accounts page: Microsoft device-code login, offline accounts and authlib
//! servers, with clear ownership-verification gating.

use crate::app::{AccountsAddMode, AppView, ConfirmAction, Modal};
use crate::i18n as t;
use crate::pages::{scroll_page, text_field};
use crate::runtime::Command;
use crate::state::{AccountKind, AccountRecord, LoginDialog};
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
            self.set_status(t::CLIENT_ID_MISSING, true, cx);
            return;
        }
        let client_id = match load_client_id(&self.paths) {
            Ok(cfg) => cfg.client_id,
            Err(e) => {
                self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx);
                return;
            }
        };
        let Some(client_id) = client_id.filter(|s| !s.trim().is_empty()) else {
            self.client_id_configured = false;
            self.set_status(t::CLIENT_ID_MISSING, true, cx);
            return;
        };
        let cancel = CancellationToken::new();
        self.login = Some(LoginDialog {
            user_code: None,
            verification_url: String::new(),
            status: t::ACCOUNTS_DEVICE_WAIT.to_string(),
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
            self.set_status(t::LOGIN_BLOCKED_OFFLINE, true, cx);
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
                self.set_status(t::ACCOUNTS_SAVED, false, cx);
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
                    self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx);
                } else {
                    self.inputs.clear("acct_authlib_name", window, cx);
                    self.inputs.clear("acct_authlib_url", window, cx);
                    self.ui.account_error = None;
                    self.set_status(t::ACCOUNTS_SAVED, false, cx);
                }
            }
            Err(e) => self.ui.account_error = Some(e.to_string()),
        }
        cx.notify();
    }

    pub fn remove_authlib_server(&mut self, url: &str, cx: &mut Context<Self>) {
        if self.ui.authlib.remove(url) {
            let _ = self.ui.authlib.save(&self.paths.authlib_file());
            self.set_status("已移除认证服务器", false, cx);
        }
        cx.notify();
    }

    pub fn refresh_account(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(record) = self.accounts.iter().find(|a| a.id == id).cloned() else {
            return;
        };
        if !record.is_microsoft() {
            self.set_status("离线账户不需要刷新；外置账户请重新登录。", true, cx);
            return;
        }
        if record.refresh_token.is_empty() {
            self.set_status("该账户没有保存刷新令牌，请重新登录。", true, cx);
            return;
        }
        let config = load_client_id(&self.paths).ok();
        let Some(client_id) = config.and_then(|c| c.client_id) else {
            self.set_status(t::CLIENT_ID_MISSING, true, cx);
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
        self.set_status("正在刷新账户令牌…", false, cx);
    }

    pub fn remove_account(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(record) = self.accounts.iter().find(|a| a.id == id).cloned() else {
            return;
        };
        self.modal = Some(Modal::Confirm {
            title: t::ACCOUNTS_REMOVE.to_string(),
            body: format!(
                "确定删除账户 {}？保存的令牌也会从密钥环删除。",
                record.username
            ),
            confirm_label: t::DELETE.to_string(),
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
        self.set_status(t::ACCOUNTS_REMOVED, false, cx);
        cx.notify();
    }

    pub fn render_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let handle = self.scroll_handle("accounts");
        let verified = self.has_verified_microsoft();
        let mode = self.ui.accounts_add_mode;
        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::ACCOUNTS_TITLE,
            Some("微软正版登录使用设备代码流程；离线与外置账户需要先完成微软正版验证。"),
        ));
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

        // Add-account panel driven by the sidebar's "添加账户" group.
        match mode {
            AccountsAddMode::None => {}
            AccountsAddMode::Microsoft => {
                let mut card = ui::card("accounts-ms-card").p(rem(16.)).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(rem(8.))
                        .child(
                            div()
                                .text_size(rem(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(t::ACCOUNTS_MICROSOFT),
                        )
                        .child(ui::secondary(t::ACCOUNTS_MS_DESC)),
                );
                if !self.client_id_configured {
                    card = card.child(ui::warning_box(
                        "accounts-ms-placeholder",
                        t::CLIENT_ID_MISSING,
                    ));
                    card = card.child(ui::secondary(t::CLIENT_ID_PLACEHOLDER));
                } else {
                    card = card.child(ui::info_box(
                        "accounts-ms-client",
                        format!("Client ID 来源：{}", self.client_id_source),
                    ));
                }
                card = card.child(
                    div().flex().gap(rem(8.)).child(
                        MaterialButton::new("accounts-ms-start")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("login"))
                            .disabled(!self.client_id_configured)
                            .child(t::ACCOUNTS_MS_LOGIN)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_microsoft_login(window, cx);
                            })),
                    ),
                );
                column = column.child(card);
            }
            AccountsAddMode::Offline => {
                let mut card = ui::card("accounts-offline-card").p(rem(16.)).child(
                    div().flex().flex_col().gap(rem(10.)).child(
                        div()
                            .text_size(rem(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(t::ACCOUNTS_OFFLINE_TITLE),
                    ),
                );
                if !verified {
                    card = card.child(ui::warning_box(
                        "accounts-offline-blocked",
                        t::LOGIN_BLOCKED_OFFLINE,
                    ));
                }
                card = card
                    .child(
                        div()
                            .flex()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(div().w(px(220.)).child(text_field(
                                "accounts-offline-name",
                                self.inputs.entity("acct_offline_name"),
                                t::ACCOUNTS_OFFLINE_NAME,
                            )))
                            .child(div().w(px(240.)).child(text_field(
                                "accounts-offline-uuid",
                                self.inputs.entity("acct_offline_uuid"),
                                t::ACCOUNTS_OFFLINE_UUID,
                            ))),
                    )
                    .child(
                        MaterialButton::new("accounts-offline-create")
                            .variant(ButtonVariant::Filled)
                            .disabled(!verified)
                            .child(t::ACCOUNTS_OFFLINE_CREATE)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_offline_account(window, cx);
                            })),
                    );
                column = column.child(card);
            }
            AccountsAddMode::Authlib => {
                let servers = self.ui.authlib.servers.clone();
                let mut card = ui::card("accounts-authlib-card").p(rem(16.)).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(rem(10.))
                        .child(
                            div()
                                .text_size(rem(18.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(t::ACCOUNTS_AUTHLIB_TITLE),
                        )
                        .child(ui::warning_box(
                            "accounts-authlib-risk",
                            t::ACCOUNTS_AUTHLIB_RISK,
                        )),
                );
                if !verified {
                    card = card.child(ui::warning_box(
                        "accounts-authlib-blocked",
                        t::LOGIN_BLOCKED_OFFLINE,
                    ));
                }
                card = card
                    .child(
                        div()
                            .flex()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(div().w(px(220.)).child(text_field(
                                "accounts-authlib-name",
                                self.inputs.entity("acct_authlib_name"),
                                t::ACCOUNTS_AUTHLIB_NAME,
                            )))
                            .child(div().w(px(320.)).child(text_field(
                                "accounts-authlib-url",
                                self.inputs.entity("acct_authlib_url"),
                                t::ACCOUNTS_AUTHLIB_URL,
                            ))),
                    )
                    .child(
                        MaterialButton::new("accounts-authlib-add")
                            .variant(ButtonVariant::Filled)
                            .disabled(!verified)
                            .child(t::ACCOUNTS_AUTHLIB_ADD_BUTTON)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.add_authlib_server(window, cx);
                            })),
                    );
                card = card.child(ui::section_title(t::ACCOUNTS_AUTHLIB_LIST));
                if servers.is_empty() {
                    card = card.child(ui::empty_state(
                        "accounts-authlib-empty",
                        t::ACCOUNTS_AUTHLIB_EMPTY,
                    ));
                } else {
                    for (index, server) in servers.iter().enumerate() {
                        let url = server.url.clone();
                        card = card.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(rem(8.))
                                .py(rem(4.))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w_0()
                                        .child(ui::label(server.name.clone()))
                                        .child(ui::secondary(server.url.clone())),
                                )
                                .child(
                                    MaterialButton::new(("accounts-authlib-remove", index))
                                        .variant(ButtonVariant::Text)
                                        .tone(ButtonTone::Danger)
                                        .child(t::REMOVE)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.remove_authlib_server(&url, cx);
                                        })),
                                ),
                        );
                    }
                }
                card = card.child(ui::secondary(
                    "外置登录需要认证服务器支持 authlib-injector；当前版本先提供服务器列表管理，启动时注入客户端将在后续验证。",
                ));
                column = column.child(card);
            }
        }

        // Account list.
        let accounts = self.accounts.clone();
        let current = self
            .current_account
            .clone()
            .or_else(|| accounts.first().map(|a| a.id.clone()));
        column = column.child(ui::section_title("已保存账户"));
        if accounts.is_empty() {
            column = column.child(ui::empty_state("accounts-empty", t::ACCOUNTS_EMPTY));
        } else {
            for (index, account) in accounts.iter().enumerate() {
                let is_current = current.as_deref() == Some(account.id.as_str());
                let id = account.id.clone();
                let id_current = id.clone();
                let id_refresh = id.clone();
                let id_remove = id.clone();
                let short_uuid: String = account.uuid.chars().take(8).collect();
                let monogram: String = account.username.chars().take(1).collect();
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap(rem(12.))
                    .p(rem(12.))
                    .rounded(RADIUS_CARD)
                    .bg(color(if is_current {
                        ColorRole::PRIMARY_CONTAINER
                    } else {
                        ColorRole::SURFACE_CONTAINER
                    }))
                    .child(
                        div()
                            .size(px(40.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(color(ColorRole::PRIMARY))
                            .text_color(color(ColorRole::ON_PRIMARY))
                            .font_weight(FontWeight::BOLD)
                            .child(monogram),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(rem(8.))
                                    .child(
                                        div()
                                            .text_size(rem(15.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(account.username.clone()),
                                    )
                                    .when(is_current, |d| {
                                        d.child(
                                            div()
                                                .px(rem(8.))
                                                .py(px(2.))
                                                .rounded_full()
                                                .bg(color(ColorRole::PRIMARY))
                                                .text_color(color(ColorRole::ON_PRIMARY))
                                                .text_size(rem(11.))
                                                .child(t::ACCOUNTS_CURRENT),
                                        )
                                    }),
                            )
                            .child(ui::secondary(format!(
                                "{} · UUID {short_uuid}… · {}",
                                account.kind_label(),
                                if account.skin_model.is_empty() {
                                    "classic"
                                } else {
                                    account.skin_model.as_str()
                                }
                            ))),
                    );
                if !is_current {
                    row = row.child(
                        MaterialButton::new(("accounts-switch", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t::ACCOUNTS_SWITCH)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.current_account = Some(id_current.clone());
                                this.save_accounts(cx);
                                cx.notify();
                            })),
                    );
                }
                if account.kind == AccountKind::Offline {
                    let id_skin = id.clone();
                    let next_model = if account.skin_model == "slim" {
                        "classic"
                    } else {
                        "slim"
                    };
                    row = row.child(
                        MaterialButton::new(("accounts-skin-model", index))
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .child(format!(
                                "{}：{}",
                                t::ACCOUNTS_SKIN_MODEL,
                                if account.skin_model == "slim" {
                                    "Slim"
                                } else {
                                    "Classic"
                                }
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
                    row = row.child(
                        MaterialButton::new(("accounts-refresh", index))
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .child(t::ACCOUNTS_REFRESH)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.refresh_account(&id_refresh, cx);
                            })),
                    );
                }
                row = row.child(
                    MaterialButton::new(("accounts-remove", index))
                        .variant(ButtonVariant::Text)
                        .tone(ButtonTone::Danger)
                        .button_size(ButtonSize::Small)
                        .child(t::ACCOUNTS_REMOVE)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_account(&id_remove, cx);
                        })),
                );
                column = column.child(ui::card(("account-card", index)).p(rem(4.)).child(row));
                let _ = id;
            }
        }
        column = column.child(ui::secondary(t::ACCOUNTS_SKIN_PREVIEW));
        let content = crate::pages::page_column(cx, false, column);
        let _ = window;
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("accounts-scroll", handle, content))
            .into_any_element()
    }
}

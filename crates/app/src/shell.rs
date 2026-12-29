//! Application shell: theme synchronisation, per-page sidebar models and
//! responsive sidebar/rail/drawer rendering.

use crate::app::{AccountsAddMode, AppView, symbol};
use crate::i18n as t;
use crate::nav::*;
use crate::theme;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::icons::IconName;
use gpui_kit_material::prelude::*;
use qelvo_core::instances::InstanceKind;

impl AppView {
    /// Keep the Material component theme in sync with settings and the system
    /// appearance. Transitions are advanced with the library motion tokens;
    /// frames are only requested while a transition is running.
    pub fn sync_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sys = theme::system_dark(cx);
        if sys != self.system_dark {
            self.system_dark = sys;
        }
        let key = self.theme_key();
        let scheme = theme::scheme_for(&self.settings.appearance, self.system_dark);
        let scale = self.settings.appearance.text_scale.clamp(0.5, 2.0);
        if self.applied_theme_key.as_ref() != Some(&key) {
            theme::init_component_theme(scheme, scale, cx);
            theme::apply_motion(&self.settings.appearance, cx);
            self.applied_theme_key = Some(key);
            self.pending_theme_frame = false;
        }
        let running = theme::advance_component_theme(scheme, scale, window, cx);
        if running && !self.pending_theme_frame {
            self.pending_theme_frame = true;
            let view = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.pending_theme_frame = false;
                    this.sync_theme(window, cx);
                    cx.notify();
                });
            });
        }
    }

    pub fn sidebar_model(&mut self, _cx: &mut Context<Self>) -> SidebarModel {
        let page = self.page();
        match page {
            Page::Home => {
                let mut model = SidebarModel::new(t::APP_NAME);
                let account = self
                    .selected_account()
                    .map(|a| a.username.clone())
                    .unwrap_or_else(|| t::HOME_NO_ACCOUNT.to_string());
                let instance = self
                    .selected_instance()
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| t::HOME_NO_INSTANCE.to_string());
                model.sections.push(SidebarSection {
                    title: t::HOME_ACCOUNT.to_string(),
                    items: vec![SidebarItem::new(
                        "home-account",
                        format!("{} · {account}", t::HOME_CURRENT_ACCOUNT),
                        "person",
                        false,
                        SidebarAction::Navigate(Page::Accounts),
                    )],
                    hint: None,
                });
                model.sections.push(SidebarSection {
                    title: t::HOME_INSTANCE.to_string(),
                    items: vec![
                        SidebarItem::new(
                            "home-instance",
                            format!("{} · {instance}", t::HOME_CURRENT_INSTANCE),
                            "sports_esports",
                            false,
                            SidebarAction::Navigate(Page::Manage(ManageTab::GameSettings)),
                        ),
                        SidebarItem::new(
                            "home-instances",
                            t::HOME_INSTANCE_LIST,
                            "inventory_2",
                            false,
                            SidebarAction::Navigate(Page::Instances),
                        ),
                        SidebarItem::new(
                            "home-download",
                            t::HOME_DOWNLOAD,
                            "download",
                            false,
                            SidebarAction::Navigate(Page::Download(DownloadTab::Game)),
                        ),
                    ],
                    hint: None,
                });
                model.sections.push(SidebarSection {
                    title: t::HOME_GENERAL.to_string(),
                    items: vec![
                        SidebarItem::new(
                            "home-settings",
                            t::HOME_SETTINGS,
                            "settings",
                            false,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::GlobalGame)),
                        ),
                        SidebarItem::new(
                            "home-multiplayer",
                            t::HOME_MULTIPLAYER,
                            "diversity_3",
                            false,
                            SidebarAction::Navigate(Page::Multiplayer),
                        ),
                        SidebarItem::new(
                            "home-feedback",
                            t::HOME_FEEDBACK,
                            "bug_report",
                            false,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::Feedback)),
                        ),
                    ],
                    hint: None,
                });
                model
            }
            Page::Accounts => {
                let mut model = SidebarModel::new(t::ACCOUNTS_TITLE);
                let mut items = vec![
                    SidebarItem::new(
                        "acct-ms",
                        t::ACCOUNTS_MICROSOFT,
                        "login",
                        self.ui.accounts_add_mode == AccountsAddMode::Microsoft,
                        SidebarAction::OpenAccountsAdd("microsoft"),
                    ),
                    SidebarItem::new(
                        "acct-offline",
                        t::ACCOUNTS_OFFLINE,
                        "wifi_off",
                        self.ui.accounts_add_mode == AccountsAddMode::Offline,
                        SidebarAction::OpenAccountsAdd("offline"),
                    ),
                    SidebarItem::new(
                        "acct-authlib",
                        t::ACCOUNTS_AUTHLIB,
                        "dns",
                        self.ui.accounts_add_mode == AccountsAddMode::Authlib,
                        SidebarAction::OpenAccountsAdd("authlib"),
                    ),
                ];
                for (index, server) in self.ui.authlib.servers.iter().enumerate() {
                    items.push(SidebarItem::new(
                        format!("acct-authlib-{index}"),
                        server.name.clone(),
                        "dns",
                        false,
                        SidebarAction::OpenAccountsAdd("authlib"),
                    ));
                }
                model.sections.push(SidebarSection {
                    title: t::ACCOUNTS_GROUP.to_string(),
                    items,
                    hint: Some(t::ACCOUNTS_AUTHLIB_RISK.to_string()),
                });
                model.footer.push(SidebarItem::new(
                    "acct-add-authlib",
                    t::ACCOUNTS_ADD_AUTHLIB,
                    "add_link",
                    false,
                    SidebarAction::AddAuthlib,
                ));
                model
            }
            Page::Instances => {
                let mut model = SidebarModel::new(t::INSTANCES_TITLE);
                let items: Vec<SidebarItem> = self
                    .store
                    .folders
                    .iter()
                    .enumerate()
                    .map(|(index, folder)| {
                        SidebarItem::new(
                            format!("folder-{index}"),
                            folder.name.clone(),
                            "folder",
                            self.selected_folder().is_some_and(|f| f.id == folder.id),
                            SidebarAction::SelectFolder(folder.id.clone()),
                        )
                    })
                    .collect();
                model.sections.push(SidebarSection {
                    title: t::INSTANCES_FOLDERS.to_string(),
                    items,
                    hint: None,
                });
                model.footer.push(SidebarItem::new(
                    "inst-add-folder",
                    t::INSTANCES_ADD_FOLDER,
                    "create_new_folder",
                    false,
                    SidebarAction::AddFolder,
                ));
                model.footer.push(SidebarItem::new(
                    "inst-global-settings",
                    t::INSTANCES_GLOBAL_SETTINGS,
                    "tune",
                    false,
                    SidebarAction::GlobalGameSettings,
                ));
                model
            }
            Page::Manage(tab) => {
                let instance = self.selected_instance().cloned();
                let title = instance
                    .as_ref()
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| t::HOME_NO_INSTANCE.to_string());
                let mut model = SidebarModel::new(title);
                let modded = instance
                    .as_ref()
                    .is_some_and(|i| i.kind == Some(InstanceKind::Modded))
                    || instance.as_ref().is_some_and(|i| i.is_modded());
                let mut items = vec![
                    SidebarItem::new(
                        "manage-settings",
                        t::MANAGE_GAME_SETTINGS,
                        "tune",
                        tab == ManageTab::GameSettings,
                        SidebarAction::Navigate(Page::Manage(ManageTab::GameSettings)),
                    ),
                    SidebarItem::new(
                        "manage-auto",
                        t::MANAGE_AUTO_INSTALL,
                        "auto_awesome",
                        tab == ManageTab::AutoInstall,
                        SidebarAction::Navigate(Page::Manage(ManageTab::AutoInstall)),
                    ),
                    SidebarItem::new(
                        "manage-mods",
                        t::MANAGE_MODS,
                        "extension",
                        tab == ManageTab::Mods,
                        SidebarAction::Navigate(Page::Manage(ManageTab::Mods)),
                    ),
                    SidebarItem::new(
                        "manage-resourcepacks",
                        t::MANAGE_RESOURCEPACKS,
                        "palette",
                        tab == ManageTab::ResourcePacks,
                        SidebarAction::Navigate(Page::Manage(ManageTab::ResourcePacks)),
                    ),
                ];
                if !modded {
                    items.push(SidebarItem::new(
                        "manage-worlds",
                        t::MANAGE_WORLDS,
                        "public",
                        false,
                        SidebarAction::Navigate(Page::Worlds(WorldTab::Info)),
                    ));
                    items.push(SidebarItem::new(
                        "manage-schematics",
                        t::MANAGE_SCHEMATICS,
                        "grid_view",
                        tab == ManageTab::Schematics,
                        SidebarAction::Navigate(Page::Manage(ManageTab::Schematics)),
                    ));
                }
                // Worlds and schematics remain reachable for modded instances too.
                if modded {
                    items.push(SidebarItem::new(
                        "manage-worlds",
                        t::MANAGE_WORLDS,
                        "public",
                        false,
                        SidebarAction::Navigate(Page::Worlds(WorldTab::Info)),
                    ));
                    items.push(SidebarItem::new(
                        "manage-schematics",
                        t::MANAGE_SCHEMATICS,
                        "grid_view",
                        tab == ManageTab::Schematics,
                        SidebarAction::Navigate(Page::Manage(ManageTab::Schematics)),
                    ));
                }
                model.sections.push(SidebarSection {
                    title: t::HOME_INSTANCE.to_string(),
                    items,
                    hint: None,
                });
                if instance
                    .as_ref()
                    .is_some_and(|i| matches!(i.kind, Some(InstanceKind::Modpack { .. })))
                {
                    model.footer.push(SidebarItem::new(
                        "manage-update-modpack",
                        t::MANAGE_UPDATE_MODPACK,
                        "sync",
                        false,
                        SidebarAction::UpdateModpack,
                    ));
                }
                model.footer.push(SidebarItem::new(
                    "manage-test",
                    t::MANAGE_TEST_GAME,
                    "play_arrow",
                    false,
                    SidebarAction::TestGame,
                ));
                model.footer.push(SidebarItem::new(
                    "manage-browse",
                    t::MANAGE_BROWSE,
                    "folder_open",
                    false,
                    SidebarAction::ManageAction("menu_browse"),
                ));
                model.footer.push(SidebarItem::new(
                    "manage-manage",
                    t::MANAGE_MANAGE,
                    "more_horiz",
                    false,
                    SidebarAction::ManageAction("menu_manage"),
                ));
                model
            }
            Page::Worlds(tab) => {
                let title = self
                    .selected_world_name()
                    .unwrap_or_else(|| t::WORLD_TITLE.to_string());
                let mut model = SidebarModel::new(title);
                model.sections.push(SidebarSection {
                    title: t::WORLD_TITLE.to_string(),
                    items: vec![
                        SidebarItem::new(
                            "world-info",
                            t::WORLD_INFO,
                            "info",
                            tab == WorldTab::Info,
                            SidebarAction::Navigate(Page::Worlds(WorldTab::Info)),
                        ),
                        SidebarItem::new(
                            "world-backups",
                            t::WORLD_BACKUPS,
                            "history",
                            tab == WorldTab::Backups,
                            SidebarAction::Navigate(Page::Worlds(WorldTab::Backups)),
                        ),
                        SidebarItem::new(
                            "world-datapacks",
                            t::WORLD_DATAPACKS,
                            "language",
                            tab == WorldTab::DataPacks,
                            SidebarAction::Navigate(Page::Worlds(WorldTab::DataPacks)),
                        ),
                    ],
                    hint: None,
                });
                model.footer.push(SidebarItem::new(
                    "world-start",
                    t::WORLD_START,
                    "play_arrow",
                    false,
                    SidebarAction::WorldStart,
                ));
                model.footer.push(SidebarItem::new(
                    "world-manage",
                    t::WORLD_MANAGE,
                    "more_horiz",
                    false,
                    SidebarAction::WorldManage,
                ));
                model
            }
            Page::Download(tab) => {
                let mut model = SidebarModel::new(t::DOWNLOAD_TITLE);
                model.sections.push(SidebarSection {
                    title: t::DOWNLOAD_NEW_GAME.to_string(),
                    items: vec![
                        SidebarItem::new(
                            "dl-game",
                            t::DOWNLOAD_GAME,
                            "sports_esports",
                            tab == DownloadTab::Game,
                            SidebarAction::Navigate(Page::Download(DownloadTab::Game)),
                        ),
                        SidebarItem::new(
                            "dl-modpack",
                            t::DOWNLOAD_MODPACK,
                            "inventory",
                            tab == DownloadTab::Modpack,
                            SidebarAction::Navigate(Page::Download(DownloadTab::Modpack)),
                        ),
                    ],
                    hint: None,
                });
                model.sections.push(SidebarSection {
                    title: t::DOWNLOAD_CONTENT.to_string(),
                    items: vec![
                        SidebarItem::new(
                            "dl-mod",
                            t::DOWNLOAD_MOD,
                            "extension",
                            tab == DownloadTab::Mod,
                            SidebarAction::Navigate(Page::Download(DownloadTab::Mod)),
                        ),
                        SidebarItem::new(
                            "dl-rp",
                            t::DOWNLOAD_RESOURCEPACK,
                            "palette",
                            tab == DownloadTab::ResourcePack,
                            SidebarAction::Navigate(Page::Download(DownloadTab::ResourcePack)),
                        ),
                        SidebarItem::new(
                            "dl-shader",
                            t::DOWNLOAD_SHADER,
                            "flare",
                            tab == DownloadTab::Shader,
                            SidebarAction::Navigate(Page::Download(DownloadTab::Shader)),
                        ),
                        SidebarItem::new(
                            "dl-world",
                            t::DOWNLOAD_WORLD,
                            "public",
                            tab == DownloadTab::World,
                            SidebarAction::Navigate(Page::Download(DownloadTab::World)),
                        ),
                    ],
                    hint: None,
                });
                model
            }
            Page::ProjectDetail => {
                let mut model = SidebarModel::new(t::DOWNLOAD_DETAILS);
                model.sections.push(SidebarSection {
                    title: t::DOWNLOAD_DETAILS.to_string(),
                    items: vec![
                        SidebarItem::new(
                            "detail-info",
                            t::DOWNLOAD_DESCRIPTION,
                            "info",
                            self.ui.detail_section == 0,
                            SidebarAction::ManageAction("detail_info"),
                        ),
                        SidebarItem::new(
                            "detail-versions",
                            t::DOWNLOAD_VERSION,
                            "list",
                            self.ui.detail_section == 1,
                            SidebarAction::ManageAction("detail_versions"),
                        ),
                    ],
                    hint: Some(t::DOWNLOAD_DEPENDENCIES.to_string()),
                });
                model.footer.push(SidebarItem::new(
                    "detail-install",
                    t::DOWNLOAD_INSTALL_SELECTED,
                    "download",
                    false,
                    SidebarAction::ManageAction("detail_install"),
                ));
                model.footer.push(SidebarItem::new(
                    "detail-close",
                    t::BACK,
                    "arrow_back",
                    false,
                    SidebarAction::ManageAction("detail_close"),
                ));
                model
            }
            Page::Settings(tab) => {
                let mut model = SidebarModel::new(t::SETTINGS_TITLE);
                model.sections.push(SidebarSection {
                    title: t::SETTINGS_GAME_GROUP.to_string(),
                    items: vec![
                        SidebarItem::new(
                            "settings-global",
                            t::SETTINGS_GLOBAL_GAME,
                            "tune",
                            tab == SettingsTab::GlobalGame,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::GlobalGame)),
                        ),
                        SidebarItem::new(
                            "settings-java",
                            t::SETTINGS_JAVA,
                            "coffee",
                            tab == SettingsTab::Java,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::Java)),
                        ),
                    ],
                    hint: None,
                });
                model.sections.push(SidebarSection {
                    title: t::SETTINGS_LAUNCHER_GROUP.to_string(),
                    items: vec![
                        SidebarItem::new(
                            "settings-general",
                            t::SETTINGS_GENERAL,
                            "settings",
                            tab == SettingsTab::General,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::General)),
                        ),
                        SidebarItem::new(
                            "settings-appearance",
                            t::SETTINGS_APPEARANCE,
                            "palette",
                            tab == SettingsTab::Appearance,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::Appearance)),
                        ),
                        SidebarItem::new(
                            "settings-download",
                            t::SETTINGS_DOWNLOAD,
                            "download",
                            tab == SettingsTab::Download,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::Download)),
                        ),
                    ],
                    hint: None,
                });
                model.sections.push(SidebarSection {
                    title: t::SETTINGS_HELP_GROUP.to_string(),
                    items: vec![
                        SidebarItem::new(
                            "settings-help",
                            t::SETTINGS_HELP,
                            "help",
                            tab == SettingsTab::Help,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::Help)),
                        ),
                        SidebarItem::new(
                            "settings-feedback",
                            t::SETTINGS_FEEDBACK,
                            "feedback",
                            tab == SettingsTab::Feedback,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::Feedback)),
                        ),
                        SidebarItem::new(
                            "settings-about",
                            t::SETTINGS_ABOUT,
                            "info",
                            tab == SettingsTab::About,
                            SidebarAction::Navigate(Page::Settings(SettingsTab::About)),
                        ),
                    ],
                    hint: None,
                });
                model
            }
            Page::Multiplayer => {
                let mut model = SidebarModel::new(t::MULTIPLAYER_TITLE);
                model.sections.push(SidebarSection {
                    title: t::HOME_GENERAL.to_string(),
                    items: vec![SidebarItem::new(
                        "multiplayer-info",
                        t::MULTIPLAYER_TITLE,
                        "diversity_3",
                        true,
                        SidebarAction::Navigate(Page::Multiplayer),
                    )],
                    hint: Some(t::MULTIPLAYER_DESC.to_string()),
                });
                model
            }
        }
    }

    fn sidebar_row(&self, item: &SidebarItem, cx: &mut Context<Self>) -> impl IntoElement {
        let action = item.action.clone();
        ListItem::new(
            ElementId::Name(format!("siderow-{}", item.key).into()),
            item.label.clone(),
        )
        .leading(ListLeading::Icon(symbol(item.icon).into()))
        .selected(item.selected)
        .pill(true)
        .density(ListDensity::Compact)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.sidebar_activate(action.clone(), window, cx);
            this.drawer_open = false;
            cx.notify();
        }))
    }

    fn sidebar_footer_button(
        &self,
        item: &SidebarItem,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let action = item.action.clone();
        let id = format!("sidefoot-{}", item.key);
        let button = MaterialButton::new(ElementId::Name(id.into()))
            .variant(ButtonVariant::Tonal)
            .button_size(ButtonSize::Small)
            .icon(symbol(item.icon))
            .child(item.label.clone());
        button.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.sidebar_activate(action.clone(), window, cx);
            this.drawer_open = false;
            cx.notify();
        }))
    }

    fn render_sidebar_content(&self, model: &SidebarModel, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div()
            .id("sidebar-scroll")
            .flex()
            .flex_col()
            .gap(rem(8.))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(rem(8.));
        column = column.child(
            div()
                .px(rem(12.))
                .py(rem(12.))
                .text_size(rem(20.))
                .line_height(rem(28.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(ColorRole::ON_SURFACE))
                .child(model.title.clone()),
        );
        for section in &model.sections {
            if !section.title.is_empty() {
                column = column.child(
                    div()
                        .px(rem(12.))
                        .pt(rem(8.))
                        .pb(rem(4.))
                        .text_size(rem(12.))
                        .line_height(rem(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(ColorRole::ON_SURFACE_VARIANT))
                        .child(section.title.clone()),
                );
            }
            for item in &section.items {
                column = column.child(self.sidebar_row(item, cx));
            }
            if let Some(hint) = &section.hint {
                column = column.child(
                    div()
                        .px(rem(12.))
                        .py(rem(4.))
                        .text_size(rem(11.))
                        .line_height(rem(16.))
                        .text_color(color(ColorRole::ON_SURFACE_VARIANT))
                        .child(hint.clone()),
                );
            }
        }
        let mut content = div()
            .flex()
            .flex_col()
            .h_full()
            .min_h_0()
            .bg(color(ColorRole::SURFACE_CONTAINER_LOW));
        content = content.child(column);
        if !model.footer.is_empty() {
            let mut footer = div()
                .flex()
                .flex_col()
                .gap(rem(6.))
                .flex_shrink_0()
                .p(rem(8.))
                .border_t_1()
                .border_color(color(ColorRole::OUTLINE_VARIANT));
            for item in &model.footer {
                footer = footer.child(div().w_full().child(self.sidebar_footer_button(item, cx)));
            }
            content = content.child(footer);
        }
        content.into_any_element()
    }

    pub fn render_full_sidebar(&self, model: &SidebarModel, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("qelvo-sidebar")
            .w(px(280.))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .border_r_1()
            .border_color(color(ColorRole::OUTLINE_VARIANT))
            .child(self.render_sidebar_content(model, cx))
            .into_any_element()
    }

    pub fn render_rail(&self, model: &SidebarModel, cx: &mut Context<Self>) -> AnyElement {
        let mut column = div()
            .id("qelvo-rail")
            .w(px(80.))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(rem(4.))
            .p(rem(6.))
            .overflow_y_scroll()
            .bg(color(ColorRole::SURFACE_CONTAINER_LOW))
            .border_r_1()
            .border_color(color(ColorRole::OUTLINE_VARIANT));
        for section in &model.sections {
            for item in &section.items {
                let action = item.action.clone();
                let icon = if item.icon.is_empty() {
                    IconName::Info.icon()
                } else {
                    symbol(item.icon).into()
                };
                column = column.child(
                    div().w_full().flex().justify_center().child(
                        IconButton::new(
                            ElementId::Name(format!("rail-{}", item.key).into()),
                            icon,
                            item.label.clone(),
                        )
                        .variant(IconButtonVariant::Standard)
                        .selected(item.selected)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.sidebar_activate(action.clone(), window, cx);
                                this.drawer_open = false;
                                cx.notify();
                            },
                        )),
                    ),
                );
            }
        }
        for item in &model.footer {
            let action = item.action.clone();
            let icon = if item.icon.is_empty() {
                IconName::Info.icon()
            } else {
                symbol(item.icon).into()
            };
            column = column.child(
                div().w_full().flex().justify_center().child(
                    IconButton::new(
                        ElementId::Name(format!("rail-foot-{}", item.key).into()),
                        icon,
                        item.label.clone(),
                    )
                    .variant(IconButtonVariant::Tonal)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.sidebar_activate(action.clone(), window, cx);
                            this.drawer_open = false;
                            cx.notify();
                        },
                    )),
                ),
            );
        }
        column.into_any_element()
    }

    pub fn render_drawer(&self, model: &SidebarModel, cx: &mut Context<Self>) -> AnyElement {
        if !self.drawer_open {
            return div().into_any_element();
        }
        let width = model_width_from_view(model);
        let _ = width;
        div()
            .id("qelvo-drawer")
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(px(296.))
            .max_w(relative(0.86))
            .shadow_lg()
            .rounded_tr(RADIUS_CARD)
            .rounded_br(RADIUS_CARD)
            .overflow_hidden()
            .child(self.render_sidebar_content(model, cx))
            .into_any_element()
    }
}

fn model_width_from_view(_model: &SidebarModel) -> f32 {
    296.0
}

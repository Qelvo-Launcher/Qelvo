//! Page hierarchy and navigation state.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManageTab {
    GameSettings,
    AutoInstall,
    Mods,
    ResourcePacks,
    Worlds,
    Schematics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorldTab {
    Info,
    Backups,
    DataPacks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DownloadTab {
    Game,
    Modpack,
    Mod,
    ResourcePack,
    Shader,
    World,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SettingsTab {
    GlobalGame,
    Java,
    General,
    Appearance,
    Download,
    Help,
    Feedback,
    About,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Page {
    Home,
    Accounts,
    Instances,
    Manage(ManageTab),
    Worlds(WorldTab),
    Download(DownloadTab),
    ProjectDetail,
    Settings(SettingsTab),
    Multiplayer,
}

impl Page {
    pub fn title(self, view: &crate::app::AppView) -> String {
        use crate::i18n as t;
        match self {
            Page::Home => t::APP_NAME.to_string(),
            Page::Accounts => t::ACCOUNTS_TITLE.to_string(),
            Page::Instances => t::INSTANCES_TITLE.to_string(),
            Page::Manage(_) => {
                let name = view
                    .selected_instance()
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| t::HOME_NO_INSTANCE.to_string());
                format!("{} - {name}", t::MANAGE_TITLE)
            }
            Page::Worlds(_) => {
                let name = view
                    .selected_world_name()
                    .unwrap_or_else(|| t::WORLD_TITLE.to_string());
                format!("{} - {name}", t::WORLD_TITLE)
            }
            Page::Download(_) => t::DOWNLOAD_TITLE.to_string(),
            Page::ProjectDetail => match view.detail.as_ref().and_then(|d| d.project.as_ref()) {
                Some(project) => format!("{} - {}", t::DOWNLOAD_DETAILS, project.title),
                None => match view.detail.as_ref().and_then(|d| d.curse_mod.as_ref()) {
                    Some(project) => format!("{} - {}", t::DOWNLOAD_DETAILS, project.name),
                    None => t::DOWNLOAD_DETAILS.to_string(),
                },
            },
            Page::Settings(_) => t::SETTINGS_TITLE.to_string(),
            Page::Multiplayer => t::MULTIPLAYER_TITLE.to_string(),
        }
    }

    /// Whether two pages are the same top-level section (tab switches inside a
    /// section only replace the content area and do not grow the history).
    pub fn same_section(&self, other: &Page) -> bool {
        matches!(
            (self, other),
            (Page::Home, Page::Home)
                | (Page::Accounts, Page::Accounts)
                | (Page::Instances, Page::Instances)
                | (Page::Manage(_), Page::Manage(_))
                | (Page::Worlds(_), Page::Worlds(_))
                | (Page::Download(_), Page::Download(_))
                | (Page::ProjectDetail, Page::ProjectDetail)
                | (Page::Settings(_), Page::Settings(_))
                | (Page::Multiplayer, Page::Multiplayer)
        )
    }

    pub fn scroll_slot(self) -> &'static str {
        match self {
            Page::Home => "home",
            Page::Accounts => "accounts",
            Page::Instances => "instances",
            Page::Manage(_) => "manage",
            Page::Worlds(_) => "worlds",
            Page::Download(_) => "download",
            Page::ProjectDetail => "download_detail",
            Page::Settings(_) => "settings",
            Page::Multiplayer => "multiplayer",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SidebarAction {
    Navigate(Page),
    AddAuthlib,
    AddFolder,
    GlobalGameSettings,
    TestGame,
    UpdateModpack,
    OpenAccountsAdd(&'static str),
    ManageAction(&'static str),
    WorldStart,
    WorldManage,
    SelectFolder(String),
}

#[derive(Clone, Debug)]
pub struct SidebarItem {
    pub key: String,
    pub label: String,
    pub icon: &'static str,
    pub selected: bool,
    pub action: SidebarAction,
}

impl SidebarItem {
    pub fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        icon: &'static str,
        selected: bool,
        action: SidebarAction,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon,
            selected,
            action,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SidebarSection {
    pub title: String,
    pub items: Vec<SidebarItem>,
    pub hint: Option<String>,
}

pub struct SidebarModel {
    pub title: String,
    pub sections: Vec<SidebarSection>,
    pub footer: Vec<SidebarItem>,
}

impl SidebarModel {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            sections: Vec::new(),
            footer: Vec::new(),
        }
    }
}

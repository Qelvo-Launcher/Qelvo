//! Page hierarchy and navigation state.

use crate::t;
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
    /// Component/token gallery (UI_SPEC §4). Reached with QELVO_UI_GALLERY=1.
    Gallery,
}

impl Page {
    pub fn title(self, view: &crate::app::AppView) -> String {
        match self {
            Page::Home => t!("app.name").to_string(),
            Page::Accounts => t!("accounts.title").to_string(),
            Page::Instances => t!("home.instance_list").to_string(),
            Page::Manage(_) => {
                let name = view
                    .selected_instance()
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| t!("home.no_instance").to_string());
                format!("{} - {name}", t!("manage.title"))
            }
            Page::Worlds(_) => {
                let name = view
                    .selected_world_name()
                    .unwrap_or_else(|| t!("manage.worlds_open_manage").to_string());
                format!("{} - {name}", t!("manage.worlds_open_manage"))
            }
            Page::Download(_) => t!("home.download").to_string(),
            Page::ProjectDetail => match view.detail.as_ref().and_then(|d| d.project.as_ref()) {
                Some(project) => format!("{} - {}", t!("download.details"), project.title),
                None => match view.detail.as_ref().and_then(|d| d.curse_mod.as_ref()) {
                    Some(project) => format!("{} - {}", t!("download.details"), project.name),
                    None => t!("download.details").to_string(),
                },
            },
            Page::Settings(_) => t!("home.settings").to_string(),
            Page::Multiplayer => t!("home.multiplayer").to_string(),
            Page::Gallery => t!("app.component_gallery").to_string(),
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
                | (Page::Gallery, Page::Gallery)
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
            Page::Gallery => "gallery",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)] // activate() still handles footer actions not yet rehomed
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

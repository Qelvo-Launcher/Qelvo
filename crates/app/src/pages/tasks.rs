//! Instance task helpers: launch orchestration, modpack update, launch script,
//! asset repair, log cleanup and instance icon.

use crate::app::AppView;
use crate::runtime::{Command, prepare_launch_plan};
use crate::state::{DownloadJob, JobState};
use crate::t;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use qelvo_core::content;
use qelvo_core::download::CancellationToken;
use qelvo_core::settings::QuickPlayConfig;
use std::path::PathBuf;

impl AppView {
    pub fn start_launch(&mut self, quick_play: Option<QuickPlayConfig>, cx: &mut Context<Self>) {
        if self.logs.game_running {
            self.set_status(t!("tasks.the_game_is_currently_running"), true, cx);
            return;
        }
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status(t!("tasks.install_or_select_a_game_instance"), true, cx);
            self.navigate(
                crate::nav::Page::Download(crate::nav::DownloadTab::Game),
                cx,
            );
            return;
        };
        let Some(account) = self.selected_account().cloned() else {
            self.set_status(t!("diagnostics.login_required"), true, cx);
            self.navigate(crate::nav::Page::Accounts, cx);
            return;
        };
        self.pending_refreshes += 1;
        self.runtime.send(Command::LaunchGame {
            instance_id: instance.id.clone(),
            paths: self.paths.clone(),
            store: self.store.clone(),
            settings: self.settings.clone(),
            account: account.to_core(),
            quick_play,
        });
        self.set_status(t!("tasks.preparing_to_launch_the_game"), false, cx);
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn launch_with_server(&mut self, address: String, cx: &mut Context<Self>) {
        let address = address.trim();
        if address.is_empty() {
            self.set_status(t!("tasks.server_address_cannot_be_empty"), true, cx);
            return;
        }
        self.start_launch(Some(QuickPlayConfig::Multiplayer(address.to_string())), cx);
    }

    pub fn test_game(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status(t!("status.test_game_failed"), true, cx);
            return;
        };
        let Some(account) = self.selected_account().cloned() else {
            self.set_status(t!("diagnostics.login_required"), true, cx);
            return;
        };
        match prepare_launch_plan(
            &instance.id,
            &self.paths,
            &self.store,
            &self.settings,
            &account.to_core(),
            None,
        ) {
            Ok((plan, _settings, game_dir)) => {
                let program = plan.program.display();
                let _ = game_dir;
                self.set_status(
                    t!(
                        "tasks.test_game_ready_java",
                        status = (t!("status.test_game_ready")),
                        program = (program)
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(
                t!(
                    "common.label_value",
                    label = (t!("status.test_game_failed")),
                    value = (e)
                ),
                true,
                cx,
            ),
        }
    }

    pub fn inspect_modpack_from_input(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.inputs.text("update_path", cx);
        let input = raw.trim().to_string();
        if input.is_empty() {
            self.set_status(t!("tasks.enter_a_local_modpack_path_or"), true, cx);
            return;
        }
        self.ui.modpack.info = None;
        self.ui.modpack.installing = false;
        if input.contains("://") {
            let lower = input.to_ascii_lowercase();
            if !lower.starts_with("https://") {
                self.set_status(
                    t!("tasks.security_restriction_modpack_urls_must_use"),
                    true,
                    cx,
                );
                return;
            }
            self.ui.modpack.path.clear();
            self.ui.modpack.status = t!("tasks.downloading_and_checking_the_modpack");
            self.pending_refreshes += 1;
            self.runtime.send(Command::FetchModpackUrl {
                url: input,
                cache_dir: self.paths.cache_dir.clone(),
                http: self.http(),
            });
        } else {
            let path = PathBuf::from(&input);
            if !path.is_file() {
                self.set_status(
                    t!("tasks.modpack_file_not_found", arg0 = (path.display())),
                    true,
                    cx,
                );
                return;
            }
            self.ui.modpack.path = input;
            self.ui.modpack.status = t!("tasks.checking_the_modpack");
            self.pending_refreshes += 1;
            self.runtime.send(Command::InspectModpack { path });
        }
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn apply_modpack_update(
        &mut self,
        instance_id: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(info) = self.ui.modpack.info.clone() else {
            self.set_status(t!("tasks.check_the_modpack_file_first"), true, cx);
            return;
        };
        let archive = PathBuf::from(self.ui.modpack.path.trim());
        if !archive.is_file() {
            self.set_status(t!("download.the_modpack_file_does_not_exist"), true, cx);
            return;
        }
        let Some(instance) = self.store.instance(instance_id).cloned() else {
            self.set_status(t!("tasks.instance_not_found"), true, cx);
            return;
        };
        let Some(folder) = self.store.folder(&instance.folder_id).cloned() else {
            self.set_status(t!("tasks.game_folder_not_found"), true, cx);
            return;
        };
        let target_dir = instance.game_dir(&folder);
        let id = self.next_job_id();
        let cancel = CancellationToken::new();
        self.jobs.insert(
            0,
            DownloadJob {
                id,
                title: t!("tasks.update_modpack", arg0 = (instance.name)),
                progress: Default::default(),
                state: JobState::Running,
                cancel: cancel.clone(),
                target_instance: Some(instance_id.to_string()),
                retry: None,
            },
        );
        self.ui.modpack.installing = true;
        self.pending_refreshes += 1;
        self.runtime.send(Command::InstallModpack {
            id,
            archive,
            info,
            target_dir,
            curse_api_key: self.ui.curse_api_key.clone(),
            http: self.http(),
            options: self.download_options(),
            cancel,
        });
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn generate_launch_script(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
            return;
        };
        let Some(account) = self.selected_account().cloned() else {
            self.set_status(t!("diagnostics.login_required"), true, cx);
            return;
        };
        let plan = match prepare_launch_plan(
            &instance.id,
            &self.paths,
            &self.store,
            &self.settings,
            &account.to_core(),
            None,
        ) {
            Ok((plan, _, _)) => plan,
            Err(e) => {
                self.set_status(t!("common.error_detail", error = (e)), true, cx);
                return;
            }
        };
        let windows = cfg!(target_os = "windows");
        let script = plan.script(windows);
        let store = self.store.clone();
        let instance_id = instance.id.clone();
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "launch_script".into(),
            task: Box::new(move || {
                let path = store.write_launch_script(&instance_id, &script, windows)?;
                Ok(path.to_string_lossy().into_owned())
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn update_assets_task(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
            return;
        };
        let Some(folder) = self.store.folder(&instance.folder_id).cloned() else {
            self.set_status(t!("tasks.game_folder_not_found"), true, cx);
            return;
        };
        let version_id = if folder
            .versions_dir()
            .join(&instance.base_version)
            .join(format!("{}.json", instance.base_version))
            .is_file()
        {
            instance.base_version.clone()
        } else {
            instance.version_id.clone()
        };
        let id = self.next_job_id();
        let cancel = CancellationToken::new();
        self.jobs.insert(
            0,
            DownloadJob {
                id,
                title: t!("tasks.update_asset_index", arg0 = (instance.name)),
                progress: Default::default(),
                state: JobState::Running,
                cancel: cancel.clone(),
                target_instance: Some(instance.id.clone()),
                retry: None,
            },
        );
        self.pending_refreshes += 1;
        self.runtime.send(Command::UpdateAssets {
            id,
            folder_root: folder.root,
            version_id,
            http: self.http(),
            options: self.download_options(),
            cancel,
        });
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn clean_logs_task(&mut self, cx: &mut Context<Self>) {
        let Some(instance) = self.selected_instance().cloned() else {
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
            return;
        };
        let store = self.store.clone();
        let instance_id = instance.id.clone();
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "clean_logs".into(),
            task: Box::new(move || {
                let removed = store.clean_logs(&instance_id)?;
                Ok(t!(
                    "tasks.deleted_log_files",
                    arg0 = (t!("status.clean_done")),
                    removed = (removed)
                ))
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn set_instance_icon_from_input(
        &mut self,
        instance_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = self.inputs.text("inst_icon_path", cx);
        let trimmed = path.trim();
        if trimmed.is_empty() {
            self.set_status(t!("tasks.enter_an_icon_image_path"), true, cx);
            return;
        }
        let source = PathBuf::from(trimmed);
        let Some(mut instance) = self.store.instance(instance_id).cloned() else {
            self.set_status(t!("tasks.instance_not_found"), true, cx);
            return;
        };
        match content::set_instance_icon(&mut instance, &source) {
            Ok(()) => {
                if let Ok(target) = self.store.instance_mut(instance_id) {
                    target.icon = instance.icon;
                }
                self.save_store(cx);
                self.inputs.clear("inst_icon_path", window, cx);
                self.set_status(t!("tasks.instance_icon_updated"), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }
}

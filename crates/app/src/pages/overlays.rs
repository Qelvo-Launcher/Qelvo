//! Overlays: modal dialogs, login device-code dialog, download jobs panel,
//! game log window, side panels (browse/manage/screenshots/servers/NBT) and
//! status snackbar.

use crate::app::{AccountsAddMode, AppView, ConfirmAction, Modal, OverlayPanel, PackFormatChoice};
use crate::i18n as t;
use crate::pages::text_field;
use crate::runtime::Command;
use crate::state::{DownloadJob, JobState};
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::content::{self, ContentKind};
use qelvo_core::download::CancellationToken;
use qelvo_core::settings::BackgroundSetting;
use std::path::{Path, PathBuf};

fn open_external(path: &str) -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", "", path]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    let mut child = cmd.spawn()?;
    let _ = child.try_wait();
    Ok(format!("已打开 {path}"))
}

impl AppView {
    pub fn open_path_task(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let target = path.to_string_lossy().into_owned();
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "open_path".into(),
            task: Box::new(move || open_external(&target)),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn retry_job(&mut self, job_id: u64, cx: &mut Context<Self>) {
        let Some(pos) = self.jobs.iter().position(|j| j.id == job_id) else {
            return;
        };
        let Some(retry) = self.jobs[pos].retry.take() else {
            return;
        };
        let title = self.jobs[pos].title.clone();
        let target_instance = self.jobs[pos].target_instance.clone();
        let new_id = self.next_job_id();
        let cancel = CancellationToken::new();
        let command = retry(new_id, cancel.clone());
        self.pending_refreshes += 1;
        self.jobs.insert(
            0,
            DownloadJob {
                id: new_id,
                title,
                progress: Default::default(),
                state: JobState::Running,
                cancel,
                target_instance,
                retry: Some(retry),
            },
        );
        self.runtime.send(command);
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn confirm_action(
        &mut self,
        action: ConfirmAction,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            ConfirmAction::DeleteInstance { id, remove_files } => {
                match self.store.delete_instance(&id, remove_files) {
                    Ok(_) => {
                        if self.current_instance.as_deref() == Some(id.as_str()) {
                            self.current_instance = self
                                .store
                                .recent_instances()
                                .into_iter()
                                .next()
                                .map(|i| i.id.clone());
                        }
                        self.save_store(cx);
                        self.refresh_instances(cx);
                        self.set_status("实例已删除", false, cx);
                    }
                    Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
                }
            }
            ConfirmAction::DeleteFolder { id } => self.remove_folder_confirmed(&id, cx),
            ConfirmAction::DeleteContent { path } => {
                let item = self.content_items.iter().find(|i| i.path == path).cloned();
                if let Some(item) = item {
                    match content::delete_content_recoverable(&item) {
                        Ok(_) => {
                            self.refresh_content_items();
                            self.set_status("文件已移入回收站（目录内 .qelvo-trash）", false, cx);
                        }
                        Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
                    }
                }
            }
            ConfirmAction::DeleteWorld { folder } => {
                if let Some(saves) = self.selected_instance().map(|i| {
                    let folder_obj = self.store.folder(&i.folder_id).cloned();
                    match folder_obj {
                        Some(f) => i.saves_dir(&f),
                        None => self.paths.default_game_dir.join("saves"),
                    }
                }) {
                    match content::delete_world_recoverable(&saves, &folder) {
                        Ok(_) => {
                            if self
                                .ui
                                .selected_world_dir
                                .as_ref()
                                .and_then(|p| p.file_name())
                                .is_some_and(|n| n == folder.as_str())
                            {
                                self.ui.selected_world_dir = None;
                            }
                            self.refresh_instance_data(cx);
                            self.set_status("世界已移入回收站", false, cx);
                        }
                        Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
                    }
                }
            }
            ConfirmAction::DeleteScreenshot { path } => {
                let result = path
                    .parent()
                    .map(|dir| {
                        let trash = dir.join(".qelvo-trash");
                        std::fs::create_dir_all(&trash)?;
                        let name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned();
                        let dest =
                            trash.join(format!("{name}.{}", qelvo_core::instances::now_millis()));
                        std::fs::rename(&path, dest)
                    })
                    .unwrap_or_else(|| Err(std::io::Error::other("没有父目录")));
                match result {
                    Ok(_) => {
                        self.refresh_instance_data(cx);
                        self.set_status("截图已移入回收站", false, cx);
                    }
                    Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
                }
            }
            ConfirmAction::DeleteServer { index } => {
                let Some(path) = self.servers_dat_path() else {
                    return;
                };
                match content::delete_server(&path, index) {
                    Ok(()) => {
                        self.servers = content::read_servers(&path).unwrap_or_default();
                        self.set_status(t::SERVER_DELETED, false, cx);
                    }
                    Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
                }
            }
            ConfirmAction::DeleteAccount { id } => self.delete_account_confirmed(&id, cx),
            ConfirmAction::DeleteBackup { path } => match std::fs::remove_file(&path) {
                Ok(()) => {
                    self.backups = self
                        .selected_instance()
                        .map(|i| self.instance_game_dir(i))
                        .map(|dir| {
                            content::list_backups(&match self.content_kind {
                                ContentKind::Mod => dir.join("mods"),
                                ContentKind::ResourcePack => dir.join("resourcepacks"),
                                ContentKind::ShaderPack => dir.join("shaderpacks"),
                                ContentKind::Datapack => dir.join("datapacks"),
                                ContentKind::Schematic => dir.join("schematics"),
                            })
                            .unwrap_or_default()
                        })
                        .unwrap_or_default();
                    self.refresh_world_detail();
                    self.set_status("备份已删除", false, cx);
                }
                Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
            },
            ConfirmAction::RestoreWorldBackup { path } => {
                let saves = self
                    .ui
                    .selected_world_dir
                    .as_ref()
                    .and_then(|d| d.parent())
                    .map(|p| p.to_path_buf())
                    .or_else(|| {
                        path.parent()?
                            .parent()?
                            .parent()
                            .map(|game_dir| game_dir.join("saves"))
                    });
                let Some(saves) = saves else {
                    return;
                };
                match content::restore_world_backup(&saves, &path) {
                    Ok(_) => {
                        self.refresh_world_detail();
                        self.refresh_instance_data(cx);
                        self.set_status(t::WORLD_RESTORED, false, cx);
                    }
                    Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
                }
            }
            ConfirmAction::DeleteDatapack { world_dir, pack_id } => {
                let datapack = world_dir.join("datapacks").join(&pack_id);
                let trash = world_dir.join(".qelvo-trash");
                let result = (|| -> anyhow::Result<()> {
                    std::fs::create_dir_all(&trash)?;
                    let dest =
                        trash.join(format!("{pack_id}.{}", qelvo_core::instances::now_millis()));
                    std::fs::rename(&datapack, dest)?;
                    Ok(())
                })();
                match result {
                    Ok(()) => {
                        self.refresh_world_detail();
                        self.set_status("数据包已移入回收站", false, cx);
                    }
                    Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
                }
            }
            ConfirmAction::DeleteSchematic { path } => {
                let result = (|| -> anyhow::Result<()> {
                    let root = self
                        .selected_instance()
                        .map(|i| self.instance_game_dir(i).join("schematics"))
                        .unwrap_or_else(|| self.paths.default_game_dir.join("schematics"));
                    let trash = root.join(".qelvo-trash");
                    std::fs::create_dir_all(&trash)?;
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    let dest =
                        trash.join(format!("{name}.{}", qelvo_core::instances::now_millis()));
                    std::fs::rename(&path, dest)?;
                    Ok(())
                })();
                match result {
                    Ok(()) => {
                        self.refresh_instance_data(cx);
                        self.set_status("原理图已移入回收站", false, cx);
                    }
                    Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
                }
            }
        }
        self.modal = None;
        cx.notify();
    }

    pub fn rename_instance_now(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.inputs.text("rename_name", cx);
        match self.store.rename_instance(id, &name) {
            Ok(()) => {
                self.save_store(cx);
                self.inputs.clear("rename_name", window, cx);
                self.modal = None;
                self.set_status("实例已重命名", false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn copy_instance_now(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.inputs.text("rename_name", cx);
        match self.store.copy_instance(id, &name) {
            Ok(new_id) => {
                self.current_instance = Some(new_id);
                self.save_store(cx);
                self.inputs.clear("rename_name", window, cx);
                self.modal = None;
                self.refresh_instances(cx);
                self.set_status("实例已复制", false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn delete_instance_now(
        &mut self,
        id: &str,
        remove_files: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm_action(
            ConfirmAction::DeleteInstance {
                id: id.to_string(),
                remove_files,
            },
            _window,
            cx,
        );
    }

    pub fn add_folder_modal_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.add_game_folder(window, cx) {
            self.modal = None;
        }
        cx.notify();
    }

    pub fn export_modpack_now(
        &mut self,
        instance_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(instance) = self.store.instance(instance_id).cloned() else {
            return;
        };
        let Some(folder) = self.store.folder(&instance.folder_id).cloned() else {
            return;
        };
        let dest_text = self.inputs.text("export_path", cx);
        if dest_text.trim().is_empty() {
            self.set_status("请填写导出 zip 路径", true, cx);
            return;
        }
        let mut dest = PathBuf::from(dest_text.trim());
        if dest.extension().is_none() {
            dest.set_extension("zip");
        }
        let format = self.ui.export_format.to_core();
        let request = qelvo_core::modpack::ModpackExportRequest::standard(
            format,
            &instance.name,
            "1.0.0",
            &instance.base_version,
            instance.loader.as_ref().map(|l| {
                let mut loader = l.clone();
                loader.profile_version_id = instance.version_id.clone();
                loader
            }),
        );
        let game_dir = instance.game_dir(&folder);
        let id = self.next_job_id();
        let cancel = CancellationToken::new();
        self.jobs.insert(
            0,
            DownloadJob {
                id,
                title: format!("导出整合包：{}", instance.name),
                progress: Default::default(),
                state: JobState::Running,
                cancel,
                target_instance: Some(instance_id.to_string()),
                retry: None,
            },
        );
        self.job_panel_open = true;
        self.runtime.send(Command::ExportModpack {
            id,
            request,
            game_dir,
            dest,
        });
        self.inputs.clear("export_path", window, cx);
        self.modal = None;
        self.kick_poll(cx);
        cx.notify();
    }

    pub fn save_server_editor(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.servers_dat_path() else {
            self.set_status("请先选择实例", true, cx);
            return;
        };
        let name = self.inputs.text("server_name", cx);
        let address = self.inputs.text("server_address", cx);
        let result = match index {
            Some(i) => content::update_server(&path, i, &name, &address),
            None => content::add_server(&path, &name, &address),
        };
        match result {
            Ok(()) => {
                self.servers = content::read_servers(&path).unwrap_or_default();
                self.inputs.clear("server_name", window, cx);
                self.inputs.clear("server_address", window, cx);
                self.modal = None;
                self.set_status(t::SERVER_SAVED, false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn create_world_backup_from_modal(
        &mut self,
        world_dir: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder_name) = world_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
        else {
            return;
        };
        let Some(saves) = world_dir.parent().map(|p| p.to_path_buf()) else {
            return;
        };
        let game_dir = saves
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| self.paths.default_game_dir.clone());
        let named = self.inputs.text("world_backup_name", cx);
        // Optional extra zip copy with the chosen name; the official backup is
        // kept in `<saves>/qelvo-world-backups` for restore.
        let result = content::backup_world(&saves, &game_dir, &folder_name);
        match result {
            Ok(backup) => {
                if !named.trim().is_empty() {
                    let safe = qelvo_core::paths::sanitize_file_name(named.trim());
                    let extra = backup.with_file_name(format!(
                        "{}-{}.zip",
                        safe.trim_end_matches(".zip"),
                        qelvo_core::instances::now_millis()
                    ));
                    let _ = std::fs::copy(&backup, extra);
                }
                self.inputs.clear("world_backup_name", window, cx);
                self.refresh_world_detail();
                self.modal = None;
                self.set_status(
                    format!("{}：{}", t::WORLD_BACKUP_CREATED, backup.display()),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn move_schematic_now(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.inputs.text("schem_move_target", cx);
        let root = self
            .selected_instance()
            .map(|i| self.instance_game_dir(i).join("schematics"))
            .unwrap_or_else(|| self.paths.default_game_dir.join("schematics"));
        let Some(entry) = self.schematics.iter().find(|s| s.path == path).cloned() else {
            self.set_status("找不到原理图", true, cx);
            return;
        };
        match content::move_schematic(&entry, &root, target.trim()) {
            Ok(dest) => {
                self.inputs.clear("schem_move_target", window, cx);
                self.modal = None;
                self.refresh_instance_data(cx);
                self.set_status(format!("已移动至 {}", dest.display()), false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn servers_dat_path(&self) -> Option<PathBuf> {
        self.selected_instance()
            .map(|i| self.instance_game_dir(i).join("servers.dat"))
    }

    pub fn screenshot_background(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !path.is_file() {
            self.set_status("截图文件不存在", true, cx);
            return;
        }
        self.settings.appearance.background = BackgroundSetting::Image(path.to_path_buf());
        self.save_settings_silent(cx);
        self.applied_theme_key = None;
        self.set_status(t::BACKGROUND_SET, false, cx);
        cx.notify();
    }

    pub fn copy_screenshot_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        let dest_dir = self.paths.data_dir.join("screenshots");
        let result = (|| -> anyhow::Result<PathBuf> {
            std::fs::create_dir_all(&dest_dir)?;
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let dest = dest_dir.join(format!("{}-{}", qelvo_core::instances::now_millis(), name));
            std::fs::copy(path, &dest)?;
            Ok(dest)
        })();
        match result {
            Ok(dest) => self.set_status(format!("{}：{}", t::COPIED, dest.display()), false, cx),
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn render_overlays(
        &mut self,
        root: Stateful<Div>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut root = root;

        // ------------------------------------------------------------
        // Modal dialogs
        // ------------------------------------------------------------
        if let Some(modal) = self.modal.clone() {
            let weak = cx.weak_entity();
            let dismiss = move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.modal = None;
                    cx.notify();
                });
            };
            let dialog = match modal {
                Modal::Confirm {
                    title,
                    body,
                    confirm_label,
                    danger,
                    action,
                } => {
                    let mut confirm = MaterialButton::new("confirm-dialog-ok")
                        .variant(ButtonVariant::Filled)
                        .child(confirm_label);
                    if danger {
                        confirm = confirm.tone(ButtonTone::Danger);
                    }
                    let action_ok = action.clone();
                    MaterialDialog::new("qelvo-confirm-dialog")
                        .headline(title)
                        .supporting_text(body)
                        .action(
                            MaterialButton::new("confirm-dialog-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(confirm.on_click(cx.listener(move |this, _, window, cx| {
                            this.confirm_action(action_ok.clone(), window, cx);
                        })))
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::DeleteInstance { id, name } => {
                    MaterialDialog::new("qelvo-delete-instance-dialog")
                        .headline(format!("删除实例：{name}"))
                        .supporting_text("请选择仅删除实例记录，或同时把隔离目录移入回收站。")
                        .action(
                            MaterialButton::new("delete-inst-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("delete-inst-record")
                                .variant(ButtonVariant::Outlined)
                                .tone(ButtonTone::Danger)
                                .child(t::CONFIRM_DELETE_INSTANCE)
                                .on_click(cx.listener({
                                    let id = id.clone();
                                    move |this, _, window, cx| {
                                        this.delete_instance_now(&id, false, window, cx)
                                    }
                                })),
                        )
                        .action(
                            MaterialButton::new("delete-inst-files")
                                .variant(ButtonVariant::Filled)
                                .tone(ButtonTone::Danger)
                                .child(t::CONFIRM_DELETE_INSTANCE_FILES)
                                .on_click(cx.listener({
                                    let id = id.clone();
                                    move |this, _, window, cx| {
                                        this.delete_instance_now(&id, true, window, cx)
                                    }
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::RenameInstance { id } => {
                    let field = text_field(
                        "rename-instance-field",
                        self.inputs.entity("rename_name"),
                        t::RENAME_NEW_NAME,
                    );
                    MaterialDialog::new("qelvo-rename-dialog")
                        .headline(format!("{} - {}", t::MANAGE_RENAME, t::RENAME_NEW_NAME))
                        .content(field)
                        .action(
                            MaterialButton::new("rename-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("rename-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t::RENAME_BUTTON)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.rename_instance_now(&id, window, cx);
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::CopyInstance { id } => {
                    let field = text_field(
                        "copy-instance-field",
                        self.inputs.entity("rename_name"),
                        "新实例名称",
                    );
                    MaterialDialog::new("qelvo-copy-dialog")
                        .headline(t::MANAGE_COPY)
                        .supporting_text("复制实例记录；若使用版本隔离，会同时复制隔离目录。")
                        .content(field)
                        .action(
                            MaterialButton::new("copy-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("copy-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t::MANAGE_COPY)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.copy_instance_now(&id, window, cx);
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::AddFolder => {
                    let name_field = text_field(
                        "add-folder-name",
                        self.inputs.entity("folder_name"),
                        t::INSTANCES_FOLDER_NAME,
                    );
                    let path_field = text_field(
                        "add-folder-path",
                        self.inputs.entity("folder_path"),
                        t::INSTANCES_FOLDER_PATH,
                    );
                    MaterialDialog::new("qelvo-add-folder-dialog")
                        .headline(t::INSTANCES_ADD_FOLDER)
                        .content(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(12.))
                                .child(name_field)
                                .child(path_field),
                        )
                        .action(
                            MaterialButton::new("add-folder-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("add-folder-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t::ADD)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_folder_modal_now(window, cx);
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::ExportModpack { instance_id } => {
                    let mut chips = div().flex().gap(rem(8.)).flex_wrap();
                    for choice in PackFormatChoice::ALL {
                        chips = chips.child(
                            FilterChip::new(
                                ElementId::Name(format!("export-format-{choice:?}").into()),
                                choice.label(),
                            )
                            .selected(self.ui.export_format == choice)
                            .on_toggle(cx.listener(
                                move |this, _, _, cx| {
                                    this.ui.export_format = choice;
                                    cx.notify();
                                },
                            )),
                        );
                    }
                    let path_field = text_field(
                        "export-modpack-path",
                        self.inputs.entity("export_path"),
                        t::EXPORT_MODPACK_PATH_PH,
                    );
                    MaterialDialog::new("qelvo-export-dialog")
                        .headline(t::MANAGE_EXPORT_MODPACK)
                        .supporting_text("导出当前实例的 mods、config、resourcepacks、shaderpacks 与 options.txt。")
                        .content(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(12.))
                                .child(div().text_size(rem(13.)).child(t::EXPORT_MODPACK_FORMAT))
                                .child(chips)
                                .child(path_field),
                        )
                        .action(
                            MaterialButton::new("export-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("export-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t::EXPORT_MODPACK_BUTTON)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.export_modpack_now(&instance_id, window, cx);
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::UpdateModpack { instance_id } => {
                    let info_line = self.ui.modpack.status.clone();
                    let has_archive =
                        self.ui.modpack.info.is_some() && !self.ui.modpack.path.is_empty();
                    let path_field = text_field(
                        "update-modpack-field",
                        self.inputs.entity("update_path"),
                        t::UPDATE_MODPACK_PH,
                    );
                    let mut content = div().flex().flex_col().gap(rem(10.)).child(path_field);
                    if !info_line.is_empty() {
                        content = content.child(ui::secondary(info_line));
                    }
                    let inspect = MaterialButton::new("update-modpack-inspect")
                        .variant(ButtonVariant::Outlined)
                        .child("检查整合包")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.inspect_modpack_from_input(window, cx);
                        }));
                    let apply = MaterialButton::new("update-modpack-apply")
                        .variant(ButtonVariant::Filled)
                        .disabled(!has_archive)
                        .child(t::UPDATE_MODPACK_BUTTON)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.apply_modpack_update(&instance_id, window, cx);
                        }));
                    content = content.child(div().flex().gap(rem(8.)).child(inspect).child(apply));
                    MaterialDialog::new("qelvo-update-modpack-dialog")
                        .headline(t::MANAGE_UPDATE_MODPACK)
                        .supporting_text("选择本地整合包或 https 链接；导入前会检查格式与路径安全。更新前会保留实例现有文件。")
                        .content(content)
                        .action(
                            MaterialButton::new("update-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::ServerEditor {
                    index,
                    name,
                    address,
                } => {
                    let _ = (name, address);
                    let name_field = text_field(
                        "server-name-field",
                        self.inputs.entity("server_name"),
                        t::SERVER_NAME,
                    );
                    let address_field = text_field(
                        "server-address-field",
                        self.inputs.entity("server_address"),
                        t::SERVER_ADDRESS,
                    );
                    MaterialDialog::new("qelvo-server-dialog")
                        .headline(if index.is_some() {
                            "编辑服务器"
                        } else {
                            t::SERVER_ADD_EDIT
                        })
                        .content(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(12.))
                                .child(name_field)
                                .child(address_field),
                        )
                        .action(
                            MaterialButton::new("server-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("server-save")
                                .variant(ButtonVariant::Filled)
                                .child(t::SAVE)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.save_server_editor(index, window, cx);
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::NewWorldBackup { world_dir } => {
                    let name_field = text_field(
                        "world-backup-name-field",
                        self.inputs.entity("world_backup_name"),
                        "备份名称（可选）",
                    );
                    MaterialDialog::new("qelvo-world-backup-dialog")
                        .headline(t::WORLD_BACKUP_CREATE)
                        .supporting_text(
                            "将世界打包为 zip 保存在 backups/worlds，可随时恢复或导出。",
                        )
                        .content(name_field)
                        .action(
                            MaterialButton::new("world-backup-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("world-backup-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t::WORLD_BACKUP_CREATE)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.create_world_backup_from_modal(&world_dir, window, cx);
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::SchematicMove { path } => {
                    let target = self.inputs.text("schem_move_target", cx);
                    let root = self
                        .selected_instance()
                        .map(|i| self.instance_game_dir(i).join("schematics"))
                        .unwrap_or_default();
                    let mut folders = vec!["".to_string()];
                    if let Ok(entries) = std::fs::read_dir(&root) {
                        for entry in entries.flatten() {
                            if entry.path().is_dir() {
                                let n = entry.file_name().to_string_lossy().into_owned();
                                if !n.starts_with('.') {
                                    folders.push(n);
                                }
                            }
                        }
                    }
                    let mut chips = div().flex().gap(rem(8.)).flex_wrap();
                    for (i, folder) in folders.iter().enumerate() {
                        let value = folder.clone();
                        let label = if folder.is_empty() {
                            "根目录".to_string()
                        } else {
                            folder.clone()
                        };
                        chips = chips.child(
                            FilterChip::new(
                                ElementId::Name(format!("schem-target-{i}").into()),
                                label,
                            )
                            .selected(target.trim() == folder)
                            .on_toggle(cx.listener(
                                move |this, _, window, cx| {
                                    this.inputs
                                        .set("schem_move_target", value.clone(), window, cx);
                                    this.ui.schematic_move_target = value.clone();
                                    cx.notify();
                                },
                            )),
                        );
                    }
                    let field = text_field(
                        "schematic-move-field",
                        self.inputs.entity("schem_move_target"),
                        "目标子文件夹（留空为根目录）",
                    );
                    MaterialDialog::new("qelvo-schematic-move-dialog")
                        .headline(t::MANAGE_SCHEMATICS_MOVE)
                        .content(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(12.))
                                .child(chips)
                                .child(field),
                        )
                        .action(
                            MaterialButton::new("schem-move-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t::CANCEL)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("schem-move-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t::MANAGE_SCHEMATICS_MOVE)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.move_schematic_now(&path, window, cx);
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
            };
            root = root.child(dialog);
        }

        // ------------------------------------------------------------
        // Login device-code dialog
        // ------------------------------------------------------------
        if let Some(login) = &self.login {
            let weak = cx.weak_entity();
            let cancel_dismiss = move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    if let Some(login) = this.login.take() {
                        login.cancel.cancel();
                    }
                    cx.notify();
                });
            };
            let mut content = div().flex().flex_col().gap(rem(12.));
            if let Some(code) = &login.user_code {
                content = content.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(rem(6.))
                        .p(rem(16.))
                        .rounded(RADIUS_CARD)
                        .bg(color(ColorRole::SURFACE_CONTAINER_HIGH))
                        .child(
                            div()
                                .text_size(rem(12.))
                                .text_color(color(ColorRole::ON_SURFACE_VARIANT))
                                .child(t::ACCOUNTS_DEVICE_CODE),
                        )
                        .child(
                            div()
                                .text_size(rem(32.))
                                .font_weight(FontWeight::BOLD)
                                .child(code.clone()),
                        )
                        .child(ui::secondary(login.verification_url.clone())),
                );
                let code_copy = code.clone();
                let url_open = login.verification_url.clone();
                content = content.child(
                    div()
                        .flex()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(
                            MaterialButton::new("login-copy-code")
                                .variant(ButtonVariant::Filled)
                                .icon(crate::app::symbol("content_copy"))
                                .child(t::ACCOUNTS_DEVICE_COPY)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        code_copy.clone(),
                                    ));
                                    this.set_status(t::ACCOUNTS_DEVICE_COPIED, false, cx);
                                })),
                        )
                        .child(
                            MaterialButton::new("login-open-browser")
                                .variant(ButtonVariant::Tonal)
                                .icon(crate::app::symbol("open_in_new"))
                                .child(t::ACCOUNTS_DEVICE_OPEN)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let url = url_open.clone();
                                    this.runtime.send(Command::RunTask {
                                        tag: "open_url".into(),
                                        task: Box::new(move || open_external(&url)),
                                    });
                                    this.kick_poll(cx);
                                })),
                        ),
                );
            }
            let status_text = if login
                .expires_at
                .is_some_and(|deadline| std::time::Instant::now() >= deadline)
            {
                t::ACCOUNTS_DEVICE_EXPIRED.to_string()
            } else {
                let remaining = login
                    .expires_at
                    .map(|d| {
                        d.saturating_duration_since(std::time::Instant::now())
                            .as_secs()
                    })
                    .unwrap_or(0);
                if remaining > 0 {
                    format!("{}（剩余 {remaining} 秒）", login.status)
                } else {
                    login.status.clone()
                }
            };
            content = content.child(ui::secondary(status_text));
            if let Some(failure) = &login.failure {
                content = content.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(rem(4.))
                        .p(rem(12.))
                        .rounded(RADIUS_CARD)
                        .bg(color(ColorRole::ERROR_CONTAINER))
                        .child(
                            div()
                                .text_size(rem(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                                .child(failure.title.clone()),
                        )
                        .child(
                            div()
                                .text_size(rem(13.))
                                .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                                .child(failure.explanation.clone()),
                        )
                        .child(
                            div()
                                .text_size(rem(13.))
                                .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                                .child(failure.solution.clone()),
                        )
                        .when(!failure.detail.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(rem(11.))
                                    .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                                    .child(failure.detail.clone()),
                            )
                        }),
                );
            }
            let dialog = MaterialDialog::new("qelvo-login-dialog")
                .headline(t::TITLE_LOGIN)
                .supporting_text(t::ACCOUNTS_MS_DESC)
                .content(content)
                .action(
                    MaterialButton::new("login-cancel")
                        .variant(ButtonVariant::Text)
                        .child(t::CANCEL)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(login) = this.login.take() {
                                login.cancel.cancel();
                            }
                            this.ui.accounts_add_mode = AccountsAddMode::None;
                            cx.notify();
                        })),
                )
                .modal(true)
                .on_dismiss(cancel_dismiss);
            root = root.child(dialog);
        }

        // ------------------------------------------------------------
        // Download jobs panel
        // ------------------------------------------------------------
        if self.job_panel_open {
            let weak = cx.weak_entity();
            let close_jobs = move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.job_panel_open = false;
                    cx.notify();
                });
            };
            let mut content = div().flex().flex_col().gap(rem(8.));
            if self.jobs.is_empty() {
                content = content.child(ui::secondary(t::JOB_NONE));
            }
            if !self.job_panel_collapsed {
                let snapshots: Vec<_> = self
                    .jobs
                    .iter()
                    .map(|job| {
                        (
                            job.id,
                            job.title.clone(),
                            job.progress.fraction(),
                            job.progress.speed_bytes_per_sec,
                            job.progress.remaining_files(),
                            job.state.clone(),
                            job.cancel.clone(),
                            job.retry.is_some(),
                        )
                    })
                    .collect();
                for (id, title, pct, speed_bps, remaining_files, state, cancel, can_retry) in
                    snapshots
                {
                    let state_label = match &state {
                        JobState::Running => t::JOB_RUNNING.to_string(),
                        JobState::Done(msg) => format!("{}：{msg}", t::JOB_DONE),
                        JobState::Failed(msg) => format!("{}：{msg}", t::JOB_FAILED),
                        JobState::Cancelled => t::JOB_CANCELLED.to_string(),
                    };
                    let speed = format!(
                        "{}/s · {} {}",
                        ui::format_bytes(speed_bps),
                        t::JOB_REMAINING,
                        remaining_files
                    );
                    let mut buttons = div().flex().items_center().gap(rem(4.));
                    match state {
                        JobState::Running => {
                            buttons = buttons.child(
                                MaterialButton::new(("job-cancel", id))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t::JOB_CANCEL)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cancel.cancel();
                                        this.set_status("已请求取消任务", false, cx);
                                    })),
                            );
                        }
                        JobState::Failed(_) if can_retry => {
                            buttons = buttons.child(
                                MaterialButton::new(("job-retry", id))
                                    .variant(ButtonVariant::Tonal)
                                    .button_size(ButtonSize::Small)
                                    .child(t::JOB_RETRY)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.retry_job(id, cx);
                                    })),
                            );
                        }
                        _ => {}
                    }
                    let row = div()
                        .flex()
                        .flex_col()
                        .gap(rem(4.))
                        .p(rem(10.))
                        .rounded(RADIUS_CARD)
                        .bg(color(ColorRole::SURFACE_CONTAINER))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(rem(8.))
                                .child(
                                    div()
                                        .text_size(rem(14.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(title.clone()),
                                )
                                .child(buttons),
                        )
                        .child(linear_progress(
                            ("job-progress", id),
                            title.clone(),
                            Some(pct),
                            px(4.),
                            false,
                            window,
                            cx,
                        ))
                        .child(ui::secondary(format!(
                            "{} · {} · {:.0}%",
                            state_label,
                            speed,
                            pct * 100.0
                        )));
                    content = content.child(row);
                }
            }
            let collapsed = self.job_panel_collapsed;
            let dialog = MaterialDialog::new("qelvo-jobs-dialog")
                .headline(t::TITLE_DOWNLOADS)
                .supporting_text(format!("{} 个任务", self.jobs.len()))
                .content(content)
                .action(
                    MaterialButton::new("jobs-collapse")
                        .variant(ButtonVariant::Text)
                        .child(if collapsed {
                            t::JOB_EXPAND
                        } else {
                            t::JOB_COLLAPSE
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.job_panel_collapsed = !this.job_panel_collapsed;
                            cx.notify();
                        })),
                )
                .action(
                    MaterialButton::new("jobs-close")
                        .variant(ButtonVariant::Text)
                        .child(t::JOB_CLOSE)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.job_panel_open = false;
                            cx.notify();
                        })),
                )
                .modal(true)
                .on_dismiss(close_jobs);
            root = root.child(dialog);
        }

        // ------------------------------------------------------------
        // Game log window
        // ------------------------------------------------------------
        if self.show_log_dialog {
            let weak = cx.weak_entity();
            let close_log = move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.show_log_dialog = false;
                    cx.notify();
                });
            };
            let lines = self.logs.lines.clone();
            let crash = self.logs.crash.clone();
            let running = self.logs.game_running;
            let max_lines = self.logs.max_lines;
            let auto_scroll = self.logs.auto_scroll;
            let wrap = self.logs.wrap;
            let always_on_top = self.logs.always_on_top;
            let export_path = self.inputs.text("log_export_path", cx);
            let log_font = self
                .settings
                .appearance
                .log_font_family
                .clone()
                .unwrap_or_else(|| "Noto Sans Mono CJK SC".to_string());

            let mut content = div().flex().flex_col().gap(rem(10.));
            let mut tools = div().flex().items_center().gap(rem(8.)).flex_wrap();
            tools = tools
                .child(
                    FilterChip::new("log-lines-500", "500 行")
                        .selected(max_lines == 500)
                        .on_toggle(cx.listener(|this, _, _, cx| {
                            this.logs.max_lines = 500;
                            this.settings.log_window.max_lines = 500;
                            this.trim_logs();
                            cx.notify();
                        })),
                )
                .child(
                    FilterChip::new("log-lines-2000", "2000 行")
                        .selected(max_lines == 2000)
                        .on_toggle(cx.listener(|this, _, _, cx| {
                            this.logs.max_lines = 2000;
                            this.settings.log_window.max_lines = 2000;
                            this.trim_logs();
                            cx.notify();
                        })),
                )
                .child(
                    FilterChip::new("log-lines-10000", "10000 行")
                        .selected(max_lines == 10000)
                        .on_toggle(cx.listener(|this, _, _, cx| {
                            this.logs.max_lines = 10000;
                            this.settings.log_window.max_lines = 10000;
                            this.trim_logs();
                            cx.notify();
                        })),
                )
                .child(
                    MaterialSwitch::new("log-auto-scroll", t::LOG_AUTO_SCROLL)
                        .show_label(true)
                        .checked(auto_scroll)
                        .on_change(cx.listener(|this, value: &bool, _, cx| {
                            this.logs.auto_scroll = *value;
                            this.settings.log_window.auto_scroll = *value;
                            cx.notify();
                        })),
                )
                .child(
                    MaterialSwitch::new("log-wrap", t::LOG_WRAP)
                        .show_label(true)
                        .checked(wrap)
                        .on_change(cx.listener(|this, value: &bool, _, cx| {
                            this.logs.wrap = *value;
                            this.settings.log_window.wrap_lines = *value;
                            cx.notify();
                        })),
                )
                .child(
                    MaterialSwitch::new("log-on-top", t::LOG_ALWAYS_ON_TOP)
                        .show_label(true)
                        .checked(always_on_top)
                        .on_change(cx.listener(|this, value: &bool, _, cx| {
                            this.logs.always_on_top = *value;
                            this.settings.log_window.always_on_top = *value;
                            cx.notify();
                        })),
                );
            content = content.child(tools);

            let joined = lines.join("\n");
            let log_handle = self.scroll_handle("log-dialog");
            let mut log_box = div()
                .id("log-lines-scroll")
                .flex()
                .flex_col()
                .gap(px(1.))
                .p(rem(8.))
                .h(px(260.))
                .overflow_y_scroll()
                .track_scroll(&log_handle)
                .rounded(RADIUS_CARD)
                .bg(color(ColorRole::SURFACE_CONTAINER_HIGHEST))
                .font_family(log_font)
                .text_size(rem(12.));
            if lines.is_empty() {
                log_box = log_box.child(ui::secondary(t::LOG_EMPTY));
            } else {
                for (index, line) in lines.iter().enumerate() {
                    log_box = log_box.child(
                        div()
                            .when(!wrap, |d| d.whitespace_nowrap())
                            .when(wrap, |d| d.whitespace_normal())
                            .child(line.clone())
                            .into_any_element(),
                    );
                    let _ = index;
                }
            }
            content = content.child(log_box);

            if let Some(report) = &crash {
                let mut crash_box = div()
                    .flex()
                    .flex_col()
                    .gap(rem(4.))
                    .p(rem(12.))
                    .rounded(RADIUS_CARD)
                    .bg(color(ColorRole::ERROR_CONTAINER))
                    .child(
                        div()
                            .text_size(rem(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                            .child(format!("{}：{}", t::CRASH_ANALYSIS, report.cause.title())),
                    )
                    .child(
                        div()
                            .text_size(rem(13.))
                            .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                            .child(report.cause.explanation()),
                    )
                    .child(
                        div()
                            .text_size(rem(13.))
                            .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                            .child(format!("{}：{}", t::CRASH_FIX, report.cause.solution())),
                    );
                if !report.matched_line.is_empty() {
                    crash_box = crash_box.child(
                        div()
                            .text_size(rem(11.))
                            .text_color(color(ColorRole::ON_ERROR_CONTAINER))
                            .child(qelvo_core::logs::redact_patterns(&report.matched_line)),
                    );
                }
                content = content.child(crash_box);
            }

            let export_field = text_field(
                "log-export-field",
                self.inputs.entity("log_export_path"),
                t::LOG_EXPORT_PH,
            );
            content = content.child(export_field);
            let default_target = if export_path.trim().is_empty() {
                self.paths.logs_dir().join(format!(
                    "qelvo-export-{}.log",
                    qelvo_core::instances::now_millis()
                ))
            } else {
                PathBuf::from(export_path.trim())
            };
            let target_copy = default_target.clone();
            let joined_copy = joined.clone();
            let mut action_buttons = div().flex().gap(rem(8.)).flex_wrap();
            action_buttons = action_buttons
                .child(
                    MaterialButton::new("log-copy")
                        .variant(ButtonVariant::Text)
                        .icon(crate::app::symbol("content_copy"))
                        .child(t::LOG_COPY)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(joined_copy.clone()));
                            this.set_status(t::COPIED, false, cx);
                        })),
                )
                .child(
                    MaterialButton::new("log-export")
                        .variant(ButtonVariant::Outlined)
                        .child(t::LOG_EXPORT)
                        .on_click(cx.listener({
                            let target = default_target.clone();
                            let text = joined.clone();
                            move |this, _, _, cx| {
                                this.export_log_task(
                                    target.clone(),
                                    text.clone(),
                                    "export_logs",
                                    cx,
                                );
                            }
                        })),
                )
                .child(
                    MaterialButton::new("log-export-threads")
                        .variant(ButtonVariant::Outlined)
                        .child(t::LOG_EXPORT_THREADS)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.export_thread_stack(target_copy.clone(), cx);
                        })),
                );
            if crash.is_some() {
                let text = joined.clone();
                action_buttons = action_buttons.child(
                    MaterialButton::new("log-export-crash")
                        .variant(ButtonVariant::Outlined)
                        .child(t::CRASH_EXPORT)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.export_crash_task(
                                default_target.with_extension("crash.txt"),
                                text.clone(),
                                cx,
                            );
                        })),
                );
            }
            if running {
                action_buttons = action_buttons.child(
                    MaterialButton::new("log-kill")
                        .variant(ButtonVariant::Filled)
                        .tone(ButtonTone::Danger)
                        .child(t::LOG_KILL)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.runtime.send(Command::KillGame);
                            this.set_status("已请求结束游戏进程", false, cx);
                        })),
                );
            }
            content = content.child(action_buttons);

            let dialog = MaterialDialog::new("qelvo-log-dialog")
                .size(DialogSize::Large)
                .headline(t::TITLE_LOG)
                .supporting_text(if let Some(code) = self.logs.last_exit {
                    format!(
                        "上次退出码：{code}{}",
                        self.logs
                            .log_path
                            .as_ref()
                            .map(|p| format!(" · {p}"))
                            .unwrap_or_default()
                    )
                } else {
                    self.logs
                        .log_path
                        .clone()
                        .unwrap_or_else(|| t::TITLE_LOG.to_string())
                })
                .content(content)
                .action(
                    MaterialButton::new("log-close")
                        .variant(ButtonVariant::Text)
                        .child(t::CLOSE)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_log_dialog = false;
                            cx.notify();
                        })),
                )
                .modal(true)
                .on_dismiss(close_log);
            root = root.child(dialog);
        }

        // ------------------------------------------------------------
        // Side panels: browse / manage / screenshots / servers / NBT
        // ------------------------------------------------------------
        if let Some(panel) = self.ui.panel {
            let weak = cx.weak_entity();
            let dismiss_panel = move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.ui.panel = None;
                    cx.notify();
                });
            };
            let dialog = match panel {
                OverlayPanel::Browse => self.render_browse_panel(cx),
                OverlayPanel::Manage => self.render_manage_panel(window, cx),
                OverlayPanel::Screenshots => self.render_screenshots_panel(cx),
                OverlayPanel::Servers => self.render_servers_panel(cx),
                OverlayPanel::Nbt => self.render_nbt_panel(cx),
            };
            root = root.child(dialog.modal(true).on_dismiss(dismiss_panel));
        }

        // ------------------------------------------------------------
        // Status snackbar
        // ------------------------------------------------------------
        if let Some(status) = &self.status {
            let weak = cx.weak_entity();
            let message = status.text.clone();
            let is_error = status.error;
            let close = move |_window: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| {
                    this.status = None;
                    cx.notify();
                });
            };
            let mut snack = Snackbar::new(
                "qelvo-status",
                if is_error {
                    format!("{}：{message}", t::ERROR_PREFIX)
                } else {
                    message
                },
            )
            .open(true)
            .duration(SnackbarDuration::Short)
            .position(SnackbarPosition::Center)
            .close(t::CLOSE, {
                let weak = cx.weak_entity();
                move |_, window, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.status = None;
                        cx.notify();
                    });
                    let _ = (window, cx);
                }
            })
            .on_dismiss(close);
            if is_error {
                snack = snack.debug_name("qelvo-status-error");
            }
            root = root.child(snack);
        }

        let _ = window;
        root
    }

    fn render_browse_panel(&mut self, cx: &mut Context<Self>) -> MaterialDialog {
        let game_dir = self
            .selected_instance()
            .map(|i| self.instance_game_dir(i))
            .unwrap_or_else(|| self.paths.default_game_dir.clone());
        let entries: Vec<(&'static str, PathBuf)> = vec![
            (t::FOLDER_GAME, game_dir.clone()),
            (t::FOLDER_MODS, game_dir.join("mods")),
            (t::FOLDER_RESOURCEPACKS, game_dir.join("resourcepacks")),
            (t::FOLDER_SAVES, game_dir.join("saves")),
            (t::FOLDER_SCREENSHOTS, game_dir.join("screenshots")),
            (t::FOLDER_LOGS, game_dir.join("logs")),
            (t::FOLDER_VERSIONS, game_dir.join("versions")),
            (t::FOLDER_SHADERS, game_dir.join("shaderpacks")),
            (t::FOLDER_SCHEMATICS, game_dir.join("schematics")),
        ];
        let mut list = div().flex().flex_col().gap(rem(4.));
        for (label, path) in entries {
            let target = path.clone();
            list = list.child(
                MaterialButton::new(ElementId::Name(format!("browse-{label}").into()))
                    .variant(ButtonVariant::Text)
                    .icon(crate::app::symbol("folder_open"))
                    .child(format!("{label} · {}", path.display()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(e) = std::fs::create_dir_all(&target) {
                            this.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx);
                        } else {
                            this.open_path_task(target.clone(), cx);
                        }
                        this.ui.panel = None;
                        cx.notify();
                    })),
            );
        }
        MaterialDialog::new("qelvo-browse-panel")
            .headline(t::BROWSE_TITLE)
            .content(div().flex().flex_col().gap(rem(8.)).child(list))
            .action(
                MaterialButton::new("browse-close")
                    .variant(ButtonVariant::Text)
                    .child(t::CLOSE)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ui.panel = None;
                        cx.notify();
                    })),
            )
    }

    fn render_manage_panel(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> MaterialDialog {
        let has_instance = self.selected_instance().is_some();
        let instance_id = self
            .selected_instance()
            .map(|i| i.id.clone())
            .unwrap_or_default();
        let name = self
            .selected_instance()
            .map(|i| i.name.clone())
            .unwrap_or_default();
        let icon_field = text_field(
            "manage-icon-field",
            self.inputs.entity("inst_icon_path"),
            "实例图标图片路径（PNG/JPG）",
        );
        let mut button_grid = div().flex().flex_wrap().gap(rem(8.));
        let actions: Vec<(&'static str, &'static str)> = vec![
            ("gen_script", t::MANAGE_GEN_SCRIPT),
            ("rename", t::MANAGE_RENAME),
            ("copy", t::MANAGE_COPY),
            ("delete", t::MANAGE_DELETE),
            ("export", t::MANAGE_EXPORT_MODPACK),
            ("screenshots", t::MANAGE_SCREENSHOTS),
            ("servers", t::MANAGE_SERVERS),
            ("update_assets", t::MANAGE_UPDATE_ASSETS),
            ("clean_logs", t::MANAGE_CLEAN),
            ("nbt", t::NBT_TITLE),
        ];
        for (key, label) in actions {
            let action_instance_id = instance_id.clone();
            let action_name = name.clone();
            button_grid = button_grid.child(
                MaterialButton::new(ElementId::Name(format!("manage-panel-action-{key}").into()))
                    .variant(if key == "delete" {
                        ButtonVariant::Outlined
                    } else {
                        ButtonVariant::Tonal
                    })
                    .when(key == "delete", |b| b.tone(ButtonTone::Danger))
                    .disabled(!has_instance && !matches!(key, "nbt" | "screenshots" | "servers"))
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        match key {
                            "gen_script" => {
                                this.ui.panel = None;
                                this.generate_launch_script(cx);
                            }
                            "rename" => {
                                this.inputs
                                    .set("rename_name", action_name.clone(), window, cx);
                                this.modal = Some(Modal::RenameInstance {
                                    id: action_instance_id.clone(),
                                });
                                this.ui.panel = None;
                            }
                            "copy" => {
                                this.inputs.set(
                                    "rename_name",
                                    format!("{} 副本", action_name),
                                    window,
                                    cx,
                                );
                                this.modal = Some(Modal::CopyInstance {
                                    id: action_instance_id.clone(),
                                });
                                this.ui.panel = None;
                            }
                            "delete" => {
                                this.modal = Some(Modal::DeleteInstance {
                                    id: action_instance_id.clone(),
                                    name: action_name.clone(),
                                });
                                this.ui.panel = None;
                            }
                            "export" => {
                                this.modal = Some(Modal::ExportModpack {
                                    instance_id: action_instance_id.clone(),
                                });
                                this.ui.panel = None;
                            }
                            "screenshots" => this.ui.panel = Some(OverlayPanel::Screenshots),
                            "servers" => this.ui.panel = Some(OverlayPanel::Servers),
                            "update_assets" => {
                                this.ui.panel = None;
                                this.update_assets_task(cx);
                            }
                            "clean_logs" => {
                                this.ui.panel = None;
                                this.clean_logs_task(cx);
                            }
                            "nbt" => this.ui.panel = Some(OverlayPanel::Nbt),
                            _ => {}
                        }
                        cx.notify();
                    })),
            );
        }
        let set_icon = MaterialButton::new("manage-set-icon")
            .variant(ButtonVariant::Outlined)
            .disabled(!has_instance)
            .child(t::MANAGE_SET_ICON)
            .on_click(cx.listener({
                let instance_id = instance_id.clone();
                move |this, _, window, cx| {
                    this.set_instance_icon_from_input(&instance_id, window, cx);
                }
            }));
        MaterialDialog::new("qelvo-manage-panel")
            .headline(format!("{} - {name}", t::MANAGE_MANAGE))
            .content(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(12.))
                    .child(button_grid)
                    .child(ui::divider())
                    .child(set_icon)
                    .child(icon_field)
                    .child(ui::secondary("自定义启动命令只会执行你在此处明确填写的内容；整合包与主题包不会写入命令。")),
            )
            .action(
                MaterialButton::new("manage-panel-close")
                    .variant(ButtonVariant::Text)
                    .child(t::CLOSE)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ui.panel = None;
                        cx.notify();
                    })),
            )
    }

    fn render_screenshots_panel(&mut self, cx: &mut Context<Self>) -> MaterialDialog {
        let shots = self.screenshots.clone();
        let mut body = div().flex().flex_col().gap(rem(8.));
        if shots.is_empty() {
            body = body.child(ui::empty_state(
                "screenshots-empty-panel",
                t::SCREENSHOT_EMPTY,
            ));
        }
        for (index, shot) in shots.iter().enumerate() {
            let path = shot.path.clone();
            let path_bg = path.clone();
            let path_copy = path.clone();
            let path_del = path.clone();
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(8.))
                    .flex_wrap()
                    .p(rem(8.))
                    .rounded(RADIUS_CARD)
                    .bg(color(ColorRole::SURFACE_CONTAINER))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_size(rem(14.)).child(shot.name.clone()))
                            .child(ui::secondary(format!("{} · {}", shot.date, ui::format_bytes(shot.size)))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(rem(4.))
                            .flex_wrap()
                            .child(
                                MaterialButton::new(("shot-bg", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t::SCREENSHOT_SET_AS_BG)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.screenshot_background(&path_bg, cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("shot-copy", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t::SCREENSHOT_COPY)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.copy_screenshot_file(&path_copy, cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("shot-open", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t::OPEN)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_path_task(path.clone(), cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("shot-delete", index))
                                    .variant(ButtonVariant::Text)
                                    .tone(ButtonTone::Danger)
                                    .button_size(ButtonSize::Small)
                                    .child(t::DELETE)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.modal = Some(Modal::Confirm {
                                            title: t::SCREENSHOT_DELETE.to_string(),
                                            body: format!("确定删除截图 {}？文件会移入截图目录的 .qelvo-trash。", path_del.display()),
                                            confirm_label: t::DELETE.to_string(),
                                            danger: true,
                                            action: ConfirmAction::DeleteScreenshot { path: path_del.clone() },
                                        });
                                        this.ui.panel = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }
        MaterialDialog::new("qelvo-screenshots-panel")
            .headline(t::SCREENSHOT_TITLE)
            .content(body)
            .action(
                MaterialButton::new("screenshots-close")
                    .variant(ButtonVariant::Text)
                    .child(t::CLOSE)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ui.panel = None;
                        cx.notify();
                    })),
            )
    }

    fn render_servers_panel(&mut self, cx: &mut Context<Self>) -> MaterialDialog {
        let servers = self.servers.clone();
        let mut body = div().flex().flex_col().gap(rem(8.));
        if servers.is_empty() {
            body = body.child(ui::empty_state("servers-empty-panel", t::SERVER_EMPTY));
        }
        for (index, server) in servers.iter().enumerate() {
            let ip = server.ip.clone();
            let ip_copy = ip.clone();
            let ip_join = ip.clone();
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(8.))
                    .flex_wrap()
                    .p(rem(8.))
                    .rounded(RADIUS_CARD)
                    .bg(color(ColorRole::SURFACE_CONTAINER))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(160.))
                            .child(
                                div()
                                    .text_size(rem(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(server.name.clone()),
                            )
                            .child(ui::secondary(server.ip.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(rem(4.))
                            .flex_wrap()
                            .child(
                                MaterialButton::new(("server-copy-addr", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t::SERVER_COPY_ADDRESS)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            ip_copy.clone(),
                                        ));
                                        this.set_status(t::COPIED, false, cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("server-join", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t::SERVER_DIRECT_JOIN)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let address = ip_join.clone();
                                        this.launch_with_server(address, cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("server-edit", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t::SERVER_EDIT)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        let name = this
                                            .servers
                                            .get(index)
                                            .map(|s| s.name.clone())
                                            .unwrap_or_default();
                                        let addr = this
                                            .servers
                                            .get(index)
                                            .map(|s| s.ip.clone())
                                            .unwrap_or_default();
                                        this.inputs.set("server_name", name, window, cx);
                                        this.inputs.set("server_address", addr, window, cx);
                                        this.modal = Some(Modal::ServerEditor {
                                            index: Some(index),
                                            name: String::new(),
                                            address: String::new(),
                                        });
                                        this.ui.panel = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                MaterialButton::new(("server-delete", index))
                                    .variant(ButtonVariant::Text)
                                    .tone(ButtonTone::Danger)
                                    .button_size(ButtonSize::Small)
                                    .child(t::DELETE)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.modal = Some(Modal::Confirm {
                                            title: t::SERVER_DELETED.to_string(),
                                            body: format!(
                                                "确定删除服务器 {ip}？servers.dat 会先备份。"
                                            ),
                                            confirm_label: t::DELETE.to_string(),
                                            danger: true,
                                            action: ConfirmAction::DeleteServer { index },
                                        });
                                        this.ui.panel = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }
        let add = MaterialButton::new("server-add")
            .variant(ButtonVariant::Filled)
            .icon(crate::app::symbol("add"))
            .child(t::SERVER_ADD_EDIT)
            .on_click(cx.listener(|this, _, window, cx| {
                this.inputs.clear("server_name", window, cx);
                this.inputs.clear("server_address", window, cx);
                this.modal = Some(Modal::ServerEditor {
                    index: None,
                    name: String::new(),
                    address: String::new(),
                });
                this.ui.panel = None;
                cx.notify();
            }));
        MaterialDialog::new("qelvo-servers-panel")
            .headline(t::SERVER_TITLE)
            .content(div().flex().flex_col().gap(rem(10.)).child(body).child(add))
            .action(
                MaterialButton::new("servers-close")
                    .variant(ButtonVariant::Text)
                    .child(t::CLOSE)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ui.panel = None;
                        cx.notify();
                    })),
            )
    }

    fn render_nbt_panel(&mut self, cx: &mut Context<Self>) -> MaterialDialog {
        let path_field = text_field(
            "nbt-path-field",
            self.inputs.entity("nbt_path"),
            t::NBT_FILE_PH,
        );
        let tag_path_field = text_field(
            "nbt-tag-path-field",
            self.inputs.entity("nbt_tag_path"),
            t::NBT_PATH,
        );
        let tag_value_field = text_field(
            "nbt-tag-value-field",
            self.inputs.entity("nbt_tag_value"),
            t::NBT_VALUE,
        );
        let load = MaterialButton::new("nbt-load")
            .variant(ButtonVariant::Tonal)
            .child(t::NBT_LOAD)
            .on_click(cx.listener(|this, _, _, cx| {
                let path = this.inputs.text("nbt_path", cx);
                if path.trim().is_empty() {
                    this.ui.nbt_status = Some("请输入 NBT 文件路径".into());
                    this.set_status("请输入 NBT 文件路径", true, cx);
                    return;
                }
                let path = PathBuf::from(path.trim());
                this.pending_refreshes += 1;
                this.runtime.send(Command::LoadNbt { path });
                this.kick_poll(cx);
                this.set_status("正在读取 NBT 文件…", false, cx);
            }));
        let save = MaterialButton::new("nbt-save")
            .variant(ButtonVariant::Filled)
            .disabled(self.ui.nbt_loaded.is_none())
            .child(t::NBT_SAVE)
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_nbt_loaded(cx);
            }));
        let set_tag = MaterialButton::new("nbt-set-tag")
            .variant(ButtonVariant::Outlined)
            .disabled(self.ui.nbt_loaded.is_none())
            .child(t::NBT_SET)
            .on_click(cx.listener(|this, _, _, cx| {
                this.edit_nbt_tag(false, cx);
            }));
        let remove_tag = MaterialButton::new("nbt-remove-tag")
            .variant(ButtonVariant::Outlined)
            .tone(ButtonTone::Danger)
            .disabled(self.ui.nbt_loaded.is_none())
            .child(t::NBT_REMOVE)
            .on_click(cx.listener(|this, _, _, cx| {
                this.edit_nbt_tag(true, cx);
            }));
        let mut content = div()
            .flex()
            .flex_col()
            .gap(rem(10.))
            .child(path_field)
            .child(div().flex().gap(rem(8.)).child(load).child(save));
        if let Some(status) = &self.ui.nbt_status {
            content = content.child(ui::secondary(status.clone()));
        }
        content = content.child(tag_path_field).child(tag_value_field);
        content = content.child(div().flex().gap(rem(8.)).child(set_tag).child(remove_tag));
        if let Some((_, tag)) = &self.ui.nbt_loaded {
            let tree = format_nbt_tree(tag, 0);
            content = content.child(
                div()
                    .id("nbt-tree-scroll")
                    .p(rem(8.))
                    .max_h(px(240.))
                    .overflow_y_scroll()
                    .rounded(RADIUS_CARD)
                    .bg(color(ColorRole::SURFACE_CONTAINER_HIGHEST))
                    .font_family("Noto Sans Mono CJK SC")
                    .text_size(rem(12.))
                    .child(tree),
            );
        } else {
            content = content.child(ui::empty_state("nbt-empty", t::NBT_EMPTY));
        }
        MaterialDialog::new("qelvo-nbt-panel")
            .size(DialogSize::Large)
            .headline(t::NBT_TITLE)
            .content(content)
            .action(
                MaterialButton::new("nbt-close")
                    .variant(ButtonVariant::Text)
                    .child(t::CLOSE)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ui.panel = None;
                        cx.notify();
                    })),
            )
    }

    fn trim_logs(&mut self) {
        let max = self.logs.max_lines.max(100);
        if self.logs.lines.len() > max {
            let excess = self.logs.lines.len() - max;
            self.logs.lines.drain(0..excess);
        }
    }

    fn export_log_task(
        &mut self,
        target: PathBuf,
        text: String,
        tag: &'static str,
        cx: &mut Context<Self>,
    ) {
        let id = target.to_string_lossy().into_owned();
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: tag.into(),
            task: Box::new(move || {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let safe = qelvo_core::logs::redact_patterns(&text);
                qelvo_core::hash::atomic_write(&target, safe.as_bytes())?;
                Ok(target.to_string_lossy().into_owned())
            }),
        });
        self.kick_poll(cx);
        self.ui.selected_log_export = Some(id);
        cx.notify();
    }

    fn export_crash_task(&mut self, target: PathBuf, text: String, cx: &mut Context<Self>) {
        let crash = self.logs.crash.clone();
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "export_crash".into(),
            task: Box::new(move || {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out = String::new();
                if let Some(report) = crash {
                    out.push_str(&format!("原因：{}\n", report.cause.title()));
                    out.push_str(&format!("说明：{}\n", report.cause.explanation()));
                    out.push_str(&format!("解决办法：{}\n", report.cause.solution()));
                    if !report.matched_line.is_empty() {
                        out.push_str(&format!("匹配行：{}\n", report.matched_line));
                    }
                    out.push_str("\n摘录：\n");
                    out.push_str(&report.excerpt.join("\n"));
                }
                out.push_str("\n\n完整日志（已打码）：\n");
                out.push_str(&text);
                let safe = qelvo_core::logs::redact_patterns(&out);
                qelvo_core::hash::atomic_write(&target, safe.as_bytes())?;
                Ok(target.to_string_lossy().into_owned())
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn export_thread_stack(&mut self, target: PathBuf, cx: &mut Context<Self>) {
        let pid = self.logs.game_pid;
        let lines = self.logs.lines.join("\n");
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "export_logs".into(),
            task: Box::new(move || {
                let Some(pid) = pid else {
                    anyhow::bail!("游戏未在运行，无法导出线程栈");
                };
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let output = if cfg!(target_os = "windows") {
                    std::process::Command::new("jcmd")
                        .args([&pid.to_string(), "Thread.print"])
                        .output()
                } else {
                    std::process::Command::new("jstack").arg(pid.to_string()).output()
                };
                let dump = match output {
                    Ok(out) if out.status.success() => {
                        String::from_utf8_lossy(&out.stdout).into_owned()
                    }
                    Ok(out) => format!(
                        "无法获取线程栈（退出码 {:?}）：{}\n请确认 JDK 的 jstack/jcmd 在 PATH 中。\n\n{}",
                        out.status.code(),
                        String::from_utf8_lossy(&out.stderr),
                        qelvo_core::logs::redact_patterns(&lines)
                    ),
                    Err(e) => format!(
                        "无法运行 jstack/jcmd：{e}\n请安装 JDK 或将其加入 PATH。\n\n{}",
                        qelvo_core::logs::redact_patterns(&lines)
                    ),
                };
                let safe = qelvo_core::logs::redact_patterns(&dump);
                qelvo_core::hash::atomic_write(&target, safe.as_bytes())?;
                Ok(target.to_string_lossy().into_owned())
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn save_nbt_loaded(&mut self, cx: &mut Context<Self>) {
        let Some((path, tag)) = self.ui.nbt_loaded.clone() else {
            return;
        };
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "nbt_save".into(),
            task: Box::new(move || {
                let compression = detect_compression(&path);
                if let Some(parent) = path.parent() {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    let backup = parent.join(format!(
                        "{name}.qelvo-backup-{}",
                        qelvo_core::instances::now_millis()
                    ));
                    std::fs::copy(&path, &backup)?;
                }
                qelvo_core::nbt::write_nbt_file(&path, &tag, compression)?;
                Ok(format!("NBT 已保存（已先备份）：{}", path.display()))
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    fn edit_nbt_tag(&mut self, remove: bool, cx: &mut Context<Self>) {
        let Some((path, tag)) = self.ui.nbt_loaded.clone() else {
            return;
        };
        let tag_path = self.inputs.text("nbt_tag_path", cx);
        let value_text = self.inputs.text("nbt_tag_value", cx);
        let mut updated = tag;
        let result = if remove {
            if qelvo_core::nbt::remove_path(&mut updated, &tag_path) {
                Ok(())
            } else {
                Err(anyhow::anyhow!("找不到标签路径 {tag_path}"))
            }
        } else {
            let value = parse_tag_value(&value_text);
            qelvo_core::nbt::set_path(&mut updated, &tag_path, value)
        };
        match result {
            Ok(()) => {
                self.ui.nbt_loaded = Some((path.clone(), updated.clone()));
                self.ui.nbt_status =
                    Some(format!("标签已更新：{tag_path}（点击“保存修改”写入文件）"));
                self.save_nbt_loaded(cx);
            }
            Err(e) => {
                self.ui.nbt_status = Some(format!("{}：{e}", t::ERROR_PREFIX));
                self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx);
            }
        }
        cx.notify();
    }
}

fn detect_compression(path: &Path) -> qelvo_core::nbt::CompressionKind {
    match std::fs::read(path) {
        Ok(bytes) if bytes.starts_with(&[0x1f, 0x8b]) => qelvo_core::nbt::CompressionKind::Gzip,
        Ok(bytes) if bytes.first().is_some_and(|b| *b == 0x78) => {
            qelvo_core::nbt::CompressionKind::Zlib
        }
        _ => qelvo_core::nbt::CompressionKind::None,
    }
}

fn parse_tag_value(text: &str) -> qelvo_core::nbt::Tag {
    if let Ok(v) = text.parse::<i32>() {
        qelvo_core::nbt::Tag::Int(v)
    } else if let Ok(v) = text.parse::<i64>() {
        qelvo_core::nbt::Tag::Long(v)
    } else if let Ok(v) = text.parse::<f64>() {
        qelvo_core::nbt::Tag::Double(v)
    } else if text == "true" || text == "false" {
        qelvo_core::nbt::Tag::Byte((text == "true") as i8)
    } else {
        qelvo_core::nbt::Tag::String(text.to_string())
    }
}

fn format_nbt_tree(tag: &qelvo_core::nbt::Tag, depth: usize) -> String {
    use qelvo_core::nbt::Tag;
    let indent = "  ".repeat(depth);
    match tag {
        Tag::Compound(map) => {
            let mut out = String::from("{\n");
            for (key, value) in map {
                out.push_str(&format!(
                    "{indent}  {key}: {}",
                    format_nbt_tree(value, depth + 1)
                ));
                out.push('\n');
            }
            out.push_str(&format!("{indent}}}"));
            out
        }
        Tag::List { items, .. } => {
            let mut out = String::from("[\n");
            for item in items.iter().take(100) {
                out.push_str(&format!("{indent}  {}\n", format_nbt_tree(item, depth + 1)));
            }
            if items.len() > 100 {
                out.push_str(&format!("{indent}  …（共 {} 项）\n", items.len()));
            }
            out.push_str(&format!("{indent}]"));
            out
        }
        Tag::String(s) => format!("{s:?}"),
        other => format!("{other:?}"),
    }
}

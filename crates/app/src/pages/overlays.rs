//! Overlays: modal dialogs, login device-code dialog, download jobs panel,
//! game log window, side panels (browse/manage/screenshots/servers/NBT) and
//! status snackbar.

use super::settings::{format_seed, parse_seed, seed_invalid_hint};
use crate::app::{
    AccountsAddMode, AppView, ColorPickerDrag, ConfirmAction, Modal, OverlayPanel,
    PackFormatChoice, symbol,
};
use crate::color_picker::{
    PRESET_COLORS, hsv_to_seed, paint_hue_bar, paint_hue_handle, paint_sv_handle, paint_sv_square,
    rgb_to_hsv,
};
use crate::components::{SegmentTile, segmented_group};
use crate::pages::{BrowseRequest, browse_button_for, text_field};
use crate::runtime::Command;
use crate::state::{DownloadJob, JobState};
use crate::t;
use crate::theme::{BODY_LARGE, BODY_SMALL, LABEL_MEDIUM, SP4, SP8, SP12, SP16};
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
    Ok(t!("overlays.opened", path = (path)))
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
                        self.set_status(t!("overlays.instance_deleted"), false, cx);
                    }
                    Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
                }
            }
            ConfirmAction::DeleteFolder { id } => self.remove_folder_confirmed(&id, cx),
            ConfirmAction::DeleteContent { path } => {
                let item = self.content_items.iter().find(|i| i.path == path).cloned();
                if let Some(item) = item {
                    match content::delete_content_recoverable(&item) {
                        Ok(_) => {
                            self.refresh_content_items();
                            self.set_status(
                                t!("overlays.file_moved_to_trash_directory_s"),
                                false,
                                cx,
                            );
                        }
                        Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
                            self.set_status(t!("overlays.world_moved_to_trash"), false, cx);
                        }
                        Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
                    .unwrap_or_else(|| {
                        Err(std::io::Error::other(t!("overlays.no_parent_directory")))
                    });
                match result {
                    Ok(_) => {
                        self.refresh_instance_data(cx);
                        self.set_status(t!("overlays.screenshot_moved_to_trash"), false, cx);
                    }
                    Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
                }
            }
            ConfirmAction::DeleteServer { index } => {
                let Some(path) = self.servers_dat_path() else {
                    return;
                };
                match content::delete_server(&path, index) {
                    Ok(()) => {
                        self.servers = content::read_servers(&path).unwrap_or_default();
                        self.set_status(t!("status.server_deleted"), false, cx);
                    }
                    Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
                    self.set_status(t!("overlays.backup_deleted"), false, cx);
                }
                Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
                        self.set_status(t!("status.world_restored"), false, cx);
                    }
                    Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
                        self.set_status(t!("overlays.data_pack_moved_to_trash"), false, cx);
                    }
                    Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
                        self.set_status(t!("overlays.schematic_moved_to_trash"), false, cx);
                    }
                    Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
                }
            }
            ConfirmAction::DisableJava { path } => self.disable_java_confirmed(&path, cx),
            ConfirmAction::UninstallJava { path } => self.uninstall_java_confirmed(&path, cx),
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
                self.set_status(t!("overlays.instance_renamed"), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
                self.set_status(t!("overlays.instance_copied"), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
            self.set_status(t!("overlays.enter_an_export_zip_path"), true, cx);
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
                title: t!("overlays.export_modpack", arg0 = (instance.name)),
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
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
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
                self.set_status(t!("status.server_saved"), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
                    t!(
                        "common.label_value",
                        label = (t!("status.world_backup_created")),
                        value = (backup.display())
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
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
            self.set_status(t!("overlays.schematic_not_found"), true, cx);
            return;
        };
        match content::move_schematic(&entry, &root, target.trim()) {
            Ok(dest) => {
                self.inputs.clear("schem_move_target", window, cx);
                self.modal = None;
                self.refresh_instance_data(cx);
                self.set_status(t!("overlays.moved_to", arg0 = (dest.display())), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn servers_dat_path(&self) -> Option<PathBuf> {
        self.selected_instance()
            .map(|i| self.instance_game_dir(i).join("servers.dat"))
    }

    pub fn screenshot_background(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !path.is_file() {
            self.set_status(t!("overlays.screenshot_file_does_not_exist"), true, cx);
            return;
        }
        self.settings.appearance.background = BackgroundSetting::Image(path.to_path_buf());
        self.save_settings_silent(cx);
        self.applied_theme_key = None;
        self.set_status(t!("status.background_set"), false, cx);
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
            Ok(dest) => self.set_status(
                t!(
                    "common.label_value",
                    label = (t!("status.copied")),
                    value = (dest.display())
                ),
                false,
                cx,
            ),
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    fn pick_color_preset(&mut self, seed: u32, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Modal::ColorPicker { h, s, v }) = self.modal.as_mut() {
            let (nh, ns, nv) = rgb_to_hsv(seed);
            *h = nh;
            *s = ns;
            *v = nv;
        } else {
            return;
        }
        self.inputs
            .set("color_picker_hex", format_seed(seed), window, cx);
        cx.notify();
    }

    fn color_picker_pointer(
        &mut self,
        region: ColorPickerDrag,
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let width = f32::from(bounds.size.width).max(1.0);
        let height = f32::from(bounds.size.height).max(1.0);
        let fx = ((f32::from(position.x) - f32::from(bounds.origin.x)) / width).clamp(0.0, 1.0);
        let fy = ((f32::from(position.y) - f32::from(bounds.origin.y)) / height).clamp(0.0, 1.0);
        let new_seed = match self.modal.as_mut() {
            Some(Modal::ColorPicker { h, s, v }) => {
                match region {
                    ColorPickerDrag::Sv => {
                        *s = fx;
                        *v = 1.0 - fy;
                    }
                    ColorPickerDrag::Hue => {
                        *h = fx;
                    }
                }
                hsv_to_seed(*h, *s, *v)
            }
            _ => return,
        };
        let hex = format_seed(new_seed);
        if self.inputs.text("color_picker_hex", cx) != hex {
            self.inputs.set("color_picker_hex", hex, window, cx);
        }
        cx.notify();
    }

    pub(super) fn on_color_picker_input_changed(&mut self, cx: &mut Context<Self>) {
        let raw = self.inputs.text("color_picker_hex", cx);
        let Some(seed) = parse_seed(&raw) else {
            return;
        };
        let (h, s, v) = rgb_to_hsv(seed);
        if let Some(Modal::ColorPicker {
            h: modal_h,
            s: modal_s,
            v: modal_v,
        }) = self.modal.as_mut()
        {
            *modal_h = h;
            *modal_s = s;
            *modal_v = v;
            cx.notify();
        }
    }

    pub(super) fn on_color_picker_input_committed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(self.modal, Some(Modal::ColorPicker { .. })) {
            return;
        }
        let raw = self.inputs.text("color_picker_hex", cx);
        let Some(seed) = parse_seed(&raw) else {
            self.set_status(seed_invalid_hint(), true, cx);
            return;
        };
        let (h, s, v) = rgb_to_hsv(seed);
        self.modal = Some(Modal::ColorPicker { h, s, v });
        let normalized = format_seed(seed);
        if raw.trim() != normalized {
            self.inputs.set("color_picker_hex", normalized, window, cx);
        }
        cx.notify();
    }

    pub(super) fn apply_color_picker(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.modal, Some(Modal::ColorPicker { .. })) {
            return;
        }
        let raw = self.inputs.text("color_picker_hex", cx);
        let Some(seed) = parse_seed(&raw) else {
            self.set_status(seed_invalid_hint(), true, cx);
            return;
        };
        self.apply_seed_value(seed, cx);
        self.ui.color_picker_drag = None;
        self.modal = None;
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
                    this.ui.color_picker_drag = None;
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
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(confirm.on_click(cx.listener(move |this, _, window, cx| {
                            this.confirm_action(action_ok.clone(), window, cx);
                        })))
                        .width(440.)
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::DeleteInstance { id, name } => {
                    MaterialDialog::new("qelvo-delete-instance-dialog")
                        .headline(t!("overlays.delete_instance", name = (name)))
                        .supporting_text(t!("overlays.choose_whether_to_delete_only_the"))
                        .action(
                            MaterialButton::new("delete-inst-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("delete-inst-record")
                                .variant(ButtonVariant::Outlined)
                                .tone(ButtonTone::Danger)
                                .child(t!("manage.confirm_delete_instance"))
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
                                .child(t!("manage.confirm_delete_instance_files"))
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
                        t!("common.rename_new_name"),
                    );
                    MaterialDialog::new("qelvo-rename-dialog")
                        .headline(format!(
                            "{} - {}",
                            t!("manage.rename"),
                            t!("common.rename_new_name")
                        ))
                        .content(field)
                        .action(
                            MaterialButton::new("rename-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("rename-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t!("manage.rename"))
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
                        t!("instances.new_name_ph"),
                    );
                    MaterialDialog::new("qelvo-copy-dialog")
                        .headline(t!("manage.copy"))
                        .supporting_text(t!("overlays.duplicate_the_instance_record_if_version"))
                        .content(field)
                        .action(
                            MaterialButton::new("copy-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("copy-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t!("manage.copy"))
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
                        t!("instances.folder_name"),
                    );
                    let path_field = text_field(
                        "add-folder-path",
                        self.inputs.entity("folder_path"),
                        t!("instances.folder_path"),
                    );
                    MaterialDialog::new("qelvo-add-folder-dialog")
                        .headline(t!("instances.add_folder"))
                        .content(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(12.))
                                .child(name_field)
                                .child(
                                    div()
                                        .flex()
                                        .items_end()
                                        .gap(rem(8.))
                                        .w_full()
                                        .child(div().flex_1().min_w(px(180.)).child(path_field))
                                        .child(browse_button_for(
                                            "add-folder-browse",
                                            "folder_path",
                                            BrowseRequest::folder(),
                                            cx,
                                        )),
                                ),
                        )
                        .action(
                            MaterialButton::new("add-folder-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("add-folder-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t!("common.add"))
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
                        t!("settings.export_theme_pack_ph"),
                    );
                    MaterialDialog::new("qelvo-export-dialog")
                        .headline(t!("manage.export_modpack"))
                        .supporting_text(t!("overlays.export_the_current_instance_s_mods"))
                        .content(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(12.))
                                .child(
                                    div()
                                        .text_size(rem(13.))
                                        .child(t!("manage.export_modpack_format")),
                                )
                                .child(chips)
                                .child(
                                    div()
                                        .flex()
                                        .items_end()
                                        .gap(rem(8.))
                                        .w_full()
                                        .child(div().flex_1().min_w(px(180.)).child(path_field))
                                        .child(browse_button_for(
                                            "export-modpack-browse",
                                            "export_path",
                                            BrowseRequest::save().filter(
                                                t!("common.browse_filter_modpack"),
                                                &["zip", "mrpack"],
                                            ),
                                            cx,
                                        )),
                                ),
                        )
                        .action(
                            MaterialButton::new("export-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("export-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t!("manage.export_modpack"))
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
                        t!("manage.update_modpack_path"),
                    );
                    let mut content = div().flex().flex_col().gap(rem(10.)).child(
                        div()
                            .flex()
                            .items_end()
                            .gap(rem(8.))
                            .w_full()
                            .child(div().flex_1().min_w(px(180.)).child(path_field))
                            .child(browse_button_for(
                                "update-modpack-browse",
                                "update_path",
                                BrowseRequest::file()
                                    .filter(t!("common.browse_filter_modpack"), &["zip", "mrpack"]),
                                cx,
                            )),
                    );
                    if !info_line.is_empty() {
                        content = content.child(ui::secondary(info_line));
                    }
                    let inspect = MaterialButton::new("update-modpack-inspect")
                        .variant(ButtonVariant::Outlined)
                        .child(t!("overlays.check_modpack"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.inspect_modpack_from_input(window, cx);
                        }));
                    let apply = MaterialButton::new("update-modpack-apply")
                        .variant(ButtonVariant::Filled)
                        .disabled(!has_archive)
                        .child(t!("manage.update_modpack"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.apply_modpack_update(&instance_id, window, cx);
                        }));
                    content = content.child(div().flex().gap(rem(8.)).child(inspect).child(apply));
                    MaterialDialog::new("qelvo-update-modpack-dialog")
                        .headline(t!("manage.update_modpack"))
                        .supporting_text(t!("overlays.select_a_local_modpack_or_https"))
                        .content(content)
                        .action(
                            MaterialButton::new("update-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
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
                        t!("servers.name"),
                    );
                    let address_field = text_field(
                        "server-address-field",
                        self.inputs.entity("server_address"),
                        t!("servers.address"),
                    );
                    MaterialDialog::new("qelvo-server-dialog")
                        .headline(if index.is_some() {
                            t!("overlays.edit_server")
                        } else {
                            t!("servers.add_edit")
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
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("server-save")
                                .variant(ButtonVariant::Filled)
                                .child(t!("common.save"))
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
                        t!("overlays.backup_name_optional"),
                    );
                    MaterialDialog::new("qelvo-world-backup-dialog")
                        .headline(t!("manage.worlds_backup"))
                        .supporting_text(t!("overlays.pack_the_world_as_a_zip"))
                        .content(name_field)
                        .action(
                            MaterialButton::new("world-backup-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("world-backup-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t!("manage.worlds_backup"))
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
                            t!("manage.root_directory").to_string()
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
                        t!("overlays.target_subfolder_leave_empty_for_root"),
                    );
                    MaterialDialog::new("qelvo-schematic-move-dialog")
                        .headline(t!("manage.schematics_move"))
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
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("schem-move-ok")
                                .variant(ButtonVariant::Filled)
                                .child(t!("manage.schematics_move"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.move_schematic_now(&path, window, cx);
                                })),
                        )
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::JavaAdd => {
                    let field = div()
                        .flex()
                        .items_end()
                        .gap(rem(8.))
                        .w_full()
                        .child(div().flex_1().min_w(px(200.)).child(text_field(
                            "settings-java-add-field",
                            self.inputs.entity("settings_java_add"),
                            t!("settings.java_add_field_label"),
                        )))
                        .child(browse_button_for(
                            "settings-java-add-browse",
                            "settings_java_add",
                            BrowseRequest::file().title(t!("settings.java_add")),
                            cx,
                        ));
                    MaterialDialog::new("qelvo-java-add-dialog")
                        .headline(t!("settings.java_add"))
                        .supporting_text(t!("settings.java_add_support"))
                        .content(div().w_full().px(rem(24.)).child(field))
                        .action(
                            MaterialButton::new("settings-java-add-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("settings-java-add-confirm")
                                .variant(ButtonVariant::Filled)
                                .icon(symbol("add"))
                                .child(t!("common.add"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_java_path(window, cx);
                                })),
                        )
                        .width(520.)
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::JavaDownload => {
                    let (recommended, major_source) = self.recommended_java_major();
                    let installed = self.managed_java_majors();
                    let majors = self.java_download_majors(recommended);
                    let selected = self.ui.java_download_selected.clone();
                    let mut tiles = Vec::new();
                    for major in majors {
                        let is_installed = installed.contains(&major);
                        let label = t!("settings.java_version_label", major = (major));
                        let checkbox = MaterialCheckbox::new(("java-download-major", major), label)
                            .show_label(true)
                            .checked(is_installed || selected.contains(&major))
                            .disabled(is_installed)
                            .on_change(cx.listener(move |this, state: &CheckboxState, _, cx| {
                                this.ui.java_download_selected.retain(|m| *m != major);
                                if *state == CheckboxState::Checked {
                                    this.ui.java_download_selected.push(major);
                                    this.ui.java_download_selected.sort_unstable();
                                }
                                cx.notify();
                            }));
                        let mut row = div()
                            .flex()
                            .items_center()
                            .gap(rem(8.))
                            .w_full()
                            .min_w_0()
                            .child(div().flex_1().min_w_0().child(checkbox));
                        if is_installed {
                            row = row.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(8.))
                                    .py(px(2.))
                                    .rounded(px(6.))
                                    .bg(color(ColorRole::SURFACE_CONTAINER_HIGH))
                                    .child(ui::styled(
                                        LABEL_MEDIUM,
                                        ColorRole::ON_SURFACE_VARIANT,
                                        t!("settings.java_download_installed"),
                                    )),
                            );
                        }
                        tiles.push(SegmentTile::new(("java-download-row", major), row));
                    }
                    let content = div()
                        .flex()
                        .flex_col()
                        .gap(rem(12.))
                        .w_full()
                        .px(rem(24.))
                        .child(ui::secondary(t!(
                            "settings.recommended_java_source_downloads_come_from",
                            major = (recommended),
                            major_source = (major_source)
                        )))
                        .child(segmented_group(tiles))
                        .child(ui::secondary(t!(
                            "settings.downloaded_runtimes_are_stored_in_the"
                        )));
                    let can_download = self
                        .ui
                        .java_download_selected
                        .iter()
                        .any(|major| !installed.contains(major));
                    MaterialDialog::new("qelvo-java-download-dialog")
                        .headline(t!("settings.java_download"))
                        .supporting_text(t!("settings.java_download_prompt"))
                        .content(content)
                        .action(
                            MaterialButton::new("settings-java-download-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("settings-java-download-confirm")
                                .variant(ButtonVariant::Filled)
                                .icon(symbol("download"))
                                .disabled(!can_download)
                                .child(t!("settings.java_download"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let selected = this.ui.java_download_selected.clone();
                                    this.download_java_runtimes(selected, cx);
                                })),
                        )
                        .width(520.)
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::JavaDisabled => {
                    let disabled: Vec<qelvo_core::java::JavaInstallation> = self
                        .settings
                        .java_installations
                        .iter()
                        .filter(|java| java.disabled)
                        .cloned()
                        .collect();
                    let mut tiles = Vec::new();
                    for (index, java) in disabled.iter().enumerate() {
                        let path = java.path.clone();
                        let exists = path.exists();
                        let reveal_path = path.clone();
                        let reveal_tip = t!("settings.java_reveal_in_file_manager");
                        let reveal_button = IconButton::new(
                            ("java-disabled-reveal", index),
                            symbol("folder_open"),
                            reveal_tip.clone(),
                        )
                        .disabled(!exists)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.reveal_java(&reveal_path, cx)),
                        );
                        let reveal =
                            MaterialTooltip::plain(("java-disabled-reveal-tip", index), reveal_tip)
                                .trigger(reveal_button);
                        let action = if exists {
                            let restore_path = path.clone();
                            let tip = t!("settings.java_restore_tooltip");
                            let button = IconButton::new(
                                ("java-disabled-restore", index),
                                symbol("undo"),
                                tip.clone(),
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| this.restore_disabled_java(&restore_path, cx),
                            ));
                            MaterialTooltip::plain(("java-disabled-restore-tip", index), tip)
                                .trigger(button)
                                .into_any_element()
                        } else {
                            let remove_path = path.clone();
                            let tip = t!("settings.java_remove_disabled_tooltip");
                            let button = IconButton::new(
                                ("java-disabled-remove", index),
                                symbol("delete"),
                                tip.clone(),
                            )
                            .tone(ButtonTone::Danger)
                            .on_click(cx.listener(
                                move |this, _, _, cx| this.remove_disabled_java(&remove_path, cx),
                            ));
                            MaterialTooltip::plain(("java-disabled-remove-tip", index), tip)
                                .trigger(button)
                                .into_any_element()
                        };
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
                            .bg(color(if exists {
                                ColorRole::SECONDARY_CONTAINER
                            } else {
                                ColorRole::SURFACE_CONTAINER_HIGHEST
                            }))
                            .text_size(rem(16.))
                            .line_height(rem(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color(if exists {
                                ColorRole::ON_SECONDARY_CONTAINER
                            } else {
                                ColorRole::ON_SURFACE_VARIANT
                            }))
                            .child(major);
                        let vendor = if java.vendor.trim().is_empty() {
                            t!("core.java.unknown_vendor")
                        } else {
                            java.vendor.clone()
                        };
                        let kind = if java.is_jdk { "JDK" } else { "JRE" };
                        let title = format!("{vendor} {kind} {}", java.version_string);
                        let row = div()
                            .flex()
                            .items_center()
                            .gap(rem(SP12))
                            .w_full()
                            .min_w_0()
                            .px(px(SP16))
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
                                            .child(ui::styled(
                                                BODY_LARGE,
                                                if exists {
                                                    ColorRole::ON_SURFACE
                                                } else {
                                                    ColorRole::ON_SURFACE_VARIANT
                                                },
                                                title,
                                            )),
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
                                                path.display().to_string(),
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(rem(4.))
                                    .child(reveal)
                                    .child(action),
                            );
                        tiles.push(SegmentTile::new(("java-disabled-row", index), row).flush());
                    }
                    let content = if tiles.is_empty() {
                        ui::secondary(t!("settings.java_disabled_empty"))
                    } else {
                        segmented_group(tiles)
                    };
                    MaterialDialog::new("qelvo-java-disabled-dialog")
                        .headline(t!("settings.java_disabled_management"))
                        .supporting_text(t!("settings.java_disabled_supporting"))
                        .content(div().w_full().px(rem(24.)).child(content))
                        .action(
                            MaterialButton::new("java-disabled-close")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.close"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    this.ui.color_picker_drag = None;
                                    cx.notify();
                                })),
                        )
                        .width(520.)
                        .modal(true)
                        .on_dismiss(dismiss)
                }
                Modal::ColorPicker { h, s, v } => {
                    let seed = hsv_to_seed(h, s, v);
                    let weak = cx.weak_entity();

                    let sv_weak = weak.clone();
                    let sv_canvas = canvas(
                        |bounds, _, _| bounds,
                        move |bounds, _, window, _| {
                            paint_sv_square(bounds, h, window);
                            paint_sv_handle(bounds, s, v, seed, window);
                            let weak = sv_weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseDownEvent, phase, window, cx| {
                                    if !phase.bubble()
                                        || event.button != MouseButton::Left
                                        || !bounds.contains(&event.position)
                                    {
                                        return;
                                    }
                                    let _ = weak.update(cx, |this, cx| {
                                        if !matches!(this.modal, Some(Modal::ColorPicker { .. })) {
                                            return;
                                        }
                                        this.ui.color_picker_drag = Some(ColorPickerDrag::Sv);
                                        this.color_picker_pointer(
                                            ColorPickerDrag::Sv,
                                            event.position,
                                            bounds,
                                            window,
                                            cx,
                                        );
                                    });
                                    window.refresh();
                                },
                            );
                            let weak = sv_weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if !phase.bubble() || !event.dragging() {
                                        return;
                                    }
                                    let _ = weak.update(cx, |this, cx| {
                                        if this.ui.color_picker_drag != Some(ColorPickerDrag::Sv) {
                                            return;
                                        }
                                        this.color_picker_pointer(
                                            ColorPickerDrag::Sv,
                                            event.position,
                                            bounds,
                                            window,
                                            cx,
                                        );
                                    });
                                    window.refresh();
                                },
                            );
                            let weak = sv_weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, _window, cx| {
                                    if !phase.bubble() || event.button != MouseButton::Left {
                                        return;
                                    }
                                    let _ = weak.update(cx, |this, cx| {
                                        if this.ui.color_picker_drag == Some(ColorPickerDrag::Sv) {
                                            this.ui.color_picker_drag = None;
                                            cx.notify();
                                        }
                                    });
                                },
                            );
                        },
                    )
                    .w_full()
                    .h(px(168.));

                    let hue_weak = weak.clone();
                    let hue_canvas = canvas(
                        |bounds, _, _| bounds,
                        move |bounds, _, window, _| {
                            let bar_height = 16.0;
                            let bar = Bounds::new(
                                point(bounds.origin.x, bounds.center().y - px(bar_height / 2.0)),
                                size(bounds.size.width, px(bar_height)),
                            );
                            paint_hue_bar(bar, window);
                            paint_hue_handle(bar, h, window);
                            let weak = hue_weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseDownEvent, phase, window, cx| {
                                    if !phase.bubble()
                                        || event.button != MouseButton::Left
                                        || !bounds.contains(&event.position)
                                    {
                                        return;
                                    }
                                    let _ = weak.update(cx, |this, cx| {
                                        if !matches!(this.modal, Some(Modal::ColorPicker { .. })) {
                                            return;
                                        }
                                        this.ui.color_picker_drag = Some(ColorPickerDrag::Hue);
                                        this.color_picker_pointer(
                                            ColorPickerDrag::Hue,
                                            event.position,
                                            bounds,
                                            window,
                                            cx,
                                        );
                                    });
                                    window.refresh();
                                },
                            );
                            let weak = hue_weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if !phase.bubble() || !event.dragging() {
                                        return;
                                    }
                                    let _ = weak.update(cx, |this, cx| {
                                        if this.ui.color_picker_drag != Some(ColorPickerDrag::Hue) {
                                            return;
                                        }
                                        this.color_picker_pointer(
                                            ColorPickerDrag::Hue,
                                            event.position,
                                            bounds,
                                            window,
                                            cx,
                                        );
                                    });
                                    window.refresh();
                                },
                            );
                            let weak = hue_weak.clone();
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, _window, cx| {
                                    if !phase.bubble() || event.button != MouseButton::Left {
                                        return;
                                    }
                                    let _ = weak.update(cx, |this, cx| {
                                        if this.ui.color_picker_drag == Some(ColorPickerDrag::Hue) {
                                            this.ui.color_picker_drag = None;
                                            cx.notify();
                                        }
                                    });
                                },
                            );
                        },
                    )
                    .w_full()
                    .h(px(32.));

                    let mut preset_rows = Vec::new();
                    for chunk in PRESET_COLORS.chunks(6) {
                        let mut row = div().flex().gap(rem(SP12)).w_full();
                        for &preset in chunk {
                            let selected = preset == seed;
                            let mut swatch = div()
                                .id(ElementId::Name(
                                    format!("color-picker-preset-{preset}").into(),
                                ))
                                .size(px(44.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .cursor_pointer()
                                .bg(if selected {
                                    color(ColorRole::PRIMARY)
                                } else {
                                    color(ColorRole::PRIMARY).opacity(0.0)
                                })
                                .child(div().size(px(32.)).rounded_full().bg(rgb(preset)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.pick_color_preset(preset, window, cx);
                                }));
                            if !selected {
                                swatch = swatch.hover(|style| {
                                    style.bg(color(ColorRole::SURFACE_CONTAINER_HIGHEST))
                                });
                            }
                            row = row.child(swatch);
                        }
                        preset_rows.push(row);
                    }

                    let content = div()
                        .flex()
                        .flex_col()
                        .gap(rem(SP12))
                        .w_full()
                        .px(rem(24.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(rem(SP16))
                                .w_full()
                                .child(
                                    div()
                                        .size(px(48.))
                                        .flex_shrink_0()
                                        .rounded(px(14.))
                                        .bg(rgb(seed)),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(rem(SP4))
                                        .flex_1()
                                        .min_w_0()
                                        .child(ui::styled(
                                            LABEL_MEDIUM,
                                            ColorRole::ON_SURFACE_VARIANT,
                                            t!("settings.color_picker_hex"),
                                        ))
                                        .child(text_field(
                                            "color-picker-hex-field",
                                            self.inputs.entity("color_picker_hex"),
                                            t!("settings.theme_seed_ph"),
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(SP4))
                                .w_full()
                                .child(ui::secondary(t!("settings.color_picker_saturation_value")))
                                .child(div().p(px(12.)).flex().w_full().child(sv_canvas)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(SP4))
                                .w_full()
                                .child(ui::secondary(t!("settings.color_picker_hue")))
                                .child(hue_canvas),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(SP8))
                                .w_full()
                                .child(ui::secondary(t!("settings.color_picker_presets")))
                                .children(preset_rows),
                        );

                    MaterialDialog::new("qelvo-color-picker-dialog")
                        .headline(t!("settings.color_picker_title"))
                        .supporting_text(t!("settings.color_picker_supporting"))
                        .content(content)
                        .action(
                            MaterialButton::new("color-picker-cancel")
                                .variant(ButtonVariant::Text)
                                .child(t!("common.cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    this.ui.color_picker_drag = None;
                                    cx.notify();
                                })),
                        )
                        .action(
                            MaterialButton::new("color-picker-apply")
                                .variant(ButtonVariant::Filled)
                                .icon(symbol("check"))
                                .child(t!("common.confirm"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.apply_color_picker(cx);
                                })),
                        )
                        .width(540.)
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
                                .child(t!("accounts.device_code")),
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
                                .child(t!("accounts.device_copy"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        code_copy.clone(),
                                    ));
                                    this.set_status(t!("accounts.device_copied"), false, cx);
                                })),
                        )
                        .child(
                            MaterialButton::new("login-open-browser")
                                .variant(ButtonVariant::Tonal)
                                .icon(crate::app::symbol("open_in_new"))
                                .child(t!("accounts.device_open"))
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
                t!("accounts.device_expired").to_string()
            } else {
                let remaining = login
                    .expires_at
                    .map(|d| {
                        d.saturating_duration_since(std::time::Instant::now())
                            .as_secs()
                    })
                    .unwrap_or(0);
                if remaining > 0 {
                    t!(
                        "overlays.seconds_remaining",
                        arg0 = (login.status),
                        remaining = (remaining)
                    )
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
                .headline(t!("titlebar.login"))
                .supporting_text(t!("accounts.ms_desc"))
                .content(content)
                .action(
                    MaterialButton::new("login-cancel")
                        .variant(ButtonVariant::Text)
                        .child(t!("common.cancel"))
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
            let mut content = div()
                .flex()
                .flex_col()
                .gap(rem(12.))
                .px(rem(24.))
                .pb(rem(24.));
            if self.jobs.is_empty() {
                content = content.child(ui::secondary(t!("jobs.none")));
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
                        JobState::Running => t!("jobs.running").to_string(),
                        JobState::Done(msg) => t!(
                            "common.label_value",
                            label = (t!("jobs.done")),
                            value = (msg)
                        ),
                        JobState::Failed(msg) => t!(
                            "common.label_value",
                            label = (t!("jobs.failed")),
                            value = (msg)
                        ),
                        JobState::Cancelled => t!("jobs.cancelled").to_string(),
                    };
                    let speed = format!(
                        "{}/s · {} {}",
                        ui::format_bytes(speed_bps),
                        t!("jobs.remaining"),
                        remaining_files
                    );
                    let mut buttons = div().flex().items_center().gap(rem(4.));
                    match state {
                        JobState::Running => {
                            buttons = buttons.child(
                                MaterialButton::new(("job-cancel", id))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("common.cancel"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cancel.cancel();
                                        this.set_status(
                                            t!("overlays.task_cancellation_requested"),
                                            false,
                                            cx,
                                        );
                                    })),
                            );
                        }
                        JobState::Failed(_) if can_retry => {
                            buttons = buttons.child(
                                MaterialButton::new(("job-retry", id))
                                    .variant(ButtonVariant::Tonal)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("common.retry"))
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
                .size(DialogSize::Medium)
                .headline(t!("titlebar.downloads"))
                .supporting_text(t!("overlays.tasks", arg0 = (self.jobs.len())))
                .content(content)
                .action(
                    MaterialButton::new("jobs-collapse")
                        .variant(ButtonVariant::Text)
                        .child(if collapsed {
                            t!("jobs.expand")
                        } else {
                            t!("jobs.collapse")
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.job_panel_collapsed = !this.job_panel_collapsed;
                            cx.notify();
                        })),
                )
                .action(
                    MaterialButton::new("jobs-close")
                        .variant(ButtonVariant::Text)
                        .child(t!("jobs.close"))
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
                    t!("common.error_detail", error = (message))
                } else {
                    message
                },
            )
            .open(true)
            .duration(SnackbarDuration::Short)
            .position(SnackbarPosition::Center)
            .close(t!("common.close"), {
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
        let entries: Vec<(String, PathBuf)> = vec![
            (t!("folders.game"), game_dir.clone()),
            (t!("folders.mods"), game_dir.join("mods")),
            (t!("folders.resourcepacks"), game_dir.join("resourcepacks")),
            (t!("folders.saves"), game_dir.join("saves")),
            (t!("folders.screenshots"), game_dir.join("screenshots")),
            (t!("folders.logs"), game_dir.join("logs")),
            (t!("folders.versions"), game_dir.join("versions")),
            (t!("folders.shaders"), game_dir.join("shaderpacks")),
            (t!("folders.schematics"), game_dir.join("schematics")),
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
                            this.set_status(t!("common.error_detail", error = (e)), true, cx);
                        } else {
                            this.open_path_task(target.clone(), cx);
                        }
                        this.ui.panel = None;
                        cx.notify();
                    })),
            );
        }
        MaterialDialog::new("qelvo-browse-panel")
            .headline(t!("folders.browse_title"))
            .content(div().flex().flex_col().gap(rem(8.)).child(list))
            .action(
                MaterialButton::new("browse-close")
                    .variant(ButtonVariant::Text)
                    .child(t!("common.close"))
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
            t!("overlays.instance_icon_image_path_png_jpg"),
        );
        let mut button_grid = div().flex().flex_wrap().gap(rem(8.));
        let actions: Vec<(&'static str, String)> = vec![
            ("gen_script", t!("manage.gen_script")),
            ("rename", t!("manage.rename")),
            ("copy", t!("manage.copy")),
            ("delete", t!("manage.delete")),
            ("export", t!("manage.export_modpack")),
            ("screenshots", t!("manage.screenshots")),
            ("servers", t!("manage.servers")),
            ("update_assets", t!("manage.update_assets")),
            ("clean_logs", t!("manage.clean")),
            ("nbt", t!("nbt.title")),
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
                                    t!("overlays.copies", arg0 = (action_name)),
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
            .child(t!("manage.set_icon"))
            .on_click(cx.listener({
                let instance_id = instance_id.clone();
                move |this, _, window, cx| {
                    this.set_instance_icon_from_input(&instance_id, window, cx);
                }
            }));
        MaterialDialog::new("qelvo-manage-panel")
            .headline(format!("{} - {name}", t!("manage.manage")))
            .content(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(12.))
                    .child(button_grid)
                    .child(ui::divider())
                    .child(set_icon)
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(rem(8.))
                            .w_full()
                            .child(div().flex_1().min_w(px(180.)).child(icon_field))
                            .child(browse_button_for(
                                "manage-icon-browse",
                                "inst_icon_path",
                                BrowseRequest::file().filter(
                                    t!("common.browse_filter_images"),
                                    &["png", "jpg", "jpeg", "webp", "bmp", "gif"],
                                ),
                                cx,
                            )),
                    )
                    .child(ui::secondary(t!(
                        "overlays.custom_launch_commands_only_run_what"
                    ))),
            )
            .action(
                MaterialButton::new("manage-panel-close")
                    .variant(ButtonVariant::Text)
                    .child(t!("common.close"))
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
                t!("screenshots.empty"),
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
                            .child(ui::secondary(format!(
                                "{} · {}",
                                shot.date,
                                ui::format_bytes(shot.size)
                            ))),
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
                                    .child(t!("screenshots.set_as_bg"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.screenshot_background(&path_bg, cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("shot-copy", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("screenshots.copy"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.copy_screenshot_file(&path_copy, cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("shot-open", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("common.open"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_path_task(path.clone(), cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("shot-delete", index))
                                    .variant(ButtonVariant::Text)
                                    .tone(ButtonTone::Danger)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("common.delete"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.modal = Some(Modal::Confirm {
                                            title: t!("screenshots.delete").to_string(),
                                            body: t!(
                                                "overlays.delete_screenshot_the_file_will_be",
                                                arg0 = (path_del.display())
                                            ),
                                            confirm_label: t!("common.delete").to_string(),
                                            danger: true,
                                            action: ConfirmAction::DeleteScreenshot {
                                                path: path_del.clone(),
                                            },
                                        });
                                        this.ui.panel = None;
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }
        MaterialDialog::new("qelvo-screenshots-panel")
            .headline(t!("manage.screenshots"))
            .content(body)
            .action(
                MaterialButton::new("screenshots-close")
                    .variant(ButtonVariant::Text)
                    .child(t!("common.close"))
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
            body = body.child(ui::empty_state("servers-empty-panel", t!("servers.empty")));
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
                                    .child(t!("servers.copy_address"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            ip_copy.clone(),
                                        ));
                                        this.set_status(t!("status.copied"), false, cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("server-join", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("servers.direct_join"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let address = ip_join.clone();
                                        this.launch_with_server(address, cx);
                                    })),
                            )
                            .child(
                                MaterialButton::new(("server-edit", index))
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .child(t!("servers.edit"))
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
                                    .child(t!("common.delete"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.modal = Some(Modal::Confirm {
                                            title: t!("status.server_deleted").to_string(),
                                            body: t!(
                                                "overlays.delete_server_servers_dat_will_be",
                                                ip = (ip)
                                            ),
                                            confirm_label: t!("common.delete").to_string(),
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
            .child(t!("servers.add_edit"))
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
            .headline(t!("servers.title"))
            .content(div().flex().flex_col().gap(rem(10.)).child(body).child(add))
            .action(
                MaterialButton::new("servers-close")
                    .variant(ButtonVariant::Text)
                    .child(t!("common.close"))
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
            t!("nbt.file_ph"),
        );
        let tag_path_field = text_field(
            "nbt-tag-path-field",
            self.inputs.entity("nbt_tag_path"),
            t!("nbt.path"),
        );
        let tag_value_field = text_field(
            "nbt-tag-value-field",
            self.inputs.entity("nbt_tag_value"),
            t!("nbt.value"),
        );
        let load = MaterialButton::new("nbt-load")
            .variant(ButtonVariant::Tonal)
            .child(t!("nbt.load"))
            .on_click(cx.listener(|this, _, _, cx| {
                let path = this.inputs.text("nbt_path", cx);
                if path.trim().is_empty() {
                    this.ui.nbt_status = Some(t!("overlays.enter_an_nbt_file_path"));
                    this.set_status(t!("overlays.enter_an_nbt_file_path"), true, cx);
                    return;
                }
                let path = PathBuf::from(path.trim());
                this.pending_refreshes += 1;
                this.runtime.send(Command::LoadNbt { path });
                this.kick_poll(cx);
                this.set_status(t!("overlays.reading_nbt_file"), false, cx);
            }));
        let save = MaterialButton::new("nbt-save")
            .variant(ButtonVariant::Filled)
            .disabled(self.ui.nbt_loaded.is_none())
            .child(t!("nbt.save"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_nbt_loaded(cx);
            }));
        let set_tag = MaterialButton::new("nbt-set-tag")
            .variant(ButtonVariant::Outlined)
            .disabled(self.ui.nbt_loaded.is_none())
            .child(t!("nbt.set"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.edit_nbt_tag(false, cx);
            }));
        let remove_tag = MaterialButton::new("nbt-remove-tag")
            .variant(ButtonVariant::Outlined)
            .tone(ButtonTone::Danger)
            .disabled(self.ui.nbt_loaded.is_none())
            .child(t!("nbt.remove"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.edit_nbt_tag(true, cx);
            }));
        let mut content = div()
            .flex()
            .flex_col()
            .gap(rem(10.))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(rem(8.))
                    .w_full()
                    .child(div().flex_1().min_w(px(180.)).child(path_field))
                    .child(browse_button_for(
                        "nbt-path-browse",
                        "nbt_path",
                        BrowseRequest::file()
                            .filter(t!("common.browse_filter_nbt"), &["nbt", "dat"]),
                        cx,
                    )),
            )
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
            content = content.child(ui::empty_state("nbt-empty", t!("nbt.empty")));
        }
        MaterialDialog::new("qelvo-nbt-panel")
            .size(DialogSize::Large)
            .headline(t!("nbt.title"))
            .content(content)
            .action(
                MaterialButton::new("nbt-close")
                    .variant(ButtonVariant::Text)
                    .child(t!("common.close"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.ui.panel = None;
                        cx.notify();
                    })),
            )
    }

    pub(crate) fn trim_logs(&mut self) {
        let max = self.logs.max_lines.max(100);
        if self.logs.lines.len() > max {
            let excess = self.logs.lines.len() - max;
            self.logs.lines.drain(0..excess);
        }
    }

    pub(crate) fn export_log_task(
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

    pub(crate) fn export_crash_task(
        &mut self,
        target: PathBuf,
        text: String,
        cx: &mut Context<Self>,
    ) {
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
                    out.push_str(&t!("overlays.cause", arg0 = (report.cause.title())));
                    out.push_str(&t!(
                        "overlays.explanation",
                        arg0 = (report.cause.explanation())
                    ));
                    out.push_str(&t!("overlays.solution", arg0 = (report.cause.solution())));
                    if !report.matched_line.is_empty() {
                        out.push_str(&t!("overlays.matched_line", arg0 = (report.matched_line)));
                    }
                    out.push_str(&t!("overlays.excerpt"));
                    out.push_str(&report.excerpt.join("\n"));
                }
                out.push_str(&t!("overlays.full_log_redacted"));
                out.push_str(&text);
                let safe = qelvo_core::logs::redact_patterns(&out);
                qelvo_core::hash::atomic_write(&target, safe.as_bytes())?;
                Ok(target.to_string_lossy().into_owned())
            }),
        });
        self.kick_poll(cx);
        cx.notify();
    }

    pub(crate) fn export_thread_stack(&mut self, target: PathBuf, cx: &mut Context<Self>) {
        let pid = self.logs.game_pid;
        let lines = self.logs.lines.join("\n");
        self.pending_refreshes += 1;
        self.runtime.send(Command::RunTask {
            tag: "export_logs".into(),
            task: Box::new(move || {
                let Some(pid) = pid else {
                    anyhow::bail!("{}", t!("overlays.the_game_is_not_running_cannot"));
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
                    Ok(out) => t!("overlays.failed_to_get_thread_stack_exit", arg0 = (out.status.code()) : {:?}, arg1 = (String::from_utf8_lossy(&out.stderr)), arg2 = (qelvo_core::logs::redact_patterns(&lines))),
                    Err(e) => t!("overlays.failed_to_run_jstack_jcmd_install", e = (e), arg0 = (qelvo_core::logs::redact_patterns(&lines))),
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
                Ok(t!(
                    "overlays.nbt_saved_backed_up_first",
                    arg0 = (path.display())
                ))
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
                Err(anyhow::anyhow!(
                    "{}",
                    t!("overlays.tag_path_not_found", tag_path = (tag_path))
                ))
            }
        } else {
            let value = parse_tag_value(&value_text);
            qelvo_core::nbt::set_path(&mut updated, &tag_path, value)
        };
        match result {
            Ok(()) => {
                self.ui.nbt_loaded = Some((path.clone(), updated.clone()));
                self.ui.nbt_status = Some(t!(
                    "overlays.tag_updated_click_save_changes_to",
                    tag_path = (tag_path)
                ));
                self.save_nbt_loaded(cx);
            }
            Err(e) => {
                self.ui.nbt_status = Some(t!("common.error_detail", error = (e)));
                self.set_status(t!("common.error_detail", error = (e)), true, cx);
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
                out.push_str(&t!(
                    "overlays.items",
                    indent = (indent),
                    arg0 = (items.len())
                ));
            }
            out.push_str(&format!("{indent}]"));
            out
        }
        Tag::String(s) => format!("{s:?}"),
        other => format!("{other:?}"),
    }
}

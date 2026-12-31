//! World management page: world info, backups, data packs, import/export,
//! copy/delete and direct quick-play launch.

use crate::app::{AppView, ConfirmAction, Modal};
use crate::components::{ItemRow, leading_icon, raw_tile, section_group};
use crate::nav::*;
use crate::pages::{BrowseRequest, browse_button_for, scroll_page, text_field};
use crate::t;
use crate::theme;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::content::{self, ContentKind};
use qelvo_core::settings::QuickPlayConfig;
use std::path::{Path, PathBuf};

impl AppView {
    fn saves_dir(&self) -> Option<PathBuf> {
        let instance = self.selected_instance()?;
        let folder = self
            .store
            .folder(&instance.folder_id)
            .or_else(|| self.store.folders.first())?;
        Some(instance.saves_dir(folder))
    }

    pub fn launch_world(&mut self, cx: &mut Context<Self>) {
        let Some(folder_name) = self
            .ui
            .selected_world_dir
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
        else {
            self.set_status(t!("worlds.empty"), true, cx);
            return;
        };
        self.start_launch(Some(QuickPlayConfig::Singleplayer(folder_name)), cx);
    }

    pub fn import_world_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saves) = self.saves_dir() else {
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
            return;
        };
        let raw = self.inputs.text("world_import_path", cx);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.set_status(t!("worlds.enter_a_world_archive_path"), true, cx);
            return;
        }
        let source = PathBuf::from(trimmed);
        if !source.is_file() {
            self.set_status(
                t!("worlds.world_archive_not_found", arg0 = (source.display())),
                true,
                cx,
            );
            return;
        }
        let selected = std::fs::create_dir_all(&saves)
            .map_err(anyhow::Error::from)
            .and_then(|_| content::import_world_zip(&saves, &source, None));
        match selected {
            Ok(world_dir) => {
                self.inputs.clear("world_import_path", window, cx);
                self.refresh_instance_data(cx);
                self.ui.selected_world_dir = Some(world_dir);
                self.refresh_world_detail();
                self.set_status(t!("status.world_imported"), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn export_world_now(
        &mut self,
        folder_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(saves) = self.saves_dir() else {
            return;
        };
        let raw = self.inputs.text("world_export_path", cx);
        if raw.trim().is_empty() {
            self.set_status(t!("overlays.enter_an_export_zip_path"), true, cx);
            return;
        }
        let mut dest = PathBuf::from(raw.trim());
        if dest.extension().is_none() {
            dest.set_extension("zip");
        }
        match content::export_world(&saves, folder_name, &dest) {
            Ok(()) => {
                self.inputs.clear("world_export_path", window, cx);
                self.set_status(
                    t!("worlds.world_exported", arg0 = (dest.display())),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn copy_world_now(
        &mut self,
        folder_name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(saves) = self.saves_dir() else {
            return;
        };
        let new_name = self.inputs.text("world_copy_name", cx);
        if new_name.trim().is_empty() {
            self.set_status(t!("worlds.enter_a_new_world_name"), true, cx);
            return;
        }
        match content::copy_world(&saves, folder_name, new_name.trim()) {
            Ok(new_dir) => {
                self.inputs.clear("world_copy_name", window, cx);
                self.refresh_instance_data(cx);
                self.ui.selected_world_dir = Some(new_dir);
                self.refresh_world_detail();
                self.set_status(t!("worlds.world_copied"), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn delete_world_ask(&mut self, folder_name: &str, cx: &mut Context<Self>) {
        self.modal = Some(Modal::Confirm {
            title: t!("worlds.delete_world").to_string(),
            body: t!(
                "worlds.delete_world_the_world_directory_will",
                folder_name = (folder_name)
            ),
            confirm_label: t!("common.delete").to_string(),
            danger: true,
            action: ConfirmAction::DeleteWorld {
                folder: folder_name.to_string(),
            },
        });
        cx.notify();
    }

    pub fn open_world_backup_modal(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.ui.selected_world_dir.clone() else {
            self.set_status(t!("worlds.empty"), true, cx);
            return;
        };
        self.modal = Some(Modal::NewWorldBackup { world_dir: dir });
        cx.notify();
    }

    pub fn export_world_backup_now(
        &mut self,
        backup: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.inputs.text("world_export_path", cx);
        let Some(file_name) = backup.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            return;
        };
        let dest = if raw.trim().is_empty() {
            let game_dir = self
                .selected_instance()
                .map(|i| self.instance_game_dir(i))
                .unwrap_or_else(|| self.paths.default_game_dir.clone());
            game_dir.join("backups").join("exported").join(file_name)
        } else {
            let mut p = PathBuf::from(raw.trim());
            if p.extension().is_none() {
                p.set_extension("zip");
            }
            p
        };
        let result = (|| -> anyhow::Result<PathBuf> {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(backup, &dest)?;
            Ok(dest)
        })();
        match result {
            Ok(path) => {
                self.inputs.clear("world_export_path", window, cx);
                self.set_status(
                    t!("worlds.backup_exported", arg0 = (path.display())),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn import_datapack_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(world_dir) = self.ui.selected_world_dir.clone() else {
            self.set_status(t!("worlds.empty"), true, cx);
            return;
        };
        let raw = self.inputs.text("datapack_path", cx);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.set_status(t!("worlds.enter_a_data_pack_path"), true, cx);
            return;
        }
        let source = PathBuf::from(trimmed);
        let dir = world_dir.join("datapacks");
        match content::add_content_file(&dir, &source, ContentKind::Datapack) {
            Ok(_) => {
                self.inputs.clear("datapack_path", window, cx);
                self.refresh_world_detail();
                self.set_status(t!("worlds.data_pack_added"), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn toggle_datapack(
        &mut self,
        world_dir: PathBuf,
        pack_id: String,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        match content::set_datapack_enabled(&world_dir, &pack_id, enabled) {
            Ok(()) => {
                self.refresh_world_detail();
                self.set_status(
                    t!(
                        "worlds.data_pack_level_dat_was_backed",
                        pack_id = (pack_id),
                        arg0 = (if enabled {
                            t!("settings.java_enable")
                        } else {
                            t!("settings.java_disable")
                        })
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn render_worlds(
        &mut self,
        tab: WorldTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let handle = self.scroll_handle("worlds");
        if self.ui.selected_world_dir.is_none() {
            self.ui.selected_world_dir = self.worlds.first().map(|w| w.path.clone());
            self.refresh_world_detail();
        }
        let worlds = self.worlds.clone();
        let selected_dir = self.ui.selected_world_dir.clone();
        let selected_name = selected_dir
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let world_info = self.ui.world_info.clone();
        let backups = self.world_backups.clone();
        let datapacks = self.world_datapacks.clone();

        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

        // Worlds list.
        let mut world_tiles = Vec::new();
        if worlds.is_empty() {
            world_tiles.push(raw_tile(
                "worlds-empty-tile",
                ui::empty_state("worlds-empty", t!("worlds.empty")),
            ));
        } else {
            for (index, world) in worlds.iter().enumerate() {
                let dir_select = world.path.clone();
                let dir_launch = world.path.clone();
                let folder_name = world.folder_name.clone();
                let folder_launch = folder_name.clone();
                let folder_backup = folder_name.clone();
                let is_selected = selected_dir.as_ref().is_some_and(|s| s == &world.path);
                let level_name = world
                    .info
                    .as_ref()
                    .map(|i| i.level_name.clone())
                    .unwrap_or_else(|| world.folder_name.clone());
                let version = world
                    .info
                    .as_ref()
                    .and_then(|i| i.version_name.clone())
                    .unwrap_or_else(|| t!("worlds.unknown_version"));
                let mode = world
                    .info
                    .as_ref()
                    .map(|i| i.game_mode.clone())
                    .unwrap_or_default();
                world_tiles.push(
                    ItemRow::new(("world-row", index), level_name)
                        .supporting(format!(
                            "{} · {} · {} · {}",
                            world.folder_name,
                            version,
                            mode,
                            ui::format_bytes(world.size)
                        ))
                        .leading(leading_icon("public", is_selected))
                        .selected(is_selected)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ui.selected_world_dir = Some(dir_select.clone());
                            this.refresh_world_detail();
                            cx.notify();
                        }))
                        .trailing(
                            div()
                                .flex()
                                .items_center()
                                .gap(rem(4.))
                                .child(
                                    MaterialButton::new(("world-launch", index))
                                        .variant(ButtonVariant::Filled)
                                        .button_size(ButtonSize::Small)
                                        .icon(crate::app::symbol("play_arrow"))
                                        .child(t!("home.launch"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.ui.selected_world_dir = Some(dir_launch.clone());
                                            this.start_launch(
                                                Some(QuickPlayConfig::Singleplayer(
                                                    folder_launch.clone(),
                                                )),
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    MaterialButton::new(("world-backup-quick", index))
                                        .variant(ButtonVariant::Text)
                                        .button_size(ButtonSize::Small)
                                        .child(t!("manage.worlds_backup"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let name = folder_backup.clone();
                                            let saves = this.saves_dir();
                                            let Some(saves) = saves else { return };
                                            let game_dir = saves
                                                .parent()
                                                .map(|p| p.to_path_buf())
                                                .unwrap_or_else(|| {
                                                    this.paths.default_game_dir.clone()
                                                });
                                            match content::backup_world(&saves, &game_dir, &name) {
                                                Ok(path) => {
                                                    this.refresh_world_detail();
                                                    this.set_status(
                                                        t!(
                                                            "common.label_value",
                                                            label =
                                                                (t!("status.world_backup_created")),
                                                            value = (path.display())
                                                        ),
                                                        false,
                                                        cx,
                                                    );
                                                }
                                                Err(e) => this.set_status(
                                                    t!("common.error_detail", error = (e)),
                                                    true,
                                                    cx,
                                                ),
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                        .into_tile(),
                );
            }
        }
        column = column.child(section_group(t!("manage.worlds"), world_tiles));

        // Import group on every tab so an empty instance can import a world.
        let import_tile =
            raw_tile(
                "worlds-import-tile",
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(theme::SP8))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(div().flex_1().min_w(px(220.)).max_w(px(420.)).child(
                                text_field(
                                    "worlds-import-field",
                                    self.inputs.entity("world_import_path"),
                                    t!("manage.worlds_import_ph"),
                                ),
                            ))
                            .child(browse_button_for(
                                "worlds-import-browse",
                                "world_import_path",
                                BrowseRequest::file()
                                    .filter(t!("common.browse_filter_zip"), &["zip"]),
                                cx,
                            ))
                            .child(
                                MaterialButton::new("worlds-import-button")
                                    .variant(ButtonVariant::Filled)
                                    .button_size(ButtonSize::Small)
                                    .icon(crate::app::symbol("download"))
                                    .child(t!("download.import_button"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.import_world_from_input(window, cx);
                                    })),
                            ),
                    )
                    .child(ui::secondary(t!(
                        "worlds.imported_archives_are_checked_for_path"
                    ))),
            );
        column = column.child(section_group(t!("manage.worlds_import"), vec![import_tile]));

        if selected_dir.is_some() {
            match tab {
                WorldTab::Info => {
                    let mut info_tiles = Vec::new();
                    if let Some(info) = &world_info {
                        let stats = [
                            (t!("worlds.name"), info.level_name.clone()),
                            (
                                t!("worlds.version"),
                                info.version_name
                                    .clone()
                                    .unwrap_or_else(|| t!("manage.unknown")),
                            ),
                            (t!("worlds.gamemode"), info.game_mode.clone()),
                            (t!("worlds.difficulty"), info.difficulty.clone()),
                            (
                                t!("worlds.seed"),
                                info.seed
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| t!("manage.unknown")),
                            ),
                            (
                                t!("worlds.hardcore"),
                                if info.hardcore {
                                    t!("worlds.yes").to_string()
                                } else {
                                    t!("worlds.no").to_string()
                                },
                            ),
                            (
                                t!("worlds.data_packs_enabled"),
                                if info.data_packs.is_empty() {
                                    t!("common.none").to_string()
                                } else {
                                    info.data_packs.join(&t!("common.list_separator"))
                                },
                            ),
                        ];
                        for (index, (label, value)) in stats.into_iter().enumerate() {
                            info_tiles.push(
                                ItemRow::new(("worlds-info-row", index), label)
                                    .supporting(value)
                                    .into_tile(),
                            );
                        }
                    } else {
                        info_tiles.push(raw_tile(
                            "worlds-info-missing",
                            ui::warning_box(
                                "worlds-info-missing-box",
                                t!("worlds.failed_to_read_world_info_from"),
                            ),
                        ));
                    }
                    let mut info_actions = div().flex().flex_col().gap(rem(theme::SP8)).w_full();
                    if let Some(dir) = &selected_dir {
                        info_actions = info_actions.child(ui::secondary(t!(
                            "worlds.directory",
                            arg0 = (dir.display())
                        )));
                    }
                    info_actions = info_actions.child(
                        div()
                            .flex()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(
                                MaterialButton::new("worlds-start")
                                    .variant(ButtonVariant::Filled)
                                    .button_size(ButtonSize::Small)
                                    .icon(crate::app::symbol("play_arrow"))
                                    .disabled(selected_dir.is_none())
                                    .child(t!("home.launch"))
                                    .on_click(cx.listener(|this, _, _, cx| this.launch_world(cx))),
                            )
                            .child(
                                MaterialButton::new("worlds-gen-script")
                                    .variant(ButtonVariant::Tonal)
                                    .button_size(ButtonSize::Small)
                                    .disabled(selected_dir.is_none())
                                    .child(t!("manage.gen_script"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.generate_launch_script(cx)
                                    })),
                            )
                            .child(
                                MaterialButton::new("worlds-open-dir")
                                    .variant(ButtonVariant::Text)
                                    .button_size(ButtonSize::Small)
                                    .disabled(selected_dir.is_none())
                                    .child(t!("worlds.open_saves"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(dir) = this.ui.selected_world_dir.clone() {
                                            this.open_path_task(dir, cx);
                                        }
                                    })),
                            )
                            .child(
                                MaterialButton::new("worlds-backup-open")
                                    .variant(ButtonVariant::Tonal)
                                    .button_size(ButtonSize::Small)
                                    .disabled(selected_dir.is_none())
                                    .child(t!("manage.worlds_backup"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_world_backup_modal(cx)
                                    })),
                            )
                            .child(
                                MaterialButton::new("worlds-delete")
                                    .variant(ButtonVariant::Outlined)
                                    .tone(ButtonTone::Danger)
                                    .button_size(ButtonSize::Small)
                                    .disabled(selected_name.is_empty())
                                    .child(t!("common.delete"))
                                    .on_click(cx.listener({
                                        let folder = selected_name.clone();
                                        move |this, _, _, cx| this.delete_world_ask(&folder, cx)
                                    })),
                            ),
                    );
                    info_tiles.push(raw_tile("worlds-info-actions", info_actions));
                    column = column.child(section_group(t!("worlds.info_detail"), info_tiles));

                    let copy_export = raw_tile(
                        "worlds-copy-export",
                        div()
                            .flex()
                            .flex_col()
                            .gap(rem(theme::SP8))
                            .w_full()
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .gap(rem(8.))
                                    .flex_wrap()
                                    .child(div().flex_1().min_w(px(200.)).max_w(px(320.)).child(
                                        text_field(
                                            "worlds-copy-field",
                                            self.inputs.entity("world_copy_name"),
                                            t!("worlds.new_world_name"),
                                        ),
                                    ))
                                    .child(
                                        MaterialButton::new("worlds-copy-button")
                                            .variant(ButtonVariant::Tonal)
                                            .button_size(ButtonSize::Small)
                                            .child(t!("common.copy"))
                                            .on_click(cx.listener({
                                                let folder = selected_name.clone();
                                                move |this, _, window, cx| {
                                                    this.copy_world_now(&folder, window, cx)
                                                }
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .gap(rem(8.))
                                    .flex_wrap()
                                    .child(div().flex_1().min_w(px(240.)).max_w(px(400.)).child(
                                        text_field(
                                            "worlds-export-field",
                                            self.inputs.entity("world_export_path"),
                                            t!("settings.export_theme_pack_ph"),
                                        ),
                                    ))
                                    .child(browse_button_for(
                                        "worlds-export-browse",
                                        "world_export_path",
                                        BrowseRequest::save()
                                            .filter(t!("common.browse_filter_zip"), &["zip"]),
                                        cx,
                                    ))
                                    .child(
                                        MaterialButton::new("worlds-export-button")
                                            .variant(ButtonVariant::Tonal)
                                            .button_size(ButtonSize::Small)
                                            .child(t!("worlds.export_world"))
                                            .on_click(cx.listener({
                                                let folder = selected_name.clone();
                                                move |this, _, window, cx| {
                                                    this.export_world_now(&folder, window, cx)
                                                }
                                            })),
                                    ),
                            ),
                    );
                    column = column.child(section_group(
                        t!("worlds.copy_and_export"),
                        vec![copy_export],
                    ));
                }
                WorldTab::Backups => {
                    let tools = raw_tile(
                        "worlds-backups-tools",
                        div()
                            .flex()
                            .flex_col()
                            .gap(rem(theme::SP8))
                            .w_full()
                            .child(
                                div().flex().justify_end().w_full().child(
                                    MaterialButton::new("worlds-backup-new")
                                        .variant(ButtonVariant::Filled)
                                        .button_size(ButtonSize::Small)
                                        .icon(crate::app::symbol("add"))
                                        .child(t!("manage.worlds_backup"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_world_backup_modal(cx)
                                        })),
                                ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .gap(rem(8.))
                                    .flex_wrap()
                                    .w_full()
                                    .child(div().flex_1().min_w(px(220.)).child(text_field(
                                        "worlds-backup-export-field",
                                        self.inputs.entity("world_export_path"),
                                        t!("worlds.export_zip_path_leave_empty_to"),
                                    )))
                                    .child(browse_button_for(
                                        "worlds-backup-export-browse",
                                        "world_export_path",
                                        BrowseRequest::save()
                                            .filter(t!("common.browse_filter_zip"), &["zip"]),
                                        cx,
                                    )),
                            ),
                    );
                    let mut backup_tiles = vec![tools];
                    if backups.is_empty() {
                        backup_tiles.push(raw_tile(
                            "worlds-backups-empty",
                            ui::empty_state("worlds-backups-empty", t!("worlds.backup_empty")),
                        ));
                    } else {
                        for (index, backup) in backups.iter().enumerate() {
                            let path_restore = backup.clone();
                            let path_export = backup.clone();
                            let path_delete = backup.clone();
                            let name = backup
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            backup_tiles.push(
                                ItemRow::new(("worlds-backup-row", index), name)
                                    .supporting(path_restore.display().to_string())
                                    .leading(leading_icon("archive", false))
                                    .trailing(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(rem(4.))
                                            .flex_wrap()
                                            .child(
                                                MaterialButton::new(("worlds-backup-restore", index))
                                                    .variant(ButtonVariant::Tonal)
                                                    .button_size(ButtonSize::Small)
                                                    .child(t!("worlds.backup_restore"))
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            this.modal = Some(Modal::Confirm {
                                                                title: t!("worlds.backup_restore")
                                                                    .to_string(),
                                                                body: t!(
                                                                    "worlds.restoring_extracts_the_backup_into_a"
                                                                )
                                                                .to_string(),
                                                                confirm_label: t!("common.confirm")
                                                                    .to_string(),
                                                                danger: false,
                                                                action: ConfirmAction::RestoreWorldBackup {
                                                                    path: path_restore.clone(),
                                                                },
                                                            });
                                                            cx.notify();
                                                        },
                                                    )),
                                            )
                                            .child(
                                                MaterialButton::new(("worlds-backup-export", index))
                                                    .variant(ButtonVariant::Text)
                                                    .button_size(ButtonSize::Small)
                                                    .child(t!("worlds.backup_export"))
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.export_world_backup_now(
                                                                &path_export,
                                                                window,
                                                                cx,
                                                            );
                                                        },
                                                    )),
                                            )
                                            .child(
                                                MaterialButton::new(("worlds-backup-delete", index))
                                                    .variant(ButtonVariant::Text)
                                                    .tone(ButtonTone::Danger)
                                                    .button_size(ButtonSize::Small)
                                                    .child(t!("common.delete"))
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            this.modal = Some(Modal::Confirm {
                                                                title: t!("worlds.delete_backup_2")
                                                                    .to_string(),
                                                                body: t!(
                                                                    "worlds.delete_backup",
                                                                    arg0 = (path_delete.display())
                                                                ),
                                                                confirm_label: t!("common.delete")
                                                                    .to_string(),
                                                                danger: true,
                                                                action: ConfirmAction::DeleteBackup {
                                                                    path: path_delete.clone(),
                                                                },
                                                            });
                                                            cx.notify();
                                                        },
                                                    )),
                                            ),
                                    )
                                    .into_tile(),
                            );
                        }
                    }
                    column = column.child(section_group(t!("worlds.backups"), backup_tiles));
                }
                WorldTab::DataPacks => {
                    let Some(world_dir) = selected_dir.clone() else {
                        return div().into_any_element();
                    };
                    let add_tile = raw_tile(
                        "worlds-datapack-add-tile",
                        div()
                            .flex()
                            .flex_col()
                            .gap(rem(theme::SP8))
                            .w_full()
                            .child(ui::secondary(t!("worlds.datapack_empty")))
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .gap(rem(8.))
                                    .flex_wrap()
                                    .child(div().flex_1().min_w(px(220.)).max_w(px(420.)).child(
                                        text_field(
                                            "worlds-datapack-field",
                                            self.inputs.entity("datapack_path"),
                                            t!("worlds.data_pack_zip_path"),
                                        ),
                                    ))
                                    .child(browse_button_for(
                                        "worlds-datapack-browse",
                                        "datapack_path",
                                        BrowseRequest::file()
                                            .filter(t!("common.browse_filter_zip"), &["zip"]),
                                        cx,
                                    ))
                                    .child(
                                        MaterialButton::new("worlds-datapack-add")
                                            .variant(ButtonVariant::Filled)
                                            .button_size(ButtonSize::Small)
                                            .icon(crate::app::symbol("add"))
                                            .child(t!("common.add"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.import_datapack_from_input(window, cx);
                                            })),
                                    ),
                            ),
                    );
                    let mut dp_tiles = vec![add_tile];
                    if datapacks.is_empty() {
                        dp_tiles.push(raw_tile(
                            "worlds-datapacks-empty",
                            ui::empty_state("worlds-datapacks-empty", t!("common.empty")),
                        ));
                    }
                    for (index, pack) in datapacks.iter().enumerate() {
                        let is_file = pack.path.exists();
                        let pack_id = if is_file {
                            format!("file/{}", pack.name)
                        } else {
                            pack.name.clone()
                        };
                        let enabled = world_info.as_ref().is_some_and(|info| {
                            info.data_packs
                                .iter()
                                .any(|p| p == &pack_id || p == &pack.name)
                        });
                        let pack_id_toggle = pack_id.clone();
                        let world_dir_toggle = world_dir.clone();
                        let world_dir_delete = world_dir.clone();
                        let pack_id_delete = pack_id.clone();
                        dp_tiles.push(
                            ItemRow::new(
                                ("worlds-datapack-row", index),
                                pack.title.clone().unwrap_or_else(|| pack.name.clone()),
                            )
                            .supporting(format!(
                                "{} · {}",
                                if enabled {
                                    t!("manage_content.enabled")
                                } else {
                                    t!("worlds.disabled")
                                },
                                ui::format_bytes(pack.size)
                            ))
                            .leading(leading_icon("extension", enabled))
                            .trailing(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(rem(4.))
                                    .child(
                                        MaterialButton::new(("worlds-datapack-toggle", index))
                                            .variant(ButtonVariant::Tonal)
                                            .button_size(ButtonSize::Small)
                                            .child(if enabled {
                                                t!("settings.java_disable")
                                            } else {
                                                t!("settings.java_enable")
                                            })
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.toggle_datapack(
                                                    world_dir_toggle.clone(),
                                                    pack_id_toggle.clone(),
                                                    !enabled,
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        MaterialButton::new(("worlds-datapack-delete", index))
                                            .variant(ButtonVariant::Text)
                                            .tone(ButtonTone::Danger)
                                            .button_size(ButtonSize::Small)
                                            .disabled(!is_file)
                                            .child(t!("common.delete"))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.modal = Some(Modal::Confirm {
                                                    title: t!("worlds.delete_data_pack")
                                                        .to_string(),
                                                    body: t!(
                                                        "worlds.delete_data_pack_files_will_be",
                                                        arg0 = (pack_id_delete)
                                                    ),
                                                    confirm_label: t!("common.delete").to_string(),
                                                    danger: true,
                                                    action: ConfirmAction::DeleteDatapack {
                                                        world_dir: world_dir_delete.clone(),
                                                        pack_id: pack_id_delete.clone(),
                                                    },
                                                });
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .into_tile(),
                        );
                    }
                    column = column.child(section_group(t!("worlds.datapacks"), dp_tiles));
                }
            }
        }

        let content = crate::pages::page_column(cx, false, column);
        let _ = window;
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("worlds-scroll", handle, content))
            .into_any_element()
    }
}

//! World management page: world info, backups, data packs, import/export,
//! copy/delete and direct quick-play launch.

use crate::app::{AppView, ConfirmAction, Modal};
use crate::i18n as t;
use crate::nav::*;
use crate::pages::{card_column, scroll_page, text_field};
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
            self.set_status(t::WORLD_EMPTY, true, cx);
            return;
        };
        self.start_launch(Some(QuickPlayConfig::Singleplayer(folder_name)), cx);
    }

    pub fn import_world_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(saves) = self.saves_dir() else {
            self.set_status("请先选择实例", true, cx);
            return;
        };
        let raw = self.inputs.text("world_import_path", cx);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.set_status("请填写世界压缩包路径", true, cx);
            return;
        }
        let source = PathBuf::from(trimmed);
        if !source.is_file() {
            self.set_status(format!("找不到世界压缩包：{}", source.display()), true, cx);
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
                self.set_status(t::WORLD_IMPORTED, false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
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
            self.set_status("请填写导出 zip 路径", true, cx);
            return;
        }
        let mut dest = PathBuf::from(raw.trim());
        if dest.extension().is_none() {
            dest.set_extension("zip");
        }
        match content::export_world(&saves, folder_name, &dest) {
            Ok(()) => {
                self.inputs.clear("world_export_path", window, cx);
                self.set_status(format!("世界已导出：{}", dest.display()), false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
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
            self.set_status("请填写新世界名称", true, cx);
            return;
        }
        match content::copy_world(&saves, folder_name, new_name.trim()) {
            Ok(new_dir) => {
                self.inputs.clear("world_copy_name", window, cx);
                self.refresh_instance_data(cx);
                self.ui.selected_world_dir = Some(new_dir);
                self.refresh_world_detail();
                self.set_status("世界已复制", false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn delete_world_ask(&mut self, folder_name: &str, cx: &mut Context<Self>) {
        self.modal = Some(Modal::Confirm {
            title: "删除世界".to_string(),
            body: format!(
                "确定删除世界“{folder_name}”？世界目录会先移入 saves/.qelvo-trash，可恢复。"
            ),
            confirm_label: t::DELETE.to_string(),
            danger: true,
            action: ConfirmAction::DeleteWorld {
                folder: folder_name.to_string(),
            },
        });
        cx.notify();
    }

    pub fn open_world_backup_modal(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.ui.selected_world_dir.clone() else {
            self.set_status(t::WORLD_EMPTY, true, cx);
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
                self.set_status(format!("备份已导出：{}", path.display()), false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn import_datapack_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(world_dir) = self.ui.selected_world_dir.clone() else {
            self.set_status(t::WORLD_EMPTY, true, cx);
            return;
        };
        let raw = self.inputs.text("datapack_path", cx);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.set_status("请填写数据包路径", true, cx);
            return;
        }
        let source = PathBuf::from(trimmed);
        let dir = world_dir.join("datapacks");
        match content::add_content_file(&dir, &source, ContentKind::Datapack) {
            Ok(_) => {
                self.inputs.clear("datapack_path", window, cx);
                self.refresh_world_detail();
                self.set_status("数据包已添加", false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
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
                    format!(
                        "数据包“{pack_id}”已{}（level.dat 已先备份）",
                        if enabled { "启用" } else { "禁用" }
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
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

        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::WORLD_TITLE,
            Some("管理世界的备份、数据包与导入导出。删除与恢复操作都会先确认并保留可恢复副本。"),
        ));
        if worlds.is_empty() {
            column = column.child(ui::empty_state("worlds-empty", t::WORLD_EMPTY));
        } else {
            let mut list_card = ui::card("worlds-list-card")
                .p(rem(16.))
                .child(ui::section_title(t::WORLD_LIST));
            for (index, world) in worlds.iter().enumerate() {
                let dir = world.path.clone();
                let dir_select = dir.clone();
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
                    .unwrap_or_else(|| "未知版本".into());
                let mode = world
                    .info
                    .as_ref()
                    .map(|i| i.game_mode.clone())
                    .unwrap_or_default();
                list_card = list_card.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(rem(12.))
                        .flex_wrap()
                        .p(rem(8.))
                        .rounded(RADIUS_CARD)
                        .bg(color(if is_selected {
                            ColorRole::PRIMARY_CONTAINER
                        } else {
                            ColorRole::SURFACE_CONTAINER
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(rem(2.))
                                .min_w(px(200.))
                                .child(
                                    div()
                                        .text_size(rem(15.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(level_name),
                                )
                                .child(ui::secondary(format!(
                                    "{} · {} · {} · {}",
                                    world.folder_name,
                                    version,
                                    mode,
                                    ui::format_bytes(world.size)
                                ))),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(rem(4.))
                                .flex_wrap()
                                .child(
                                    MaterialButton::new(("world-select", index))
                                        .variant(ButtonVariant::Tonal)
                                        .button_size(ButtonSize::Small)
                                        .disabled(is_selected)
                                        .child(if is_selected { "已选择" } else { t::SELECT })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.ui.selected_world_dir = Some(dir_select.clone());
                                            this.refresh_world_detail();
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    MaterialButton::new(("world-launch", index))
                                        .variant(ButtonVariant::Filled)
                                        .button_size(ButtonSize::Small)
                                        .icon(crate::app::symbol("play_arrow"))
                                        .child(t::HOME_LAUNCH)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.ui.selected_world_dir = Some(dir.clone());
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
                                        .child(t::WORLD_BACKUP_CREATE)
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
                                                        format!(
                                                            "{}：{}",
                                                            t::WORLD_BACKUP_CREATED,
                                                            path.display()
                                                        ),
                                                        false,
                                                        cx,
                                                    );
                                                }
                                                Err(e) => this.set_status(
                                                    format!("{}：{e}", t::ERROR_PREFIX),
                                                    true,
                                                    cx,
                                                ),
                                            }
                                            cx.notify();
                                        })),
                                ),
                        ),
                );
            }
            column = column.child(list_card);
        }

        // Import card on every tab so an empty instance can import a world.
        let import_card = ui::card("worlds-import-card").p(rem(16.)).child(
            div()
                .flex()
                .flex_col()
                .gap(rem(10.))
                .child(ui::section_title(t::MANAGE_WORLDS_IMPORT))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(div().w(px(360.)).child(text_field(
                            "worlds-import-field",
                            self.inputs.entity("world_import_path"),
                            t::MANAGE_WORLDS_IMPORT_PH,
                        )))
                        .child(
                            MaterialButton::new("worlds-import-button")
                                .variant(ButtonVariant::Filled)
                                .child(t::DOWNLOAD_IMPORT_BUTTON)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.import_world_from_input(window, cx);
                                })),
                        ),
                )
                .child(ui::secondary(
                    "导入的压缩包会检查路径穿越与符号链接，解压失败不会影响现有世界。",
                )),
        );
        column = column.child(import_card);

        if selected_dir.is_some() {
            match tab {
                WorldTab::Info => {
                    let mut info_card = ui::card("worlds-info-card")
                        .p(rem(16.))
                        .child(ui::section_title(t::WORLD_INFO_DETAIL));
                    if let Some(info) = &world_info {
                        info_card = info_card
                            .child(ui::stat_row(t::WORLD_NAME, info.level_name.clone()))
                            .child(ui::stat_row(
                                t::WORLD_VERSION,
                                info.version_name.clone().unwrap_or_else(|| "未知".into()),
                            ))
                            .child(ui::stat_row(t::WORLD_GAMEMODE, info.game_mode.clone()))
                            .child(ui::stat_row(t::WORLD_DIFFICULTY, info.difficulty.clone()))
                            .child(ui::stat_row(
                                t::WORLD_SEED,
                                info.seed
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| "未知".into()),
                            ))
                            .child(ui::stat_row(
                                t::WORLD_HARDCORE,
                                if info.hardcore { "是" } else { "否" },
                            ))
                            .child(ui::stat_row(
                                t::WORLD_DATA_PACKS_ENABLED,
                                if info.data_packs.is_empty() {
                                    t::NONE.to_string()
                                } else {
                                    info.data_packs.join("、")
                                },
                            ));
                    } else {
                        info_card = info_card.child(ui::warning_box(
                            "worlds-info-missing",
                            "未能读取 level.dat 的世界信息；世界文件可能不完整或格式不受支持。",
                        ));
                    }
                    if let Some(dir) = &selected_dir {
                        info_card =
                            info_card.child(ui::secondary(format!("目录：{}", dir.display())));
                    }
                    info_card = info_card.child(
                        div()
                            .flex()
                            .gap(rem(8.))
                            .flex_wrap()
                            .pt(rem(8.))
                            .child(
                                MaterialButton::new("worlds-start")
                                    .variant(ButtonVariant::Filled)
                                    .icon(crate::app::symbol("play_arrow"))
                                    .disabled(selected_dir.is_none())
                                    .child(t::WORLD_START)
                                    .on_click(cx.listener(|this, _, _, cx| this.launch_world(cx))),
                            )
                            .child(
                                MaterialButton::new("worlds-gen-script")
                                    .variant(ButtonVariant::Tonal)
                                    .disabled(selected_dir.is_none())
                                    .child(t::MANAGE_GEN_SCRIPT)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.generate_launch_script(cx)
                                    })),
                            )
                            .child(
                                MaterialButton::new("worlds-open-dir")
                                    .variant(ButtonVariant::Text)
                                    .disabled(selected_dir.is_none())
                                    .child(t::WORLD_OPEN_SAVES)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(dir) = this.ui.selected_world_dir.clone() {
                                            this.open_path_task(dir, cx);
                                        }
                                    })),
                            )
                            .child(
                                MaterialButton::new("worlds-backup-open")
                                    .variant(ButtonVariant::Tonal)
                                    .disabled(selected_dir.is_none())
                                    .child(t::WORLD_BACKUP_CREATE)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_world_backup_modal(cx)
                                    })),
                            )
                            .child(
                                MaterialButton::new("worlds-delete")
                                    .variant(ButtonVariant::Outlined)
                                    .tone(ButtonTone::Danger)
                                    .disabled(selected_name.is_empty())
                                    .child(t::DELETE)
                                    .on_click(cx.listener({
                                        let folder = selected_name.clone();
                                        move |this, _, _, cx| this.delete_world_ask(&folder, cx)
                                    })),
                            ),
                    );
                    column = column.child(info_card);

                    let copy_export = card_column(
                        "worlds-copy-export",
                        div()
                            .flex()
                            .flex_col()
                            .gap(rem(10.))
                            .child(ui::section_title("复制与导出"))
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .gap(rem(8.))
                                    .flex_wrap()
                                    .child(div().w(px(260.)).child(text_field(
                                        "worlds-copy-field",
                                        self.inputs.entity("world_copy_name"),
                                        "新世界名称",
                                    )))
                                    .child(
                                        MaterialButton::new("worlds-copy-button")
                                            .variant(ButtonVariant::Tonal)
                                            .child(t::COPY)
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
                                    .child(div().w(px(320.)).child(text_field(
                                        "worlds-export-field",
                                        self.inputs.entity("world_export_path"),
                                        "导出 zip 路径",
                                    )))
                                    .child(
                                        MaterialButton::new("worlds-export-button")
                                            .variant(ButtonVariant::Tonal)
                                            .child("导出世界")
                                            .on_click(cx.listener({
                                                let folder = selected_name.clone();
                                                move |this, _, window, cx| {
                                                    this.export_world_now(&folder, window, cx)
                                                }
                                            })),
                                    ),
                            ),
                    );
                    column = column.child(copy_export);
                }
                WorldTab::Backups => {
                    let mut backup_card = ui::card("worlds-backups-card").p(rem(16.)).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(ui::section_title(t::WORLD_BACKUPS))
                            .child(
                                MaterialButton::new("worlds-backup-new")
                                    .variant(ButtonVariant::Filled)
                                    .child(t::WORLD_BACKUP_CREATE)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_world_backup_modal(cx)
                                    })),
                            ),
                    );
                    backup_card = backup_card.child(div().pt(rem(8.)).child(text_field(
                        "worlds-backup-export-field",
                        self.inputs.entity("world_export_path"),
                        "导出 zip 路径（留空导出到 backups/exported）",
                    )));
                    if backups.is_empty() {
                        backup_card = backup_card.child(ui::empty_state(
                            "worlds-backups-empty",
                            t::WORLD_BACKUP_EMPTY,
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
                            backup_card = backup_card.child(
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
                                            .child(ui::label(name))
                                            .child(ui::secondary(path_restore.display().to_string())),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(rem(4.))
                                            .flex_wrap()
                                            .child(
                                                MaterialButton::new(("worlds-backup-restore", index))
                                                    .variant(ButtonVariant::Tonal)
                                                    .button_size(ButtonSize::Small)
                                                    .child(t::WORLD_BACKUP_RESTORE)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.modal = Some(Modal::Confirm {
                                                            title: t::WORLD_BACKUP_RESTORE.to_string(),
                                                            body: "恢复会把备份解压为一个新世界目录，不会覆盖现有世界。继续？"
                                                                .to_string(),
                                                            confirm_label: t::CONFIRM.to_string(),
                                                            danger: false,
                                                            action: ConfirmAction::RestoreWorldBackup {
                                                                path: path_restore.clone(),
                                                            },
                                                        });
                                                        cx.notify();
                                                    })),
                                            )
                                            .child(
                                                MaterialButton::new(("worlds-backup-export", index))
                                                    .variant(ButtonVariant::Text)
                                                    .button_size(ButtonSize::Small)
                                                    .child(t::WORLD_BACKUP_EXPORT)
                                                    .on_click(cx.listener(move |this, _, window, cx| {
                                                        this.export_world_backup_now(&path_export, window, cx);
                                                    })),
                                            )
                                            .child(
                                                MaterialButton::new(("worlds-backup-delete", index))
                                                    .variant(ButtonVariant::Text)
                                                    .tone(ButtonTone::Danger)
                                                    .button_size(ButtonSize::Small)
                                                    .child(t::DELETE)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.modal = Some(Modal::Confirm {
                                                            title: "删除备份".to_string(),
                                                            body: format!("确定删除备份 {}？", path_delete.display()),
                                                            confirm_label: t::DELETE.to_string(),
                                                            danger: true,
                                                            action: ConfirmAction::DeleteBackup {
                                                                path: path_delete.clone(),
                                                            },
                                                        });
                                                        cx.notify();
                                                    })),
                                            ),
                                    ),
                            );
                        }
                    }
                    column = column.child(backup_card);
                }
                WorldTab::DataPacks => {
                    let Some(world_dir) = selected_dir.clone() else {
                        return div().into_any_element();
                    };
                    let mut dp_card = ui::card("worlds-datapacks-card").p(rem(16.)).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(rem(10.))
                            .child(ui::section_title(t::WORLD_DATAPACKS))
                            .child(ui::secondary(t::WORLD_DATAPACK_EMPTY))
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .gap(rem(8.))
                                    .flex_wrap()
                                    .child(div().w(px(340.)).child(text_field(
                                        "worlds-datapack-field",
                                        self.inputs.entity("datapack_path"),
                                        "数据包 zip 路径",
                                    )))
                                    .child(
                                        MaterialButton::new("worlds-datapack-add")
                                            .variant(ButtonVariant::Filled)
                                            .child(t::ADD)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.import_datapack_from_input(window, cx);
                                            })),
                                    ),
                            ),
                    );
                    if datapacks.is_empty() {
                        dp_card =
                            dp_card.child(ui::empty_state("worlds-datapacks-empty", t::EMPTY));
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
                        dp_card = dp_card.child(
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
                                        .min_w(px(200.))
                                        .child(ui::label(pack.title.clone().unwrap_or_else(|| pack.name.clone())))
                                        .child(ui::secondary(format!(
                                            "{} · {}",
                                            if enabled { "已启用" } else { "未启用" },
                                            ui::format_bytes(pack.size)
                                        ))),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(rem(4.))
                                        .flex_wrap()
                                        .child(
                                            MaterialButton::new(("worlds-datapack-toggle", index))
                                                .variant(ButtonVariant::Tonal)
                                                .button_size(ButtonSize::Small)
                                                .child(if enabled { "禁用" } else { "启用" })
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
                                                .child(t::DELETE)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.modal = Some(Modal::Confirm {
                                                        title: "删除数据包".to_string(),
                                                        body: format!(
                                                            "确定删除数据包 {}？文件会移入世界目录的 .qelvo-trash。",
                                                            pack_id_delete
                                                        ),
                                                        confirm_label: t::DELETE.to_string(),
                                                        danger: true,
                                                        action: ConfirmAction::DeleteDatapack {
                                                            world_dir: world_dir_delete.clone(),
                                                            pack_id: pack_id_delete.clone(),
                                                        },
                                                    });
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        );
                    }
                    column = column.child(dp_card);
                }
            }
        }

        let content = crate::pages::page_column(cx, false, column);
        let _ = window;
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("worlds-scroll", handle, content))
            .into_any_element()
    }
}

//! Content management shared by the Mods and Resource packs tabs of the
//! instance manage page: listing, search, enable/disable, add (with drag and
//! drop), recoverable delete, batch operations, backup rollback and shader
//! pack directory access.

use crate::app::{AppView, ConfirmAction, Modal};
use crate::components::{ItemRow, leading_icon, raw_tile, section_group};
use crate::pages::{BrowseRequest, browse_button_for, scroll_page, text_field};
use crate::t;
use crate::theme;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::content::{self, ContentItem, ContentKind};
use std::path::PathBuf;

impl AppView {
    pub fn content_dir_for_kind(&self, kind: ContentKind) -> Option<PathBuf> {
        let instance = self.selected_instance()?;
        let game_dir = self.instance_game_dir(instance);
        Some(match kind {
            ContentKind::Mod => game_dir.join("mods"),
            ContentKind::ResourcePack => game_dir.join("resourcepacks"),
            ContentKind::ShaderPack => game_dir.join("shaderpacks"),
            ContentKind::Datapack => game_dir.join("datapacks"),
            ContentKind::Schematic => game_dir.join("schematics"),
        })
    }

    pub fn open_content_folder(&mut self, kind: ContentKind, cx: &mut Context<Self>) {
        let Some(dir) = self.content_dir_for_kind(kind) else {
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.set_status(t!("common.error_detail", error = (e)), true, cx);
            return;
        }
        self.open_path_task(dir, cx);
    }

    pub fn content_add_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.inputs.text("content_add_path", cx);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.set_status(t!("manage_content.enter_a_local_file_path_or"), true, cx);
            return;
        }
        let source = PathBuf::from(trimmed);
        if self.add_content_source(&source, self.content_kind, cx) {
            self.inputs.clear("content_add_path", window, cx);
        }
        cx.notify();
    }

    fn add_content_source(
        &mut self,
        source: &std::path::Path,
        kind: ContentKind,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dir) = self.content_dir_for_kind(kind) else {
            self.set_status(t!("manage.select_an_instance_first"), true, cx);
            return false;
        };
        match content::add_content_file(&dir, source, kind) {
            Ok(dest) => {
                self.refresh_content_items();
                self.ui.shader_items = self.shader_items();
                self.set_status(
                    t!("manage_content.added", arg0 = (dest.display())),
                    false,
                    cx,
                );
                cx.notify();
                true
            }
            Err(e) => {
                self.set_status(t!("common.error_detail", error = (e)), true, cx);
                cx.notify();
                false
            }
        }
    }

    pub fn content_add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let Some(kind) = (match self.content_kind {
            ContentKind::Mod => Some(ContentKind::Mod),
            ContentKind::ResourcePack => Some(ContentKind::ResourcePack),
            ContentKind::ShaderPack => Some(ContentKind::ShaderPack),
            ContentKind::Datapack => Some(ContentKind::Datapack),
            ContentKind::Schematic => Some(ContentKind::Schematic),
        }) else {
            return;
        };
        let mut ok = 0usize;
        let mut last_err = None;
        for path in paths {
            let Some(dir) = self.content_dir_for_kind(kind) else {
                return;
            };
            match content::add_content_file(&dir, &path, kind) {
                Ok(_) => ok += 1,
                Err(e) => last_err = Some(e.to_string()),
            }
        }
        self.refresh_content_items();
        self.ui.shader_items = self.shader_items();
        if let Some(err) = last_err {
            self.set_status(
                t!(
                    "manage_content.added_files_some_failed",
                    ok = (ok),
                    err = (err)
                ),
                ok == 0,
                cx,
            );
        } else {
            self.set_status(t!("manage_content.added_files", ok = (ok)), false, cx);
        }
        cx.notify();
    }

    pub fn shader_items(&self) -> Vec<ContentItem> {
        self.content_dir_for_kind(ContentKind::ShaderPack)
            .and_then(|dir| content::list_content(&dir, ContentKind::ShaderPack).ok())
            .unwrap_or_default()
    }

    pub fn content_toggle(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(item) = self.content_items.iter().find(|i| i.path == path).cloned() else {
            self.set_status(t!("manage_content.file_not_found_it_may_have"), true, cx);
            return;
        };
        let was_enabled = item.enabled;
        // `set_content_enabled` toggles based on the current `enabled` flag:
        // it appends `.disabled` when enabled is true and strips it when false.
        match content::set_content_enabled(&item) {
            Ok(_) => {
                self.refresh_content_items();
                self.set_status(
                    t!(
                        "manage_content.text",
                        arg0 = (if was_enabled {
                            t!("settings.java_disable")
                        } else {
                            t!("settings.java_enable")
                        }),
                        arg1 = (item.name)
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn shader_toggle(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(item) = self
            .ui
            .shader_items
            .iter()
            .find(|i| i.path == path)
            .cloned()
        else {
            return;
        };
        let was_enabled = item.enabled;
        match content::set_content_enabled(&item) {
            Ok(_) => {
                self.ui.shader_items = self.shader_items();
                self.set_status(
                    t!(
                        "manage_content.text",
                        arg0 = (if was_enabled {
                            t!("settings.java_disable")
                        } else {
                            t!("settings.java_enable")
                        }),
                        arg1 = (item.name)
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn content_batch_enable(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let items: Vec<ContentItem> = self
            .content_items
            .iter()
            .filter(|i| self.selected_content.contains(&i.path))
            .cloned()
            .collect();
        if items.is_empty() {
            self.set_status(t!("manage_content.select_files_to_act_on_first"), true, cx);
            return;
        }
        match content::batch_set_enabled(&items, enabled) {
            Ok(changed) => {
                self.refresh_content_items();
                self.set_status(
                    t!(
                        "manage_content.batch_complete_files_changed",
                        arg0 = (if enabled {
                            t!("settings.java_enable")
                        } else {
                            t!("settings.java_disable")
                        }),
                        changed = (changed)
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn restore_content_backup(&mut self, backup: PathBuf, cx: &mut Context<Self>) {
        let Some(dir) = self.content_dir_for_kind(self.content_kind) else {
            return;
        };
        let Some(name) = backup.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            return;
        };
        let original_name = original_from_backup_name(&name);
        let original = dir.join(&original_name);
        match content::restore_backup(&backup, &original, &dir) {
            Ok(()) => {
                self.refresh_content_items();
                self.set_status(
                    t!(
                        "manage_content.restored_from_backup",
                        original_name = (original_name)
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn ask_delete_content(&mut self, item: &ContentItem, cx: &mut Context<Self>) {
        self.modal = Some(Modal::Confirm {
            title: t!("manage.content_delete").to_string(),
            body: t!(
                "manage_content.delete_files_are_moved_to_the",
                arg0 = (item.name)
            ),
            confirm_label: t!("common.delete").to_string(),
            danger: true,
            action: ConfirmAction::DeleteContent {
                path: item.path.clone(),
            },
        });
        cx.notify();
    }

    pub fn content_check_updates(&mut self, cx: &mut Context<Self>) {
        self.set_status(t!("manage.content_check_updates_blocked"), false, cx);
        cx.notify();
    }

    pub fn content_search_query(&self, cx: &gpui_kit::gpui::App) -> String {
        self.inputs.text("manage_search", cx).trim().to_lowercase()
    }

    pub fn render_manage_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = self.content_kind;
        let search = self.content_search_query(cx);
        let items: Vec<ContentItem> = self
            .content_items
            .iter()
            .filter(|item| {
                search.is_empty()
                    || item.name.to_lowercase().contains(&search)
                    || item
                        .title
                        .as_deref()
                        .is_some_and(|v| v.to_lowercase().contains(&search))
                    || item
                        .description
                        .as_deref()
                        .is_some_and(|v| v.to_lowercase().contains(&search))
                    || item
                        .version
                        .as_deref()
                        .is_some_and(|v| v.to_lowercase().contains(&search))
            })
            .cloned()
            .collect();
        let backups = self.backups.clone();
        let shaders = self.ui.shader_items.clone();
        let selected_count = self.selected_content.len();
        let has_instance = self.selected_instance().is_some();

        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();

        let mut toolbar = div().flex().items_end().gap(rem(8.)).flex_wrap().w_full();
        toolbar = toolbar
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .max_w(px(260.))
                    .child(text_field(
                        "manage-content-search",
                        self.inputs.entity("manage_search"),
                        t!("manage.content_search_ph"),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(240.))
                    .max_w(px(360.))
                    .child(text_field(
                        "manage-content-add-field",
                        self.inputs.entity("content_add_path"),
                        t!("manage.content_add_ph"),
                    )),
            )
            .child(browse_button_for(
                "manage-content-add-browse",
                "content_add_path",
                BrowseRequest::file().filter(
                    t!("common.browse_filter_content"),
                    &["jar", "zip", "mcpack", "mcaddon"],
                ),
                cx,
            ))
            .child(
                MaterialButton::new("manage-content-add")
                    .variant(ButtonVariant::Filled)
                    .button_size(ButtonSize::Small)
                    .icon(crate::app::symbol("add"))
                    .disabled(!has_instance)
                    .child(t!("manage.content_add"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.content_add_from_input(window, cx);
                    })),
            )
            .child(
                MaterialButton::new("manage-content-open-dir")
                    .variant(ButtonVariant::Tonal)
                    .button_size(ButtonSize::Small)
                    .icon(crate::app::symbol("folder_open"))
                    .disabled(!has_instance)
                    .child(t!("manage.open_folder"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_content_folder(kind, cx);
                    })),
            );

        // Visible drop zone (also the whole page accepts drops via on_drop).
        let drop_hint = if kind == ContentKind::Mod {
            t!("manage_content.drag_jar_mod_files_onto_the")
        } else {
            t!("manage_content.drag_resource_pack_zip_files_onto")
        };
        let drop_zone = drop_target("manage-content-drop", drop_hint.clone(), false)
            .w_full()
            .p(rem(16.))
            .child(ui::secondary(drop_hint));
        column = column.child(section_group(
            t!("manage.content_add"),
            vec![
                raw_tile("manage-content-toolbar", toolbar),
                raw_tile("manage-content-drop-tile", drop_zone),
            ],
        ));

        // Batch toolbar.
        let mut batch = div()
            .flex()
            .items_center()
            .gap(rem(8.))
            .flex_wrap()
            .w_full();
        batch = batch
            .child(
                MaterialButton::new("manage-content-select-all")
                    .variant(ButtonVariant::Text)
                    .button_size(ButtonSize::Small)
                    .disabled(items.is_empty())
                    .child(t!("manage.content_select_all"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_content.clear();
                        for item in &this.content_items {
                            this.selected_content.insert(item.path.clone());
                        }
                        cx.notify();
                    })),
            )
            .child(
                MaterialButton::new("manage-content-batch-enable")
                    .variant(ButtonVariant::Tonal)
                    .button_size(ButtonSize::Small)
                    .disabled(selected_count == 0)
                    .child(t!("manage.content_batch_enable"))
                    .on_click(cx.listener(|this, _, _, cx| this.content_batch_enable(true, cx))),
            )
            .child(
                MaterialButton::new("manage-content-batch-disable")
                    .variant(ButtonVariant::Tonal)
                    .button_size(ButtonSize::Small)
                    .disabled(selected_count == 0)
                    .child(t!("manage.content_batch_disable"))
                    .on_click(cx.listener(|this, _, _, cx| this.content_batch_enable(false, cx))),
            )
            .child(
                MaterialButton::new("manage-content-check-updates")
                    .variant(ButtonVariant::Text)
                    .button_size(ButtonSize::Small)
                    .child(t!("manage.content_check_updates"))
                    .on_click(cx.listener(|this, _, _, cx| this.content_check_updates(cx))),
            )
            .child(ui::secondary(t!(
                "manage_content.selected",
                arg0 = (selected_count)
            )));

        let list_title = match kind {
            ContentKind::ResourcePack => t!("manage_content.resource_pack_list"),
            _ => t!("manage_content.mod_list"),
        };
        let mut list_tiles = vec![raw_tile("manage-content-batch", batch)];
        if items.is_empty() {
            list_tiles.push(raw_tile(
                "manage-content-empty",
                ui::empty_state("manage-content-empty", t!("manage.content_empty")),
            ));
        }
        let kind_icon = match kind {
            ContentKind::Mod => "extension",
            ContentKind::ResourcePack => "image",
            ContentKind::ShaderPack => "auto_awesome",
            ContentKind::Datapack => "category",
            ContentKind::Schematic => "view_in_ar",
        };
        for (index, item) in items.iter().enumerate() {
            let path_toggle = item.path.clone();
            let path_delete = item.path.clone();
            let path_select = item.path.clone();
            let selected = self.selected_content.contains(&item.path);
            let supporting = {
                let mut parts = Vec::new();
                if item.title.is_some() {
                    parts.push(item.name.clone());
                }
                if let Some(version) = &item.version {
                    parts.push(version.clone());
                }
                parts.push(ui::format_bytes(item.size));
                parts.push(if item.enabled {
                    t!("manage_content.enabled")
                } else {
                    t!("manage_content.disabled")
                });
                parts.join(" · ")
            };
            let headline = item.title.clone().unwrap_or_else(|| item.name.clone());
            let mut row = ItemRow::new(("manage-content-row", index), headline)
                .supporting(supporting)
                .leading(leading_icon(
                    if selected { "check_circle" } else { kind_icon },
                    selected,
                ))
                .selected(selected)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.selected_content.remove(&path_select) {
                        this.selected_content.insert(path_select.clone());
                    }
                    cx.notify();
                }));
            if let Some(desc) = &item.description {
                row = row.meta(desc.clone());
            }
            row = row.trailing(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(4.))
                    .child(
                        MaterialButton::new(("manage-content-toggle", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(if item.enabled {
                                t!("settings.java_disable")
                            } else {
                                t!("settings.java_enable")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.content_toggle(path_toggle.clone(), cx);
                            })),
                    )
                    .child(
                        MaterialButton::new(("manage-content-delete", index))
                            .variant(ButtonVariant::Text)
                            .tone(ButtonTone::Danger)
                            .button_size(ButtonSize::Small)
                            .child(t!("manage.content_delete"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(item) = this
                                    .content_items
                                    .iter()
                                    .find(|i| i.path == path_delete)
                                    .cloned()
                                {
                                    this.ask_delete_content(&item, cx);
                                }
                            })),
                    ),
            );
            list_tiles.push(row.into_tile());
        }
        column = column.child(section_group(list_title, list_tiles));

        // Backup rollback section.
        let mut backup_tiles = Vec::new();
        if backups.is_empty() {
            backup_tiles.push(raw_tile(
                "manage-content-backups-empty",
                ui::secondary(t!("manage_content.no_fallback_backups_yet_adding_a")),
            ));
        }
        for (index, backup) in backups.iter().enumerate() {
            let path = backup.path.clone();
            let original_name = original_from_backup_name(&backup.name);
            backup_tiles.push(
                ItemRow::new(("manage-content-backup-row", index), backup.name.clone())
                    .supporting(t!(
                        "manage_content.original_file",
                        original_name = (original_name),
                        arg0 = (ui::format_bytes(backup.size))
                    ))
                    .leading(leading_icon("history", false))
                    .trailing(
                        MaterialButton::new(("manage-content-restore", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t!("manage.content_restore"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.restore_content_backup(path.clone(), cx);
                            })),
                    )
                    .into_tile(),
            );
        }
        column = column.child(section_group(t!("manage.content_backups"), backup_tiles));

        // Resource packs tab also exposes shader pack management.
        if kind == ContentKind::ResourcePack {
            let mut shader_tiles = vec![raw_tile(
                "manage-shader-actions",
                div().flex().justify_end().w_full().child(
                    MaterialButton::new("manage-shader-open-dir")
                        .variant(ButtonVariant::Tonal)
                        .button_size(ButtonSize::Small)
                        .icon(crate::app::symbol("folder_open"))
                        .child(t!("manage.open_folder"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_content_folder(ContentKind::ShaderPack, cx);
                        })),
                ),
            )];
            if shaders.is_empty() {
                shader_tiles.push(raw_tile(
                    "manage-shader-empty",
                    ui::secondary(t!("manage_content.no_shader_packs_yet_install_one")),
                ));
            }
            for (index, item) in shaders.iter().enumerate() {
                let path = item.path.clone();
                shader_tiles.push(
                    ItemRow::new(("manage-shader-row", index), item.name.clone())
                        .supporting(format!(
                            "{} · {}",
                            if item.enabled {
                                t!("manage_content.enabled")
                            } else {
                                t!("manage_content.disabled")
                            },
                            ui::format_bytes(item.size)
                        ))
                        .leading(leading_icon("auto_awesome", item.enabled))
                        .trailing(
                            MaterialButton::new(("manage-shader-toggle", index))
                                .variant(ButtonVariant::Tonal)
                                .button_size(ButtonSize::Small)
                                .child(if item.enabled {
                                    t!("settings.java_disable")
                                } else {
                                    t!("settings.java_enable")
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.shader_toggle(path.clone(), cx);
                                })),
                        )
                        .into_tile(),
                );
            }
            column = column.child(section_group(
                t!("manage_content.shader_packs"),
                shader_tiles,
            ));
        }

        let content = crate::pages::page_column(cx, false, column);
        let _ = window;
        let handle = self.scroll_handle("manage");
        let root = div()
            .id("manage-content-drop-root")
            .size_full()
            .flex()
            .flex_col()
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let list: Vec<PathBuf> = paths.paths().to_vec();
                this.content_add_paths(list, cx);
            }))
            .child(scroll_page("manage", handle, content));
        root.into_any_element()
    }
}

fn original_from_backup_name(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((base, suffix))
            if !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()) =>
        {
            base.to_string()
        }
        _ => name.to_string(),
    }
}

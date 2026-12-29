//! Content management shared by the Mods and Resource packs tabs of the
//! instance manage page: listing, search, enable/disable, add (with drag and
//! drop), recoverable delete, batch operations, backup rollback and shader
//! pack directory access.

use crate::app::{AppView, ConfirmAction, Modal};
use crate::i18n as t;
use crate::pages::{scroll_page, text_field};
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
            self.set_status("请先选择实例", true, cx);
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx);
            return;
        }
        self.open_path_task(dir, cx);
    }

    pub fn content_add_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.inputs.text("content_add_path", cx);
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            self.set_status("请填写本地文件路径，或直接把文件拖入窗口", true, cx);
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
            self.set_status("请先选择实例", true, cx);
            return false;
        };
        match content::add_content_file(&dir, source, kind) {
            Ok(dest) => {
                self.refresh_content_items();
                self.ui.shader_items = self.shader_items();
                self.set_status(format!("已添加 {}", dest.display()), false, cx);
                cx.notify();
                true
            }
            Err(e) => {
                self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx);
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
            self.set_status(format!("已添加 {ok} 个文件；部分失败：{err}"), ok == 0, cx);
        } else {
            self.set_status(format!("已添加 {ok} 个文件"), false, cx);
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
            self.set_status("找不到该文件，可能已被移除", true, cx);
            return;
        };
        let was_enabled = item.enabled;
        // `set_content_enabled` toggles based on the current `enabled` flag:
        // it appends `.disabled` when enabled is true and strips it when false.
        match content::set_content_enabled(&item) {
            Ok(_) => {
                self.refresh_content_items();
                self.set_status(
                    format!(
                        "已{} {}",
                        if was_enabled { "禁用" } else { "启用" },
                        item.name
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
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
                    format!(
                        "已{} {}",
                        if was_enabled { "禁用" } else { "启用" },
                        item.name
                    ),
                    false,
                    cx,
                );
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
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
            self.set_status("请先选择要操作的文件", true, cx);
            return;
        }
        match content::batch_set_enabled(&items, enabled) {
            Ok(changed) => {
                self.refresh_content_items();
                self.set_status(
                    format!(
                        "批量{}完成，共变更 {changed} 个文件",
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
                self.set_status(format!("已从备份恢复 {original_name}"), false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn ask_delete_content(&mut self, item: &ContentItem, cx: &mut Context<Self>) {
        self.modal = Some(Modal::Confirm {
            title: t::MANAGE_CONTENT_DELETE.to_string(),
            body: format!(
                "确定删除 {}？文件会移入内容目录的 .qelvo-trash，可手动恢复。",
                item.name
            ),
            confirm_label: t::DELETE.to_string(),
            danger: true,
            action: ConfirmAction::DeleteContent {
                path: item.path.clone(),
            },
        });
        cx.notify();
    }

    pub fn content_check_updates(&mut self, cx: &mut Context<Self>) {
        self.set_status(t::MANAGE_CONTENT_CHECK_UPDATES_BLOCKED, false, cx);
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
        let title = match kind {
            ContentKind::Mod => t::MANAGE_MODS_TITLE,
            ContentKind::ResourcePack => t::MANAGE_MODS_TITLE,
            _ => t::MANAGE_MODS_TITLE,
        };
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

        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            title,
            Some(
                "管理实例的模组与资源包：搜索、添加（支持拖放）、启停、批量操作、删除与备份恢复。",
            ),
        ));

        let mut toolbar = div().flex().items_end().gap(rem(8.)).flex_wrap().w_full();
        toolbar = toolbar
            .child(div().w(px(220.)).child(text_field(
                "manage-content-search",
                self.inputs.entity("manage_search"),
                t::MANAGE_CONTENT_SEARCH_PH,
            )))
            .child(div().w(px(320.)).child(text_field(
                "manage-content-add-field",
                self.inputs.entity("content_add_path"),
                t::MANAGE_CONTENT_ADD_PH,
            )))
            .child(
                MaterialButton::new("manage-content-add")
                    .variant(ButtonVariant::Filled)
                    .icon(crate::app::symbol("add"))
                    .disabled(!has_instance)
                    .child(t::MANAGE_CONTENT_ADD)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.content_add_from_input(window, cx);
                    })),
            )
            .child(
                MaterialButton::new("manage-content-open-dir")
                    .variant(ButtonVariant::Tonal)
                    .icon(crate::app::symbol("folder_open"))
                    .disabled(!has_instance)
                    .child(t::MANAGE_OPEN_FOLDER)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_content_folder(kind, cx);
                    })),
            );
        column = column.child(
            ui::card("manage-content-toolbar")
                .p(rem(16.))
                .child(toolbar),
        );

        // Visible drop zone (also the whole page accepts drops via on_drop).
        let drop_hint = if kind == ContentKind::Mod {
            "把 .jar 模组文件拖到窗口即可添加"
        } else {
            "把资源包 .zip 拖到窗口即可添加"
        };
        column = column.child(
            drop_target("manage-content-drop", drop_hint, false)
                .w_full()
                .p(rem(16.))
                .child(ui::secondary(drop_hint)),
        );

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
                    .child(t::MANAGE_CONTENT_SELECT_ALL)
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
                    .child(t::MANAGE_CONTENT_BATCH_ENABLE)
                    .on_click(cx.listener(|this, _, _, cx| this.content_batch_enable(true, cx))),
            )
            .child(
                MaterialButton::new("manage-content-batch-disable")
                    .variant(ButtonVariant::Tonal)
                    .button_size(ButtonSize::Small)
                    .disabled(selected_count == 0)
                    .child(t::MANAGE_CONTENT_BATCH_DISABLE)
                    .on_click(cx.listener(|this, _, _, cx| this.content_batch_enable(false, cx))),
            )
            .child(
                MaterialButton::new("manage-content-check-updates")
                    .variant(ButtonVariant::Text)
                    .button_size(ButtonSize::Small)
                    .child(t::MANAGE_CONTENT_CHECK_UPDATES)
                    .on_click(cx.listener(|this, _, _, cx| this.content_check_updates(cx))),
            )
            .child(ui::secondary(format!("已选择 {}", selected_count)));
        column = column.child(batch);

        let mut list_card = ui::card("manage-content-list")
            .p(rem(16.))
            .child(ui::section_title(match kind {
                ContentKind::ResourcePack => "资源包列表",
                _ => "模组列表",
            }));
        if items.is_empty() {
            list_card = list_card.child(ui::empty_state(
                "manage-content-empty",
                t::MANAGE_CONTENT_EMPTY,
            ));
        }
        for (index, item) in items.iter().enumerate() {
            let path_toggle = item.path.clone();
            let path_delete = item.path.clone();
            let path_select = item.path.clone();
            let selected = self.selected_content.contains(&item.path);
            let subtitle = {
                let mut parts = vec![item.name.clone()];
                if let Some(version) = &item.version {
                    parts.push(version.clone());
                }
                parts.push(ui::format_bytes(item.size));
                parts.push(if item.enabled {
                    "已启用".into()
                } else {
                    "已禁用".into()
                });
                parts.join(" · ")
            };
            let mut row = div()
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
                        .items_center()
                        .gap(rem(10.))
                        .min_w(px(220.))
                        .child(
                            FilterChip::new(
                                ElementId::Name(format!("manage-content-select-{index}").into()),
                                if selected { "已选" } else { "选择" },
                            )
                            .selected(selected)
                            .on_toggle(cx.listener(
                                move |this, _, _, cx| {
                                    if !this.selected_content.remove(&path_select) {
                                        this.selected_content.insert(path_select.clone());
                                    }
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .child(ui::label(
                                    item.title.clone().unwrap_or_else(|| item.name.clone()),
                                ))
                                .child(ui::secondary(subtitle)),
                        ),
                );
            if let Some(desc) = &item.description {
                row = row.child(div().max_w(px(300.)).child(ui::secondary(desc.clone())));
            }
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(rem(4.))
                    .flex_wrap()
                    .child(
                        MaterialButton::new(("manage-content-toggle", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(if item.enabled { "禁用" } else { "启用" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.content_toggle(path_toggle.clone(), cx);
                            })),
                    )
                    .child(
                        MaterialButton::new(("manage-content-update", index))
                            .variant(ButtonVariant::Text)
                            .button_size(ButtonSize::Small)
                            .child(t::MANAGE_CONTENT_CHECK_UPDATES)
                            .on_click(cx.listener(|this, _, _, cx| this.content_check_updates(cx))),
                    )
                    .child(
                        MaterialButton::new(("manage-content-delete", index))
                            .variant(ButtonVariant::Text)
                            .tone(ButtonTone::Danger)
                            .button_size(ButtonSize::Small)
                            .child(t::MANAGE_CONTENT_DELETE)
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
            list_card = list_card.child(row);
        }
        column = column.child(list_card);

        // Backup rollback section.
        let mut backup_card = ui::card("manage-content-backups")
            .p(rem(16.))
            .child(ui::section_title(t::MANAGE_CONTENT_BACKUPS));
        if backups.is_empty() {
            backup_card = backup_card.child(ui::secondary(
                "还没有回退备份。添加同名文件时会自动把旧文件移入 .qelvo-backups。",
            ));
        }
        for (index, backup) in backups.iter().enumerate() {
            let path = backup.path.clone();
            let original_name = original_from_backup_name(&backup.name);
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
                            .min_w(px(180.))
                            .child(ui::label(backup.name.clone()))
                            .child(ui::secondary(format!(
                                "原文件：{original_name} · {}",
                                ui::format_bytes(backup.size)
                            ))),
                    )
                    .child(
                        MaterialButton::new(("manage-content-restore", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t::MANAGE_CONTENT_RESTORE)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.restore_content_backup(path.clone(), cx);
                            })),
                    ),
            );
        }
        column = column.child(backup_card);

        // Resource packs tab also exposes shader pack management.
        if kind == ContentKind::ResourcePack {
            let mut shader_card = ui::card("manage-shaderpacks").p(rem(16.)).child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(8.))
                    .flex_wrap()
                    .child(ui::section_title("光影包"))
                    .child(
                        MaterialButton::new("manage-shader-open-dir")
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .icon(crate::app::symbol("folder_open"))
                            .child(t::MANAGE_OPEN_FOLDER)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_content_folder(ContentKind::ShaderPack, cx);
                            })),
                    ),
            );
            if shaders.is_empty() {
                shader_card = shader_card.child(ui::secondary(
                    "还没有光影包。可在下载中心安装，或把 zip 放入 shaderpacks 文件夹。",
                ));
            }
            for (index, item) in shaders.iter().enumerate() {
                let path = item.path.clone();
                shader_card = shader_card.child(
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
                                .child(ui::label(item.name.clone()))
                                .child(ui::secondary(format!(
                                    "{} · {}, {}",
                                    if item.enabled {
                                        "已启用"
                                    } else {
                                        "已禁用"
                                    },
                                    ui::format_bytes(item.size),
                                    t::MANAGE_CONTENT_CHECK_UPDATES
                                ))),
                        )
                        .child(
                            MaterialButton::new(("manage-shader-toggle", index))
                                .variant(ButtonVariant::Tonal)
                                .button_size(ButtonSize::Small)
                                .child(if item.enabled { "禁用" } else { "启用" })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.shader_toggle(path.clone(), cx);
                                })),
                        ),
                );
            }
            column = column.child(shader_card);
        }

        let content = crate::pages::page_column(cx, false, column);
        let _ = window;
        let handle = self.scroll_handle("manage");
        let root = div()
            .id("manage-content-drop-root")
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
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

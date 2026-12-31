//! Instances page: game folders, isolation modes and instance creation.

use crate::app::{AppView, ConfirmAction, Modal};
use crate::nav::*;
use crate::pages::{BrowseRequest, browse_button_for, scroll_page, text_field};
use crate::t;
use crate::theme;
use crate::ui;
use gpui_kit::gpui::prelude::*;
use gpui_kit::gpui::*;
use gpui_kit_material::prelude::*;
use qelvo_core::instances::{Instance, InstanceKind, IsolationMode};

impl AppView {
    pub fn add_game_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let name = self.inputs.text("folder_name", cx);
        let path = self.inputs.text("folder_path", cx);
        if path.trim().is_empty() {
            self.set_status(t!("instances.game_folder_path_cannot_be_empty"), true, cx);
            return false;
        }
        let root = std::path::PathBuf::from(path.trim());
        let folder_name = if name.trim().is_empty() {
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| t!("instances.default_folder").to_string())
        } else {
            name.trim().to_string()
        };
        match self
            .store
            .add_folder(&folder_name, root, IsolationMode::None)
        {
            Ok(folder) => {
                let id = folder.id.clone();
                self.current_folder = Some(id);
                self.save_store(cx);
                self.inputs.clear("folder_name", window, cx);
                self.inputs.clear("folder_path", window, cx);
                self.set_status(t!("instances.game_folder_added"), false, cx);
                cx.notify();
                return true;
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
        false
    }

    pub fn create_instance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.selected_folder().cloned() else {
            self.set_status(t!("instances.add_or_select_a_game_folder"), true, cx);
            return;
        };
        let name = self.inputs.text("inst_new_name", cx);
        let version = self.inputs.text("inst_new_version", cx);
        let name = name.trim();
        let version = version.trim();
        if name.is_empty() || version.is_empty() {
            self.set_status(
                t!("instances.instance_name_and_version_cannot_be"),
                true,
                cx,
            );
            return;
        }
        if qelvo_core::paths::safe_relative_path(version).is_err() {
            self.set_status(t!("instances.invalid_version_number"), true, cx);
            return;
        }
        let json = folder
            .versions_dir()
            .join(version)
            .join(format!("{version}.json"));
        if !json.is_file() {
            self.set_status(
                t!(
                    "instances.installed_version_not_found_install_or",
                    version = (version),
                    arg0 = (json.display())
                ),
                true,
                cx,
            );
            return;
        }
        let mut instance = Instance::new(name, version, &folder.id);
        instance.kind = Some(
            if version.to_ascii_lowercase().contains("fabric")
                || version.to_ascii_lowercase().contains("forge")
            {
                InstanceKind::Modded
            } else {
                InstanceKind::Vanilla
            },
        );
        match self.store.add_instance(instance) {
            Ok(id) => {
                self.current_instance = Some(id);
                self.save_store(cx);
                self.inputs.clear("inst_new_name", window, cx);
                self.inputs.clear("inst_new_version", window, cx);
                self.refresh_instances(cx);
                self.navigate(Page::Manage(ManageTab::GameSettings), cx);
                self.set_status(t!("instances.instance_created"), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn ask_remove_folder(&mut self, id: &str, cx: &mut Context<Self>) {
        let name = self
            .store
            .folder(id)
            .map(|f| f.name.clone())
            .unwrap_or_default();
        self.modal = Some(Modal::Confirm {
            title: t!("common.delete").to_string(),
            body: t!(
                "instances.remove_game_folder_this_only_removes",
                name = (name)
            ),
            confirm_label: t!("common.remove").to_string(),
            danger: true,
            action: ConfirmAction::DeleteFolder { id: id.to_string() },
        });
        cx.notify();
    }

    pub fn remove_folder_confirmed(&mut self, id: &str, cx: &mut Context<Self>) {
        match self.store.remove_folder(id) {
            Ok(()) => {
                if self.current_folder.as_deref() == Some(id) {
                    self.current_folder = self.store.folders.first().map(|f| f.id.clone());
                }
                if self
                    .current_instance
                    .as_ref()
                    .is_some_and(|iid| self.store.instance(iid).is_none())
                {
                    self.current_instance = self
                        .store
                        .recent_instances()
                        .into_iter()
                        .next()
                        .map(|i| i.id.clone());
                }
                self.save_store(cx);
                self.refresh_instances(cx);
                self.set_status(t!("instances.game_folder_removed"), false, cx);
            }
            Err(e) => self.set_status(t!("common.error_detail", error = (e)), true, cx),
        }
        cx.notify();
    }

    pub fn render_instances(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::components::{
            ItemRow, SettingOption, dropdown_row, form_tile, leading_icon, leading_monogram,
            section_group, segmented_group, set_settings_open,
        };
        let handle = self.scroll_handle("instances");
        if self.selected_folder().is_none() {
            let _ = self.ensure_default_folder(cx);
        }
        let folders = self.store.folders.clone();
        let selected_folder = self.selected_folder().cloned();
        let filter = self.inputs.text("inst_search", cx).to_lowercase();
        let instances: Vec<Instance> = match &selected_folder {
            Some(folder) => self
                .store
                .instances
                .iter()
                .filter(|i| i.folder_id == folder.id)
                .filter(|i| {
                    filter.is_empty()
                        || i.name.to_lowercase().contains(&filter)
                        || i.version_id.to_lowercase().contains(&filter)
                })
                .cloned()
                .collect(),
            None => Vec::new(),
        };
        let listed_versions = self
            .selected_folder()
            .map(|f| {
                let mut versions = Vec::new();
                if let Ok(entries) = std::fs::read_dir(f.versions_dir()) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if entry.path().join(format!("{name}.json")).is_file() {
                            versions.push(name);
                        }
                    }
                }
                versions.sort();
                versions
            })
            .unwrap_or_default();

        let mut column = div().flex().flex_col().gap(rem(theme::GROUP_GAP)).w_full();
        column = column.child(segmented_group(vec![form_tile(
            "instances-search-tile",
            t!("common.search"),
            None,
            div().w(px(360.)).max_w_full().child(text_field(
                "instances-search",
                self.inputs.entity("inst_search"),
                t!("instances.search_ph"),
            )),
        )]));

        if selected_folder.is_some() {
            // Instances list.
            if instances.is_empty() {
                column = column.child(section_group(
                    t!("home.instance"),
                    vec![
                        ItemRow::new("instances-empty", t!("instances.empty_folder"))
                            .leading(leading_icon("inventory_2", false))
                            .into_tile(),
                    ],
                ));
            } else {
                let mut rows: Vec<ItemRow> = Vec::new();
                for (index, instance) in instances.iter().enumerate() {
                    let id_open = instance.id.clone();
                    let id_launch = instance.id.clone();
                    let id_row = instance.id.clone();
                    let current = self.current_instance.as_deref() == Some(instance.id.as_str());
                    let loader = instance
                        .loader
                        .as_ref()
                        .map(|l| {
                            t!(
                                "instances.loader_version",
                                kind = (l.kind.label()),
                                version = (l.version)
                            )
                        })
                        .unwrap_or_else(|| t!("download.vanilla").to_string());
                    let last = instance
                        .last_played
                        .map(|ms| {
                            let secs =
                                (qelvo_core::instances::now_millis() as i64 - ms).max(0) / 1000;
                            if secs < 60 {
                                t!("instances.seconds_ago", secs = (secs))
                            } else if secs < 3600 {
                                t!("instances.minutes_ago", arg0 = (secs / 60))
                            } else if secs < 86_400 {
                                t!("instances.hours_ago", arg0 = (secs / 3600))
                            } else {
                                t!("instances.days_ago", arg0 = (secs / 86_400))
                            }
                        })
                        .unwrap_or_else(|| t!("instances.never").to_string());
                    let mut buttons = div().flex().items_center().gap(rem(4.)).flex_wrap().child(
                        MaterialButton::new(("instance-open", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t!("common.open"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.current_instance = Some(id_open.clone());
                                this.refresh_instance_data(cx);
                                this.navigate(Page::Manage(ManageTab::GameSettings), cx);
                            })),
                    );
                    buttons = buttons.child(
                        MaterialButton::new(("instance-launch", index))
                            .variant(ButtonVariant::Filled)
                            .button_size(ButtonSize::Small)
                            .icon(crate::app::symbol("play_arrow"))
                            .child(t!("home.launch"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.current_instance = Some(id_launch.clone());
                                this.launch_selected(cx);
                            })),
                    );
                    if !listed_versions.iter().any(|v| v == &instance.version_id) {
                        let version_for_import = instance.version_id.clone();
                        let folder_for_import = instance.folder_id.clone();
                        buttons = buttons.child(
                            MaterialButton::new(("instance-reimport", index))
                                .variant(ButtonVariant::Text)
                                .button_size(ButtonSize::Small)
                                .child(t!("instances.re_import_version"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this
                                        .store
                                        .import_version_dir(&folder_for_import, &version_for_import)
                                    {
                                        Ok(instance_id) => {
                                            this.current_instance = Some(instance_id);
                                            this.save_store(cx);
                                            this.refresh_instances(cx);
                                            this.set_status(
                                                t!(
                                                    "instances.re_imported_version",
                                                    arg0 = (version_for_import)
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
                                })),
                        );
                    }
                    let support = t!(
                        "instances.last_launched",
                        arg0 = (instance.version_id),
                        arg1 = (loader),
                        arg2 = (last),
                        arg3 = (match instance.kind {
                            Some(qelvo_core::instances::InstanceKind::Vanilla) =>
                                t!("instances.vanilla_instance"),
                            Some(qelvo_core::instances::InstanceKind::Modded) =>
                                t!("instances.modded_instance"),
                            Some(qelvo_core::instances::InstanceKind::Modpack { format }) =>
                                format.label().to_string(),
                            None => t!("home.instance"),
                        })
                    );
                    rows.push(
                        ItemRow::new(
                            ElementId::Name(format!("instance-row-{}", instance.id).into()),
                            instance.name.clone(),
                        )
                        .supporting(support)
                        .meta(if current {
                            t!("accounts.current")
                        } else {
                            String::new()
                        })
                        .leading(leading_monogram(
                            instance
                                .name
                                .chars()
                                .next()
                                .map(|c| c.to_uppercase().to_string())
                                .unwrap_or_else(|| "?".into()),
                            current,
                        ))
                        .selected(current)
                        .trailing(buttons)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.current_instance = Some(id_row.clone());
                            this.refresh_instance_data(cx);
                            cx.notify();
                        })),
                    );
                }
                column = column.child(section_group(
                    t!("home.instance"),
                    rows.into_iter().map(ItemRow::into_tile).collect(),
                ));
            }
        }

        // Folder list in content area as well (useful on narrow layouts).
        if folders.is_empty() {
            column = column.child(section_group(
                t!("instances.folders"),
                vec![
                    ItemRow::new(
                        "instances-folders-empty",
                        t!("instances.no_game_folders_yet"),
                    )
                    .leading(leading_icon("folder", false))
                    .into_tile(),
                ],
            ));
        } else {
            let mut folder_rows: Vec<ItemRow> = Vec::new();
            for folder in &folders {
                let id = folder.id.clone();
                let id_remove = folder.id.clone();
                let id_row = folder.id.clone();
                let is_sel = selected_folder.as_ref().is_some_and(|f| f.id == folder.id);
                let meta = t!(
                    "instances.folder_meta",
                    root = (folder.root.display()),
                    isolation = (folder.isolation.label())
                );
                let trailing = div()
                    .flex()
                    .items_center()
                    .gap(rem(4.))
                    .child(
                        MaterialButton::new(ElementId::Name(
                            format!("folder-select-{}", folder.id).into(),
                        ))
                        .variant(if is_sel {
                            ButtonVariant::Tonal
                        } else {
                            ButtonVariant::Text
                        })
                        .button_size(ButtonSize::Small)
                        .child(if is_sel {
                            t!("download.selected")
                        } else {
                            t!("common.select")
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.current_folder = Some(id.clone());
                            cx.notify();
                        })),
                    )
                    .child(
                        MaterialButton::new(ElementId::Name(
                            format!("folder-remove-{}", folder.id).into(),
                        ))
                        .variant(ButtonVariant::Text)
                        .tone(ButtonTone::Danger)
                        .button_size(ButtonSize::Small)
                        .child(t!("common.remove"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ask_remove_folder(&id_remove, cx);
                        })),
                    );
                folder_rows.push(
                    ItemRow::new(
                        ElementId::Name(format!("folder-row-{}", folder.id).into()),
                        folder.name.clone(),
                    )
                    .supporting(meta)
                    .leading(leading_icon("folder", is_sel))
                    .selected(is_sel)
                    .trailing(trailing)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.current_folder = Some(id_row.clone());
                        cx.notify();
                    })),
                );
            }
            column = column.child(section_group(
                t!("instances.folders"),
                folder_rows.into_iter().map(ItemRow::into_tile).collect(),
            ));
        }

        if let Some(folder) = &selected_folder {
            let folder_id = folder.id.clone();
            let mut iso_options = Vec::new();
            for mode in [
                IsolationMode::None,
                IsolationMode::All,
                IsolationMode::ModdedOnly,
            ] {
                let fid = folder_id.clone();
                iso_options.push(SettingOption::new(
                    mode.label(),
                    folder.isolation == mode,
                    cx.listener(move |this, _, _, cx| {
                        if let Some(f) = this.store.folders.iter_mut().find(|f| f.id == fid) {
                            f.isolation = mode;
                        }
                        this.ui.settings_open = None;
                        this.save_store(cx);
                        this.refresh_instance_data(cx);
                        cx.notify();
                    }),
                ));
            }
            let iso_open = self.ui.settings_open.as_deref() == Some("instances-isolation");
            column = column.child(section_group(
                t!("instances.isolation"),
                vec![
                    crate::components::text_tile(
                        "instances-isolation-root",
                        folder.name.clone(),
                        folder.root.display().to_string(),
                    ),
                    dropdown_row(
                        "instances-isolation",
                        Some("folder"),
                        t!("instances.isolation"),
                        None,
                        folder.isolation.label(),
                        iso_open,
                        cx.listener(|this, open: &bool, _, cx| {
                            set_settings_open(
                                &mut this.ui.settings_open,
                                "instances-isolation",
                                *open,
                            );
                            cx.notify();
                        }),
                        iso_options,
                    ),
                ],
            ));

            // New instance creation.
            let mut new_tiles = vec![form_tile(
                "instances-new-tile",
                t!("instances.create_from_version"),
                None,
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(theme::SP12))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(rem(theme::SP8))
                            .flex_wrap()
                            .child(div().w(px(220.)).max_w_full().child(text_field(
                                "instances-new-name",
                                self.inputs.entity("inst_new_name"),
                                t!("instances.new_name_ph"),
                            )))
                            .child(div().w(px(220.)).max_w_full().child(text_field(
                                "instances-new-version",
                                self.inputs.entity("inst_new_version"),
                                t!("worlds.version"),
                            ))),
                    )
                    .child(
                        MaterialButton::new("instances-create")
                            .variant(ButtonVariant::Filled)
                            .icon(crate::app::symbol("add"))
                            .child(t!("common.add"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.create_instance(window, cx);
                            })),
                    )
                    .when(listed_versions.is_empty(), |d| {
                        d.child(ui::secondary(t!(
                            "instances.the_versions_directory_of_the_current"
                        )))
                    }),
            )];
            if !listed_versions.is_empty() {
                let current_version = self.inputs.text("inst_new_version", cx);
                let mut version_options = Vec::new();
                for version in &listed_versions {
                    let v = version.clone();
                    version_options.push(SettingOption::new(
                        version.clone(),
                        current_version.trim() == version,
                        cx.listener(move |this, _, window, cx| {
                            this.inputs.set("inst_new_version", v.clone(), window, cx);
                            this.ui.settings_open = None;
                            cx.notify();
                        }),
                    ));
                }
                let versions_open =
                    self.ui.settings_open.as_deref() == Some("instances-installed-versions");
                new_tiles.push(dropdown_row(
                    "instances-installed-versions",
                    None,
                    t!("instances.installed_versions_in_this_folder_click"),
                    None,
                    if current_version.trim().is_empty() {
                        t!("common.none")
                    } else {
                        current_version.trim().to_string()
                    },
                    versions_open,
                    cx.listener(|this, open: &bool, _, cx| {
                        set_settings_open(
                            &mut this.ui.settings_open,
                            "instances-installed-versions",
                            *open,
                        );
                        cx.notify();
                    }),
                    version_options,
                ));
            }
            column = column.child(section_group(
                t!("instances.create_from_version"),
                new_tiles,
            ));
        }

        let add_tile = form_tile(
            "instances-add-folder-tile",
            t!("instances.add_folder"),
            Some(t!("instances.added_folders_must_be_readable_writable")),
            div()
                .flex()
                .items_end()
                .gap(rem(theme::SP8))
                .flex_wrap()
                .child(div().w(px(220.)).max_w_full().child(text_field(
                    "instances-folder-name",
                    self.inputs.entity("folder_name"),
                    t!("instances.folder_name"),
                )))
                .child(div().w(px(320.)).max_w_full().child(text_field(
                    "instances-folder-path",
                    self.inputs.entity("folder_path"),
                    t!("instances.folder_path"),
                )))
                .child(browse_button_for(
                    "instances-folder-browse",
                    "folder_path",
                    BrowseRequest::folder(),
                    cx,
                ))
                .child(
                    MaterialButton::new("instances-add-folder")
                        .variant(ButtonVariant::Filled)
                        .icon(crate::app::symbol("create_new_folder"))
                        .child(t!("instances.add_folder_button"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_game_folder(window, cx);
                        })),
                ),
        );
        column = column.child(section_group(t!("instances.add_folder"), vec![add_tile]));

        let content = crate::pages::page_column(cx, false, column);
        let _ = window;
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(scroll_page("instances-scroll", handle, content))
            .into_any_element()
    }
}

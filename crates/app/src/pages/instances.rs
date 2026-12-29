//! Instances page: game folders, isolation modes and instance creation.

use crate::app::{AppView, ConfirmAction, Modal};
use crate::i18n as t;
use crate::nav::*;
use crate::pages::{card_column, scroll_page, text_field};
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
            self.set_status("游戏文件夹路径不能为空", true, cx);
            return false;
        }
        let root = std::path::PathBuf::from(path.trim());
        let folder_name = if name.trim().is_empty() {
            root.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| t::INSTANCES_DEFAULT_FOLDER.to_string())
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
                self.set_status("游戏文件夹已添加", false, cx);
                cx.notify();
                return true;
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
        false
    }

    pub fn create_instance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.selected_folder().cloned() else {
            self.set_status("请先添加或选择一个游戏文件夹", true, cx);
            return;
        };
        let name = self.inputs.text("inst_new_name", cx);
        let version = self.inputs.text("inst_new_version", cx);
        let name = name.trim();
        let version = version.trim();
        if name.is_empty() || version.is_empty() {
            self.set_status("实例名称和版本不能为空", true, cx);
            return;
        }
        if qelvo_core::paths::safe_relative_path(version).is_err() {
            self.set_status("版本号不合法", true, cx);
            return;
        }
        let json = folder
            .versions_dir()
            .join(version)
            .join(format!("{version}.json"));
        if !json.is_file() {
            self.set_status(
                format!(
                    "找不到已安装的版本 {version}（{}），请先在“下载”中安装或导入版本。",
                    json.display()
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
                self.set_status("实例已创建", false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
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
            title: t::DELETE.to_string(),
            body: format!("确定移除游戏文件夹“{name}”？只会从列表中移除，不会删除磁盘文件。"),
            confirm_label: t::REMOVE.to_string(),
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
                self.set_status("游戏文件夹已移除", false, cx);
            }
            Err(e) => self.set_status(format!("{}：{e}", t::ERROR_PREFIX), true, cx),
        }
        cx.notify();
    }

    pub fn render_instances(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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

        let mut column = div().flex().flex_col().gap(rem(16.)).w_full();
        column = column.child(ui::page_header(
            t::INSTANCES_TITLE,
            Some("管理多个游戏文件夹、版本隔离与实例。实例是独立的启动配置。"),
        ));
        column = column.child(div().w(px(320.)).child(text_field(
            "instances-search",
            self.inputs.entity("inst_search"),
            t::INSTANCES_SEARCH_PH,
        )));

        if selected_folder.is_some() {
            // Instances list.
            column = column.child(ui::section_title("实例"));
            if instances.is_empty() {
                column = column.child(ui::empty_state(
                    "instances-empty",
                    t::INSTANCES_EMPTY_FOLDER,
                ));
            } else {
                for (index, instance) in instances.iter().enumerate() {
                    let id_open = instance.id.clone();
                    let id_launch = instance.id.clone();
                    let current = self.current_instance.as_deref() == Some(instance.id.as_str());
                    let loader = instance
                        .loader
                        .as_ref()
                        .map(|l| format!("{} {}", l.kind.label(), l.version))
                        .unwrap_or_else(|| "原版".to_string());
                    let last = instance
                        .last_played
                        .map(|ms| {
                            let secs =
                                (qelvo_core::instances::now_millis() as i64 - ms).max(0) / 1000;
                            if secs < 60 {
                                format!("{secs} 秒前")
                            } else if secs < 3600 {
                                format!("{} 分钟前", secs / 60)
                            } else if secs < 86_400 {
                                format!("{} 小时前", secs / 3600)
                            } else {
                                format!("{} 天前", secs / 86_400)
                            }
                        })
                        .unwrap_or_else(|| t::INSTANCES_NEVER.to_string());
                    let mut buttons = div().flex().items_center().gap(rem(4.)).flex_wrap().child(
                        MaterialButton::new(("instance-open", index))
                            .variant(ButtonVariant::Tonal)
                            .button_size(ButtonSize::Small)
                            .child(t::OPEN)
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
                            .child(t::HOME_LAUNCH)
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
                                .child("重新导入版本")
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
                                                format!("已重新导入版本 {}", version_for_import),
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
                                })),
                        );
                    }
                    column = column.child(
                        ui::card(("instance-card", index))
                            .p(rem(12.))
                            .when(current, |c| c.selected(true))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(rem(12.))
                                    .flex_wrap()
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(rem(2.))
                                            .min_w(px(200.))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(rem(8.))
                                                    .child(
                                                        div()
                                                            .text_size(rem(15.))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .child(instance.name.clone()),
                                                    )
                                                    .when(current, |d| {
                                                        d.child(
                                                            div()
                                                                .px(rem(8.))
                                                                .rounded_full()
                                                                .bg(color(
                                                                    ColorRole::PRIMARY_CONTAINER,
                                                                ))
                                                                .text_color(color(
                                                                    ColorRole::ON_PRIMARY_CONTAINER,
                                                                ))
                                                                .text_size(rem(11.))
                                                                .child("当前"),
                                                        )
                                                    }),
                                            )
                                            .child(ui::secondary(format!(
                                                "{} · {} · 上次启动：{} · {}",
                                                instance.version_id,
                                                loader,
                                                last,
                                                match instance.kind {
                                                    Some(qelvo_core::instances::InstanceKind::Vanilla) => "原版实例",
                                                    Some(qelvo_core::instances::InstanceKind::Modded) => "模组实例",
                                                    Some(qelvo_core::instances::InstanceKind::Modpack { format }) => format.label(),
                                                    None => "实例",
                                                }
                                            ))),
                                    )
                                    .child(buttons),
                            ),
                    );
                }
            }
        }

        // Folder list in content area as well (useful on narrow layouts).
        let mut folder_card = ui::card("instances-folders-card")
            .p(rem(16.))
            .child(ui::section_title(t::INSTANCES_FOLDERS));
        if folders.is_empty() {
            folder_card = folder_card.child(ui::empty_state(
                "instances-folders-empty",
                "还没有游戏文件夹。",
            ));
        }
        for folder in &folders {
            let id = folder.id.clone();
            let id_remove = folder.id.clone();
            let is_sel = selected_folder.as_ref().is_some_and(|f| f.id == folder.id);
            folder_card = folder_card.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(rem(8.))
                    .p(rem(8.))
                    .rounded(RADIUS_CARD)
                    .bg(color(if is_sel {
                        ColorRole::PRIMARY_CONTAINER
                    } else {
                        ColorRole::SURFACE_CONTAINER
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(ui::label(folder.name.clone()))
                            .child(ui::secondary(format!(
                                "{} · {}",
                                folder.root.display(),
                                folder.isolation.label()
                            ))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(rem(4.))
                            .child(
                                MaterialButton::new(ElementId::Name(
                                    format!("folder-select-{}", folder.id).into(),
                                ))
                                .variant(ButtonVariant::Text)
                                .button_size(ButtonSize::Small)
                                .child(if is_sel { "已选择" } else { t::SELECT })
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.current_folder = Some(id.clone());
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                MaterialButton::new(ElementId::Name(
                                    format!("folder-remove-{}", folder.id).into(),
                                ))
                                .variant(ButtonVariant::Text)
                                .tone(ButtonTone::Danger)
                                .button_size(ButtonSize::Small)
                                .child(t::REMOVE)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.ask_remove_folder(&id_remove, cx);
                                    },
                                )),
                            ),
                    ),
            );
        }
        column = column.child(folder_card);

        if let Some(folder) = &selected_folder {
            let folder_id = folder.id.clone();
            let mut isolation_card = card_column("instances-isolation-card", "").child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(8.))
                    .child(ui::section_title(t::INSTANCES_ISOLATION))
                    .child(ui::secondary(folder.root.display().to_string())),
            );
            let mut chips = div().flex().gap(rem(8.)).flex_wrap();
            for (mode, label) in [
                (IsolationMode::None, t::INSTANCES_ISOLATION_NONE),
                (IsolationMode::All, t::INSTANCES_ISOLATION_ALL),
                (IsolationMode::ModdedOnly, t::INSTANCES_ISOLATION_MODDED),
            ] {
                let fid = folder_id.clone();
                chips = chips.child(
                    FilterChip::new(
                        ElementId::Name(format!("isolation-{}-{}", folder_id, label).into()),
                        label,
                    )
                    .selected(folder.isolation == mode)
                    .on_toggle(cx.listener(move |this, _, _, cx| {
                        if let Some(f) = this.store.folders.iter_mut().find(|f| f.id == fid) {
                            f.isolation = mode;
                        }
                        this.save_store(cx);
                        this.refresh_instance_data(cx);
                        cx.notify();
                    })),
                );
            }
            isolation_card = isolation_card.child(chips);
            column = column.child(isolation_card);

            // New instance creation.
            let mut new_card = ui::card("instances-new-card").p(rem(16.)).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(rem(10.))
                    .child(ui::section_title(t::INSTANCES_CREATE_FROM_VERSION))
                    .child(
                        div()
                            .flex()
                            .gap(rem(8.))
                            .flex_wrap()
                            .child(div().w(px(220.)).child(text_field(
                                "instances-new-name",
                                self.inputs.entity("inst_new_name"),
                                t::INSTANCES_NEW_NAME_PH,
                            )))
                            .child(div().w(px(220.)).child(text_field(
                                "instances-new-version",
                                self.inputs.entity("inst_new_version"),
                                t::DOWNLOAD_GAME_VERSION,
                            ))),
                    )
                    .child(
                        MaterialButton::new("instances-create")
                            .variant(ButtonVariant::Filled)
                            .child(t::ADD)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.create_instance(window, cx);
                            })),
                    ),
            );
            if listed_versions.is_empty() {
                new_card = new_card.child(ui::secondary(
                    "当前游戏文件夹的 versions 目录里还没有已安装版本。请先在“下载”中安装游戏，或把已有 versions 放入该文件夹。",
                ));
            } else {
                let mut versions_row = div().flex().gap(rem(8.)).flex_wrap();
                for (index, version) in listed_versions.iter().enumerate() {
                    let v = version.clone();
                    versions_row = versions_row.child(
                        FilterChip::new(
                            ElementId::Name(format!("installed-ver-{index}").into()),
                            version.clone(),
                        )
                        .selected(false)
                        .on_toggle(cx.listener(
                            move |this, _, window, cx| {
                                this.inputs.set("inst_new_version", v.clone(), window, cx);
                                cx.notify();
                            },
                        )),
                    );
                }
                new_card = new_card
                    .child(ui::section_title("该文件夹已安装版本（点击填入）"))
                    .child(versions_row);
            }
            column = column.child(new_card);
        }

        // Add folder card.
        let mut add_card = ui::card("instances-add-folder-card").p(rem(16.)).child(
            div()
                .flex()
                .flex_col()
                .gap(rem(10.))
                .child(ui::section_title(t::INSTANCES_ADD_FOLDER))
                .child(
                    div()
                        .flex()
                        .gap(rem(8.))
                        .flex_wrap()
                        .child(div().w(px(220.)).child(text_field(
                            "instances-folder-name",
                            self.inputs.entity("folder_name"),
                            t::INSTANCES_FOLDER_NAME,
                        )))
                        .child(div().w(px(320.)).child(text_field(
                            "instances-folder-path",
                            self.inputs.entity("folder_path"),
                            t::INSTANCES_FOLDER_PATH,
                        ))),
                )
                .child(
                    MaterialButton::new("instances-add-folder")
                        .variant(ButtonVariant::Filled)
                        .icon(crate::app::symbol("create_new_folder"))
                        .child(t::INSTANCES_ADD_FOLDER_BUTTON)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_game_folder(window, cx);
                        })),
                ),
        );
        add_card = add_card.child(ui::secondary(
            "添加的文件夹必须是可读写的目录；路径相对于当前工作目录或绝对路径。不会移动或复制现有文件。",
        ));
        column = column.child(add_card);

        let content = crate::pages::page_column(cx, false, column);
        let _ = window;
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color(ColorRole::SURFACE))
            .child(scroll_page("instances-scroll", handle, content))
            .into_any_element()
    }
}
